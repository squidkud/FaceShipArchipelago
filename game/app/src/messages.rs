//! The game's message text for the controller in use.
//!
//! The game takes every message it shows from its message files through one routine of
//! Nintendo's message library (`LMS_GetText`, hooked here), which returns the UTF-16 text in the
//! file as it is in memory. A few of the game's messages speak of the Wii Remote in a way that a
//! gamepad, the keyboard or a headset's controllers do not fit: point it at the screen, tilt it,
//! another one for a friend. `sb4_look::messages` works out, from the player's own message files
//! at start, what those messages say for each kind of controller; here, when the game takes one
//! of them while another kind than the Wii's own is in use, it is handed that text instead. The
//! messages that speak to the second player are handed, while there is one, as they read for
//! what that player plays on, with that player's pictures. The files and the game's copy of
//! them in memory are never changed.
//!
//! The rewritten texts are put in guest memory the game never uses (see
//! [`sb4_hw::boot::PORT_MEMORY`]), each the first time it is asked for, and stay there: the game
//! may keep the pointer as long as it shows the text.
//!
//! Addresses are the American version's (see `game/sb4.cfg`); `sb4_code::at` is where they are in this one.

use sb4_look::messages::{Class, Rewrites};
use sb4_runtime::{Cpu, Mem};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

unsafe extern "Rust" {
    safe fn orig_fn_804df960(c: &mut Cpu);
}

/// What the messages say for each kind of controller, once read from the player's files.
static REWRITES: OnceLock<Rewrites> = OnceLock::new();

/// Where each rewritten text was put in guest memory (by message, kind of controller and
/// whether it is the second player's text), and where the next goes.
struct Placed {
    at: BTreeMap<(usize, Class, bool), u32>,
    next: u32,
}

static PLACED: Mutex<Placed> = Mutex::new(Placed { at: BTreeMap::new(), next: sb4_hw::boot::PORT_MEMORY.0 });

/// Reads the messages that speak of the Wii Remote from the game's `files` folder, on a thread
/// of its own. Until that is done, and if it cannot be, the game's own text is shown.
///
/// With `SB4_MESSAGE_DUMP` set to a file name, every message changed and what it says for each
/// kind of controller is written there (a development aid: the file holds the game's text, so
/// it belongs beside the player's game files, never in the repository).
pub fn start(files: PathBuf) {
    let spawned = std::thread::Builder::new().name("messages".into()).spawn(move || {
        let Some(game) = sb4_look::gamefiles::GameDir::locate(&files) else {
            eprintln!("[messages] the game's message files could not be found; its own text stays");
            return;
        };
        let rewrites = Rewrites::read(&game);
        eprintln!("[messages] {} of the game's messages have text for the controller in use", rewrites.len());
        for skipped in rewrites.skipped() {
            eprintln!("[messages] left as it is: {skipped}");
        }
        if let Some(path) = std::env::var_os("SB4_MESSAGE_DUMP") {
            if let Err(e) = std::fs::write(&path, rewrites.dump()) {
                eprintln!("[messages] could not write {}: {e}", PathBuf::from(&path).display());
            }
        }
        let _ = REWRITES.set(rewrites);
    });
    if spawned.is_err() {
        eprintln!("[messages] could not start the thread that reads the messages");
    }
}

/// `LMS_GetText(message file, number)`: the text of a message. The text for the controller in
/// use comes back in its place where there is one.
#[unsafe(no_mangle)]
pub fn hle_message_text(c: &mut Cpu) {
    orig_fn_804df960(c);
    let text = c.r[3];
    if text == 0 {
        return;
    }
    if let Some(at) = title_text(&c.mem, text) {
        c.r[3] = at;
    } else if let Some(at) = instead(&c.mem, text) {
        c.r[3] = at;
    } else if let Some(at) = half_star(&c.mem, text) {
        c.r[3] = at;
    }
}

/// The title screen's message "Press (A) and (B)" (`PressStart_PressAB`), as the file holds it: the words, then the picture codes
/// (group 3, type 0 and 1, the picture 0 and 1).
const PRESS_AB: [u16; 29] = [
    0x50, 0x72, 0x65, 0x73, 0x73, 0x20, 0x0E, 3, 0, 2, 0, 0x20, 0x61, 0x6E, 0x64, 0x20, 0x0E, 3, 1, 2, 1, 0x2E, 0, 0, 0, 0, 0, 0, 0,
];
/// Where the text "Press (A)" is, once made.
static PRESS_A: OnceLock<u32> = OnceLock::new();

