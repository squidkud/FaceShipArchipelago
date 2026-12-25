//! The Discord status: while the game runs, the player's Discord shows that they play, in which level, and how many stars and
//! lives they have (see `sb4_presence` for the connection, which has a thread of its own and can never slow the game).
//!
//! Where the player is comes from the game's own scene controller, which keeps the current stage's name and scenario number
//! (the same place `MR::isEqualStageName` looks at); the stars and the lives come from the game's own two functions the HUD's
//! counters are filled by (`GameDataFunction`'s total of Power Stars, and the player's lives). They are asked once in about
//! half a second, between two frames of the main loop, as `warp.rs` does for its options, so the game itself is not touched.
//! Addresses are the American version's (see `game/sb4.cfg`); `at` is where they are in this one.

use sb4_code::at;
use sb4_look::gamefiles::GameDir;
use sb4_look::status::{Place, StageNames, counts_line};
use sb4_presence::{Activity, Presence};
use sb4_runtime::{Cpu, Mem};
use sb4_presence::text::Lang;
use sb4_settings::DiscLanguage;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

unsafe extern "Rust" {
    /// `MR::isStageMarioFaceShip()`: the current stage is Starship Mario.
    safe fn fn_80056a20(c: &mut Cpu);
    /// The player's lives, as the HUD's counter shows them: `()` -> r3.
    safe fn fn_80023880(c: &mut Cpu);
    /// The Power Stars the player has in all, as the HUD's counter shows them: `()` -> r3.
    safe fn fn_80024d50(c: &mut Cpu);
}

/// Where the game keeps the current stage: this holds the game's system object, whose field `0x24` is the scene
/// controller's record: the scene's name at 0, the stage's name at `0x40` and its scenario at `0x80`.
const SYSTEM: u32 = at(0x807d_0da4);
const CONTROLLER: u32 = 0x24;
const STAGE_NAME: u32 = 0x40;
const SCENARIO: u32 = 0x80;

/// The stage the title screen and the file select are in.
const FILE_SELECT: &str = "FileSelect";

/// Main loop frames between two looks at the game (half a second at 60 a second).
const EVERY: u64 = 30;

struct State {
    presence: Presence,
    names: Arc<OnceLock<StageNames>>,
    language: Lang,
    enabled: AtomicBool,
    /// When the game started, for the time played.
    started: u64,
}

static STATE: OnceLock<State> = OnceLock::new();
static FRAMES: AtomicU64 = AtomicU64::new(0);

/// Starts the status if there is a Discord application to show it under. The names are read on a thread of their own.
pub fn start(files: PathBuf, language: DiscLanguage, enabled: bool) {
    let Some(presence) = Presence::start_from_environment() else {
        eprintln!("[discord] no Discord application id: the status stays off");
        return;
    };
    let names = Arc::new(OnceLock::new());
    let read = names.clone();
    let reading = std::thread::Builder::new().name("discord-names".into()).spawn(move || {
        let names = GameDir::locate(&files).map(|game| StageNames::read(&game, language)).unwrap_or_default();
        let _ = read.set(names);
    });
    if reading.is_err() {
        eprintln!("[discord] could not start the thread that reads the names; the status stays off");
        return;
    }
    let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let _ = STATE.set(State { presence, names, language: Lang::of_folder(language.folder), enabled: AtomicBool::new(enabled), started });
}

/// The settings' switch, at once.
pub fn set_enabled(enabled: bool) {
    if let Some(state) = STATE.get() {
        state.enabled.store(enabled, Ordering::Relaxed);
    }
}

/// Clears the status and ends its thread, as the game ends.
pub fn stop() {
    if let Some(state) = STATE.get() {
        state.presence.stop();
    }
}

fn ram(p: u32) -> bool {
    p >= 0x8000_0000 && Mem::is_ram(p, 4)
}

/// Calls a game function with no arguments and returns its r3. The call puts its frame under the caller's.
fn call(c: &mut Cpu, f: fn(&mut Cpu)) -> u32 {
    let saved = (c.r[1], c.r[3], c.r[4]);
    c.r[1] -= 128;
    f(c);
    let result = c.r[3];
    (c.r[1], c.r[3], c.r[4]) = saved;
    result
}

/// The name of the current stage, from the game's scene controller: none before the first scene.
fn stage_name(c: &mut Cpu) -> Option<String> {
    let system = c.mem.r32(SYSTEM);
    if !ram(system) {
        return None;
    }
    let controller = c.mem.r32(system + CONTROLLER);
    if !ram(controller) {
        return None;
    }
    let stage = c.mem.read_cstr(controller + STAGE_NAME, 48);
    (!stage.is_empty() && stage.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(stage)
}

/// Whether a stage is one of the world maps (`WorldMap01Galaxy` to `WorldMap08Galaxy`).
fn is_world_map(stage: &str) -> bool {
    stage.starts_with("WorldMap")
}

/// Main loop frames between two times the renderer is told what scene it draws.
const TELL_EVERY: u64 = 4;

/// The main loop's frame: tells the renderer, now and then, whether the scene is a world map (what
/// is far off is lit by the light traced there, as it is nowhere else: see `sb4_render::set_world_map`).
pub fn tell_renderer(c: &mut Cpu) {
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    if FRAMES.fetch_add(1, Ordering::Relaxed) % TELL_EVERY == 0 {
        sb4_render::set_world_map(stage_name(c).is_some_and(|stage| is_world_map(&stage)));
    }
}

/// The main loop's frame (between two of the game's): looks at the game now and then.
pub fn sample(c: &mut Cpu) {
    let Some(state) = STATE.get() else { return };
    if FRAMES.fetch_add(1, Ordering::Relaxed) % EVERY != 0 {
        return;
    }
    if !state.enabled.load(Ordering::Relaxed) {
        state.presence.set(None);
        return;
    }
    let Some(names) = state.names.get() else { return };
    // Before the first scene the name is empty: nothing to say yet.
    let Some(stage) = stage_name(c) else { return };
    let system = c.mem.r32(SYSTEM);
    let controller = c.mem.r32(system + CONTROLLER);
    let mission = c.mem.r32(controller + SCENARIO);
    let (place, counted) = if stage == FILE_SELECT {
        (Place::Menu, false)
    } else if is_world_map(&stage) {
        (Place::Map(&stage), true)
    } else if call(c, fn_80056a20) != 0 {
        (Place::Ship, true)
    } else {
        (Place::Level { stage: &stage, mission }, true)
    };
    let state_line = if counted {
        let (stars, lives) = (call(c, fn_80024d50), call(c, fn_80023880));
        counts_line(state.language, stars, lives)
    } else {
        String::new()
    };
    state.presence.set(Some(Activity { details: names.details(place), state: state_line, started: state.started }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_world_maps_are_world_maps() {
        for map in ["WorldMap01Galaxy", "WorldMap06Galaxy", "WorldMap08Galaxy"] {
            assert!(is_world_map(map), "{map}");
        }
        for other in ["FileSelect", "MarioFaceShipGalaxy", "HomeCenterGalaxy", "CloudGardenGalaxy", "DigMineGalaxy"] {
            assert!(!is_world_map(other), "{other}");
        }
    }
}