/// With Archipelago the title screen is passed with A alone: its message says "Press (A)".
fn title_text(mem: &Mem, text: u32) -> Option<u32> {
    if !crate::archipelago::ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    // The text is the one of the file: its first units and its A picture.
    let head = [0x50u16, 0x72, 0x65, 0x73, 0x73, 0x20, 0x0E, 3, 0, 2, 0, 0x20, 0x61, 0x6E, 0x64, 0x20, 0x0E, 3, 1, 2, 1, 0x2E, 0];
    debug_assert!(PRESS_AB.starts_with(&head));
    for (i, want) in head.iter().enumerate() {
        let addr = text.checked_add(i as u32 * 2)?;
        if !Mem::is_ram(addr, 2) || mem.r16(addr) != *want {
            return None;
        }
    }
    if let Some(&at) = PRESS_A.get() {
        return Some(at);
    }
    let units: [u16; 11] = [0x50, 0x72, 0x65, 0x73, 0x73, 0x20, 0x0E, 3, 0, 2, 0];
    let mut placed = PLACED.lock().unwrap_or_else(|e| e.into_inner());
    let at = placed.next;
    let end = at.checked_add((units.len() as u32 + 1) * 2)?;
    if end > sb4_hw::boot::PORT_MEMORY.1 - 0x4000 {
        return None;
    }
    for (i, &unit) in units.iter().chain(std::iter::once(&0)).enumerate() {
        mem.w16(at + i as u32 * 2, unit);
    }
    placed.next = (end + 3) & !3;
    let _ = PRESS_A.set(at);
    Some(at)
}

/// The picture font's picture (its glyph's number from `'0'`) that is painted half yellow and half green (`'{'`, see
/// `sb4_render::prompts`), and the Power Star's.
const HALF_STAR: u16 = 75;
const POWER_STAR: u16 = 7;
/// Where the copy of each text with the half star is, by the game's text.
static HALVED: Mutex<BTreeMap<u32, u32>> = Mutex::new(BTreeMap::new());

/// A text that starts with the Power Star picture, the cross and a number (what a star barrier says it asks: "star x 3") starts
/// with the half yellow, half green star instead, with the multiworld: either kind of star opens the barrier.
fn half_star(mem: &Mem, text: u32) -> Option<u32> {
    if !crate::archipelago::ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    // picture 7, picture 16 (the cross), then a number argument (group 6) of type 3: the barrier's (the file's and the pause menu's
    // star counts, with the same pictures, have type 2 and keep the Power Star).
    const START: [u16; 13] = [0x0E, 3, POWER_STAR, 2, POWER_STAR, 0x0E, 3, 16, 2, 16, 0x0E, 6, 3];
    for (i, want) in START.iter().enumerate() {
        let addr = text.checked_add(i as u32 * 2)?;
        if !Mem::is_ram(addr, 2) || mem.r16(addr) != *want {
            return None;
        }
    }
    let mut halved = HALVED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&at) = halved.get(&text) {
        return Some(at);
    }
    let mut units = read_text(mem, text, 64)?;
    units[2] = HALF_STAR;
    units[4] = HALF_STAR;
    let mut placed = PLACED.lock().unwrap_or_else(|e| e.into_inner());
    let size = (units.len() as u32 + 1) * 2;
    let at = placed.next;
    let end = at.checked_add(size)?;
    if end > sb4_hw::boot::PORT_MEMORY.1 - 0x4000 {
        return None;
    }
    for (i, &unit) in units.iter().chain(std::iter::once(&0)).enumerate() {
        mem.w16(at + i as u32 * 2, unit);
    }
    placed.next = (end + 3) & !3;
    halved.insert(text, at);
    Some(at)
}

/// Where the text for the controller in use is, if the text at `text` is one of the messages
/// that have one and it is not the Wii's own: for a message that speaks to the second player,
/// while there is one, that player's controller.
fn instead(mem: &Mem, text: u32) -> Option<u32> {
    let first = Class::of(sb4_input::prompts());
    // `None` with no second player; the Wii's own (no class) with the `wii` prompts.
    let second = sb4_input::second_prompts().map(Class::of);
    if first.is_none() && second.flatten().is_none() {
        return None;
    }
    let rewrites = REWRITES.get()?;
    let units = read_text(mem, text, rewrites.longest())?;
    let index = rewrites.find(&units)?;
    let key = match second {
        Some(theirs) if rewrites.for_second(index) => (index, theirs?, true),
        _ => (index, first?, false),
    };
    let mut placed = PLACED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&at) = placed.at.get(&key) {
        return Some(at);
    }
    let words = match key {
        (index, class, true) => rewrites.second_variant(index, class)?,
        (index, class, false) => rewrites.variant(index, class)?,
    };
    // Each text in a block of its own, whole words, the terminator after it.
    let size = (words.len() as u32 + 1) * 2;
    let at = placed.next;
    let end = at.checked_add(size)?;
    // the top 16 KB is where archipelago.rs puts the copies of names
    if end > sb4_hw::boot::PORT_MEMORY.1 - 0x4000 {
        sb4_hw::log_at!(1, "[messages] no room left for another text; the game's own is shown");
        return None;
    }
    for (i, &unit) in words.iter().chain(std::iter::once(&0)).enumerate() {
        mem.w16(at + i as u32 * 2, unit);
    }
    placed.next = (end + 3) & !3;
    placed.at.insert(key, at);
    Some(at)
}

/// The text at `at` up to its terminator, control codes and all: None if it is longer than
/// `most` units (none of the messages that change is) or runs out of memory.
fn read_text(mem: &Mem, at: u32, most: usize) -> Option<Vec<u16>> {
    let unit = |i: usize| -> Option<u16> {
        let addr = at.checked_add(u32::try_from(i * 2).ok()?)?;
        Mem::is_ram(addr, 2).then(|| mem.r16(addr))
    };
    let mut units = Vec::new();
    while units.len() <= most {
        let u = unit(units.len())?;
        match u {
            0 => return Some(units),
            // A control code: group, type, the size of its parameters in bytes, the parameters
            // (which may hold zeros).
            0x0E => {
                let size = unit(units.len() + 3)? as usize;
                let count = 4 + size.div_ceil(2);
                for _ in 0..count {
                    units.push(unit(units.len())?);
                }
            }
            // The end of a region: two units after it.
            0x0F => {
                for _ in 0..3 {
                    units.push(unit(units.len())?);
                }
            }
            _ => units.push(u),
        }
    }
    None
}

/// Two texts that change while the game runs (the file select's star line and goal line), each in a block of its own that is
/// written over each time, since the game keeps the pointer it is given.
static FIXED: Mutex<[u32; 3]> = Mutex::new([0; 3]);
const FIXED_UNITS: usize = 128;

/// A block of `bytes` of guest memory that stays (taken from the same room as the placed texts).
pub fn scratch(_mem: &Mem, bytes: u32) -> u32 {
    let mut placed = PLACED.lock().unwrap_or_else(|e| e.into_inner());
    let at = (placed.next + 3) & !3;
    placed.next = at + bytes;
    at
}

/// Puts `units` (UTF-16, the end is added) in the block `which` (0 to 2) and gives where it is.
pub fn fixed_text(mem: &Mem, which: usize, units: &[u16]) -> Option<u32> {
    let mut fixed = FIXED.lock().unwrap_or_else(|e| e.into_inner());
    if fixed[which] == 0 {
        let mut placed = PLACED.lock().unwrap_or_else(|e| e.into_inner());
        let at = placed.next;
        let end = at.checked_add(FIXED_UNITS as u32 * 2)?;
        if end > sb4_hw::boot::PORT_MEMORY.1 - 0x4000 {
            return None;
        }
        placed.next = (end + 3) & !3;
        fixed[which] = at;
    }
    let at = fixed[which];
    let units = &units[..units.len().min(FIXED_UNITS - 1)];
    for (i, &unit) in units.iter().chain(std::iter::once(&0)).enumerate() {
        mem.w16(at + i as u32 * 2, unit);
    }
    Some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_read_to_its_terminator_past_the_zeros_in_its_codes() {
        let mem = Mem::new();
        let at = 0x8100_0000;
        // "A", a picture code whose parameter is 0, "B", the terminator, then more.
        let text = [0x41u16, 0x0E, 3, 0, 2, 0, 0x42, 0, 0x43];
        for (i, &u) in text.iter().enumerate() {
            mem.w16(at + i as u32 * 2, u);
        }
        assert_eq!(read_text(&mem, at, 64), Some(text[..7].to_vec()));
        // Longer than asked for: not one of the messages.
        assert_eq!(read_text(&mem, at, 3), None);
        // A region's end takes two units after it.
        let ended = [0x0F, 0, 0, 0x44, 0];
        for (i, &u) in ended.iter().enumerate() {
            mem.w16(at + i as u32 * 2, u);
        }
        assert_eq!(read_text(&mem, at, 64), Some(ended[..4].to_vec()));
        // Off the end of memory.
        mem.w16(0x817F_FFFE, 0x41);
        assert_eq!(read_text(&mem, 0x817F_FFFE, 64), None);
    }
}

/// What the shop's Luma says (UTF-16 in guest memory the game never uses, put there the first time).
const SHOP_WORDS: &str = "Welcome to my shop!\nTrade your Star Bits for items!";
static SHOP_AT: OnceLock<u32> = OnceLock::new();

pub fn shop_words(mem: &Mem) -> Option<u32> {
    if let Some(&at) = SHOP_AT.get() {
        return Some(at);
    }
    let mut placed = PLACED.lock().unwrap_or_else(|e| e.into_inner());
    let words: Vec<u16> = SHOP_WORDS.encode_utf16().collect();
    let size = (words.len() as u32 + 1) * 2;
    let at = placed.next;
    let end = at.checked_add(size)?;
    if end > sb4_hw::boot::PORT_MEMORY.1 - 0x4000 {
        return None;
    }
    for (i, &unit) in words.iter().chain(std::iter::once(&0)).enumerate() {
        mem.w16(at + i as u32 * 2, unit);
    }
    placed.next = (end + 3) & !3;
    let _ = SHOP_AT.set(at);
    Some(at)
}

