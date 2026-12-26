//! The file select of a multiworld: one file, the multiworld's, made without asking, with its numbers shown the way the multiworld
//! counts them.
//!
//! - Only the second file (the one in the middle) is shown; the other two never appear.
//! - A file that does not exist is made as soon as the file select is there, without the question.
//! - The buttons of the icon and of the erase are hidden, and so is the badge with the file's number in the bar of information.
//! - The bar says the Power Stars and the Green Stars apart, and the goal with the stars still to find instead of the world.

use crate::archipelago::{file_summary, ENABLED};
use sb4_runtime::Cpu;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

unsafe extern "Rust" {
    /// `FileSelectInfo::reflectInfo(this)`: the bar of information gets its texts.
    safe fn orig_fn_8046dcd0(c: &mut Cpu);
    /// `FileSelectItem::appear(this)`.
    safe fn orig_fn_8024cb00(c: &mut Cpu);
    /// `FileSelectItem::makeActorAppeared(this)`: an item is there as soon as it is made.
    safe fn orig_fn_8024cba0(c: &mut Cpu);
    /// `LiveActor::makeActorDead(this)`.
    safe fn fn_80237570(c: &mut Cpu);
    /// `FileSelectNumber::appear(this)`.
    safe fn orig_fn_8046e3f0(c: &mut Cpu);
    /// `FileSelectNumber::disappear(this)`.
    safe fn orig_fn_8046e4f0(c: &mut Cpu);
    /// `FileSelectButton::disappear(this)`.
    safe fn orig_fn_8046d140(c: &mut Cpu);
    /// `FileSelectItem::appearFellowModel(this)`: the character's head shows.
    safe fn orig_fn_8024dfe0(c: &mut Cpu);
    /// `FileSelectItem::killAllModels(this)`: the planet, the characters' heads and the Mii's face.
    safe fn fn_8024e030(c: &mut Cpu);
    /// `FileSelectItem::updateRotate(this)`: once a frame.
    safe fn orig_fn_8024d8f0(c: &mut Cpu);
    /// `FileSelectButton::appear(this)`: the buttons of the file select.
    safe fn orig_fn_8046d0c0(c: &mut Cpu);
    /// `FileSelector::exeFileSelect(this)`.
    safe fn orig_fn_80251a50(c: &mut Cpu);
    /// `FileSelector::exeCreateConfirm(this)`: the question "make a file?".
    safe fn orig_fn_80251fa0(c: &mut Cpu);
    /// `FileSelector::exeCreate(this)`: the file is made.
    safe fn orig_fn_80252090(c: &mut Cpu);
    /// `ButtonPaneController::forceToHide(this)`.
    safe fn fn_80461ab0(c: &mut Cpu);
    /// `MR::hidePane(layout, pane name)`.
    safe fn fn_8002edd0(c: &mut Cpu);
    /// `MR::showPane(layout, pane name)`.
    safe fn fn_8002ed50(c: &mut Cpu);
    /// `MR::setTextBoxMessageRecursive(layout, pane name, text)`.
    safe fn fn_8002e920(c: &mut Cpu);
    /// `LiveActorGroup::getActor(this, index)`.
    safe fn fn_802382a0(c: &mut Cpu);
    /// `FileSelectItem::isNew(this)`: the file does not exist.
    safe fn fn_8024cc70(c: &mut Cpu);
    /// `MR::getPane(layout, pane name)`.
    safe fn fn_80030b10(c: &mut Cpu);
    /// `TextBox::setTextBufferSize(text box, units)`: the room of its text (the game's own message sets it, and a longer text is cut).
    safe fn fn_805aa710(c: &mut Cpu);
    /// `LiveActor::setNerve(this, nerve)`.
    safe fn fn_80237980(c: &mut Cpu);
    safe fn fn_80021640(c: &mut Cpu); // MR::setupDrawForNW4RLayout(scale)
    safe fn fn_8049af10(c: &mut Cpu); // StarPointerFunction::getStarPointerDirector
    safe fn fn_805caee0(c: &mut Cpu); // GXSetVtxDesc
    safe fn fn_805cb330(c: &mut Cpu); // GXClearVtxDesc
    safe fn fn_805cb370(c: &mut Cpu); // GXSetVtxAttrFmt
    safe fn fn_805cba00(c: &mut Cpu); // GXSetNumTexGens
    safe fn fn_805cc730(c: &mut Cpu); // GXBegin
    safe fn fn_805cca20(c: &mut Cpu); // GXSetCullMode
    safe fn fn_805cdc20(c: &mut Cpu); // GXSetNumChans
    safe fn fn_805cdc50(c: &mut Cpu); // GXSetChanCtrl
    safe fn fn_805cf3f0(c: &mut Cpu); // GXSetTevOp
    safe fn fn_805cf930(c: &mut Cpu); // GXSetTevOrder
    safe fn fn_805cfa90(c: &mut Cpu); // GXSetNumTevStages
    safe fn fn_805cfe00(c: &mut Cpu); // GXSetBlendMode
    safe fn fn_805cfeb0(c: &mut Cpu); // GXSetZMode
    safe fn fn_805d05b0(c: &mut Cpu); // GXLoadPosMtxImm
    safe fn fn_805d0660(c: &mut Cpu); // GXSetCurrentMtx
}

/// The file the multiworld plays on (the one in the middle).
const FILE: u32 = 2;
/// `FileSelectItem`'s number of file.
const ITEM_FILE: u32 = 0x144;
/// The pictures of the game's font: the Power Star, the cross and the Green Star.
const PICTURES: [(u16, u16); 3] = [(7, 7), (16, 16), (31, 31)];

fn picture(units: &mut Vec<u16>, which: usize) {
    let (a, b) = PICTURES[which];
    units.extend_from_slice(&[0x0E, 3, a, 2, b]);
}

fn call(c: &mut Cpu, f: fn(&mut Cpu), r3: u32, r4: u32, r5: u32) -> u32 {
    c.r[3] = r3;
    c.r[4] = r4;
    c.r[5] = r5;
    f(c);
    c.r[3]
}

/// The character's head does not show: the logo of the multiworld is there in its place (drawn over the picture).
#[unsafe(no_mangle)]
pub fn hle_ap_file_head(c: &mut Cpu) {
    if !ENABLED.load(Ordering::Relaxed) {
        orig_fn_8024dfe0(c);
    }
}

/// The multiworld's file is on the screen: the logo is told, every frame.
#[unsafe(no_mangle)]
pub fn hle_ap_file_frame(c: &mut Cpu) {
    let this = c.r[3];
    orig_fn_8024d8f0(c);
    if ENABLED.load(Ordering::Relaxed) && c.mem.r32(this + ITEM_FILE) == FILE {
        let frame = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
        ALIVE_MS.store(now_ms(), Ordering::Relaxed);
        // Up once the screen has really shown a file (not under the title, nor at the boot), while the screen runs or a file is chosen.
        let on_screen = frame.wrapping_sub(SELECT_SEEN.load(Ordering::Relaxed)) < 20 || CHOSEN.load(Ordering::Relaxed);
        let _ = on_screen;
        // The planet and the heads give way to the logo: whichever of them is alive is put away (a dead one carries 1 at +0x70).
        let mut models = vec![c.mem.r32(this + 0x94), c.mem.r32(this + 0xa0)];
        let list = c.mem.r32(this + 0x9c);
        if list != 0 {
            models.extend((0..7).map(|i| c.mem.r32(list + i * 4)));
        }
        if models.iter().any(|&m| m != 0 && c.mem.r8(m + 0x70) == 0) {
            c.r[3] = this;
            fn_8024e030(c);
        }
    }
}

/// The files that are not the multiworld's are dead from the start: they are never seen nor pointed at.
#[unsafe(no_mangle)]
pub fn hle_ap_file_item_made(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) && c.mem.r32(c.r[3] + ITEM_FILE) != FILE {
        call(c, fn_80237570, c.r[3], 0, 0);
        return;
    }
    orig_fn_8024cba0(c);
}

/// The badge with the number of a file (1, 2, 3) over it never appears.
#[unsafe(no_mangle)]
pub fn hle_ap_file_number(c: &mut Cpu) {
    if !ENABLED.load(Ordering::Relaxed) {
        orig_fn_8046e3f0(c);
    }
}

/// ...and so does not go away.
#[unsafe(no_mangle)]
pub fn hle_ap_file_number_gone(c: &mut Cpu) {
    if !ENABLED.load(Ordering::Relaxed) {
        orig_fn_8046e4f0(c);
    }
}

/// Only the file in the middle appears.
#[unsafe(no_mangle)]
pub fn hle_ap_file_item_appear(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) && c.mem.r32(c.r[3] + ITEM_FILE) != FILE {
        return;
    }
    if ENABLED.load(Ordering::Relaxed) {
        // the planets come: the logo comes with them
        SELECT_SEEN.store(FRAME.load(Ordering::Relaxed).max(1), Ordering::Relaxed);
    }
    orig_fn_8024cb00(c);
}

/// The bar of information the multiworld's file select has, and whether a file is chosen (the buttons are there): the bar is
/// higher then, so it does not lie over the face.
static INFO: AtomicU32 = AtomicU32::new(0);
static CHOSEN: AtomicBool = AtomicBool::new(false);
/// How much higher the bar goes once a file is chosen (it is lower on the screen then than when a file is only pointed at).
const RAISE: f32 = 30.0;

fn place_info(c: &mut Cpu) {
    let info = INFO.load(Ordering::Relaxed);
    if info == 0 {
        return;
    }
    let root = crate::archipelago::guest_name(c, "RootPane");
    let pane = call(c, fn_80030b10, info, root, 0);
    if pane != 0 {
        let y = if CHOSEN.load(Ordering::Relaxed) { RAISE } else { 0.0 };
        c.mem.w32(pane + 0x30, y.to_bits());
    }
}

/// The buttons of the icon and of the erase are put away as soon as they appear.
#[unsafe(no_mangle)]
pub fn hle_ap_file_buttons(c: &mut Cpu) {
    let this = c.r[3];
    orig_fn_8046d0c0(c);
    if ENABLED.load(Ordering::Relaxed) {
        for at in [0x30, 0x34] {
            let button = c.mem.r32(this + at);
            if button != 0 {
                call(c, fn_80461ab0, button, 0, 0);
            }
        }
        CHOSEN.store(true, Ordering::Relaxed);
        place_info(c);
    }
}

/// The buttons go away: the file is not chosen any more.
#[unsafe(no_mangle)]
pub fn hle_ap_file_buttons_gone(c: &mut Cpu) {
    orig_fn_8046d140(c);
    if ENABLED.load(Ordering::Relaxed) {
        CHOSEN.store(false, Ordering::Relaxed);
        place_info(c);
    }
}

/// Gives the text boxes of a pane the room for a longer text than the game's own.
fn room(c: &mut Cpu, layout: u32, names: &[&str]) {
    for name in names {
        let at = crate::archipelago::guest_name(c, name);
        let pane = call(c, fn_80030b10, layout, at, 0);
        if pane != 0 {
            call(c, fn_805aa710, pane, 64, 0);
        }
    }
}

/// Sets the text of a pane (and what is under it) to `units`, kept in the block `which`.
fn say(c: &mut Cpu, layout: u32, pane: &str, which: usize, units: &[u16]) {
    if let Some(text) = crate::messages::fixed_text(&c.mem, which, units) {
        let name = crate::archipelago::guest_name(c, pane);
        call(c, fn_8002e920, layout, name, text);
    }
}

/// The bar of information: the player's name, no number of file nor date, the stars of each kind, the goal in place of the world,
/// and all of it higher on the screen.
#[unsafe(no_mangle)]
pub fn hle_ap_file_info(c: &mut Cpu) {
    let this = c.r[3];
    orig_fn_8046dcd0(c);
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    ARMED.store(true, Ordering::Relaxed);
    let (power, green, goal) = file_summary();
    for pane in ["FileNumber", "SaveTime", "MissCounter"] {
        let name = crate::archipelago::guest_name(c, pane);
        call(c, fn_8002edd0, this, name, 0);
    }
    // The bar goes up once a file is chosen (the root pane, which no animation moves).
    INFO.store(this, Ordering::Relaxed);
    place_info(c);
    // The two lines of stars are longer than the game's one: the boxes get wider (to the left of their right edge), or the number wraps.
    for name in ["ShaStarNum", "TxtStarNum"] {
        let at = crate::archipelago::guest_name(c, name);
        let pane = call(c, fn_80030b10, this, at, 0);
        if pane != 0 {
            c.mem.w32(pane + 0x4c, 420.0f32.to_bits());
        }
    }
    room(c, this, &["ShaName", "TxtName", "ShaNameJpJa", "TxtNameJpJa", "ShaStarNum", "TxtStarNum", "TxtMessage"]);
    let player: Vec<u16> = crate::archipelago::slot_name().encode_utf16().take(40).collect();
    if !player.is_empty() {
        say(c, this, "FileName", 2, &player);
    }
    let mut stars = Vec::new();
    picture(&mut stars, 0);
    picture(&mut stars, 1);
    stars.extend(power.to_string().encode_utf16());
    stars.extend(" ".encode_utf16());
    picture(&mut stars, 2);
    picture(&mut stars, 1);
    stars.extend(green.to_string().encode_utf16());
    say(c, this, "Star", 0, &stars);
    let units: Vec<u16> = goal.encode_utf16().collect();
    let pane = crate::archipelago::guest_name(c, "Message");
    call(c, fn_8002ed50, this, pane, 0);
    say(c, this, "Message", 1, &units);
}

/// The file select was asked to make the file once; it is asked again only when the file is there and gone again.
static ASKED: AtomicBool = AtomicBool::new(false);
static SELECTOR: AtomicU32 = AtomicU32::new(0);
static ARMED: AtomicBool = AtomicBool::new(false);
static FRAME: AtomicU32 = AtomicU32::new(0);
/// When (wall clock, ms) the file select screen last ran a frame.
static ALIVE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

static SELECT_SEEN: AtomicU32 = AtomicU32::new(0);

/// A file that does not exist is chosen on its own, as a press on it would do.
#[unsafe(no_mangle)]
pub fn hle_ap_file_select(c: &mut Cpu) {
    let this = c.r[3];
    orig_fn_80251a50(c);
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    SELECTOR.store(this, Ordering::Relaxed);
    // The file select really is the screen (the items live from the boot, under the title).
    SELECT_SEEN.store(FRAME.load(Ordering::Relaxed), Ordering::Relaxed);
    let group = c.mem.r32(this + 0x98);
    if group == 0 {
        return;
    }
    let item = call(c, fn_802382a0, group, 1, 0);
    if item == 0 {
        return;
    }
    let new = call(c, fn_8024cc70, item, 0, 0) & 0xFF != 0;
    if !new {
        ASKED.store(false, Ordering::Relaxed);
    } else if !ASKED.swap(true, Ordering::Relaxed) {
        c.mem.w32(this + 0xb0, item);
        // the nerve of "make a file?" (the one a press on a new file goes to)
        let nerve = c.r[13].wrapping_sub(0x3d88);
        call(c, fn_80237980, this, nerve, 0);
    }
}

/// With the multiworld, the question "make a file?" is answered yes as soon as it is asked.
#[unsafe(no_mangle)]
pub fn hle_ap_file_create_confirm(c: &mut Cpu) {
    if !ENABLED.load(Ordering::Relaxed) {
        orig_fn_80251fa0(c);
        return;
    }
    let this = c.r[3];
    // the nerve that makes the file
    let nerve = c.r[13].wrapping_sub(0x3d80);
    call(c, fn_80237980, this, nerve, 0);
}

/// With the multiworld, a new file is not asked for its icon (the file select shows the multiworld's logo): the game goes on as if the
/// first icon, Mario's, had been chosen and confirmed.
#[unsafe(no_mangle)]
pub fn hle_ap_file_create(c: &mut Cpu) {
    let this = c.r[3];
    orig_fn_80252090(c);
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let spine = c.mem.r32(this + 0x58);
    // `MiiSelectStartFirst` is what the game goes to; `MiiCreateWait` is where the chosen icon is stored.
    if spine != 0 && c.mem.r32(spine + 8) == c.r[13].wrapping_sub(0x3d78) {
        let nerve = c.r[13].wrapping_sub(0x3d60);
        call(c, fn_80237980, this, nerve, 0);
    }
}

// ---------------------------------------------------------------------------------------------------------------------------
// The logo of the multiworld, drawn by the game itself with the graphics chip's own commands, right after the bar of
// information (so it is under the pointer, which the game draws last, and it is where the game's pictures are).

static LOGO_CHOSEN: AtomicU32 = AtomicU32::new(0);
static LOGO_SPIN: AtomicU32 = AtomicU32::new(0);
static LOGO_UP: AtomicU32 = AtomicU32::new(0);
static MATRIX: Mutex<u32> = Mutex::new(0);

const FIFO: u32 = 0xCC00_8000;

fn gx(c: &mut Cpu, f: fn(&mut Cpu), args: &[u32]) {
    for (i, a) in args.iter().enumerate() {
        c.r[3 + i] = *a;
    }
    f(c);
}

fn fifo_f32(c: &Cpu, v: f32) {
    c.mem.w32(FIFO, v.to_bits());
}

/// Just before the game draws its pointer (which is drawn last), the logo is drawn in the layout's own space (the screen is 608 by
/// 456 units, the origin at the middle, y up): so the pointer is in front of it, and it is there whether or not a file is pointed.
#[unsafe(no_mangle)]
pub fn hle_ap_pointer_draw(c: &mut Cpu) {
    let this = c.r[3];
    // only the first player's pointer carries it (the second's would draw it over the first's hand)
    fn_8049af10(c);
    let first = c.mem.r32(c.r[3].wrapping_add(8));
    c.r[3] = this;
    if this != first {
        crate::vr_pointer::pointer_draw(c);
        return;
    }
    let seen = SELECT_SEEN.load(Ordering::Relaxed);
    // The file select has not run for a moment (a galaxy, a warp): the pointer is the game's own again, with no logo.
    if now_ms().saturating_sub(ALIVE_MS.load(Ordering::Relaxed)) > 400 {
        CHOSEN.store(false, Ordering::Relaxed);
        c.r[3] = this;
        crate::vr_pointer::pointer_draw(c);
        return;
    }
    if ENABLED.load(Ordering::Relaxed) && seen != 0 {
        let frame = FRAME.load(Ordering::Relaxed);
        // The screen has run its selection: the logo stays while it runs, while a file is chosen and through the moment between a
        // press and the buttons (about two seconds at most); at the boot and under the title the selection has not run.
        let chosen = CHOSEN.load(Ordering::Relaxed);
        if chosen {
            // a chosen file keeps the screen alive: the window after the last press starts when it is let go
            SELECT_SEEN.store(frame.max(1), Ordering::Relaxed);
        }
        if frame.wrapping_sub(seen) < 150 || chosen {
            draw_logo(c);
        }
    }
    c.r[3] = this;
    crate::vr_pointer::pointer_draw(c);
}

fn draw_logo(c: &mut Cpu) {
    // the layouts' own setup (projection, no culling, no depth), with the number the layouts' manager gives it
    let r3 = c.r[3];
    let scale = f32::from_bits(c.mem.r32(c.r[2].wrapping_add(0x2848)));
    c.f[1] = sb4_runtime::Ps::s(scale as f64);
    fn_80021640(c);
    c.r[3] = r3;
    let chosen_target = if CHOSEN.load(Ordering::Relaxed) { 1.0f32 } else { 0.0 };
    let mut chosen = f32::from_bits(LOGO_CHOSEN.load(Ordering::Relaxed));
    chosen += (chosen_target - chosen).clamp(-0.06, 0.06);
    LOGO_CHOSEN.store(chosen.to_bits(), Ordering::Relaxed);
    let ease = chosen * chosen * (3.0 - 2.0 * chosen);
    let up = (LOGO_UP.fetch_add(1, Ordering::Relaxed) as f32 / 15.0).min(1.0);
    let spin = f32::from_bits(LOGO_SPIN.load(Ordering::Relaxed)) + 0.02;
    LOGO_SPIN.store(spin.to_bits(), Ordering::Relaxed);

    let height = 456.0 * (0.36 + 0.10 * ease) * (0.6 + 0.4 * up);
    let width = height * 840.0 / 873.0;
    let (cx, cy) = (5.0f32, 456.0 * (0.5 - (0.556 + 0.054 * ease)));
    let half = 0.06 * height;
    let (sin, cos) = spin.sin_cos();
    let pieces = &sb4_look::file_logo_shape::PIECES;
    let tris = &sb4_look::file_logo_shape::TRIANGLES;

    // the quads of the edge and the triangles of the face, flat colours: positions on the layout (x, y) and the colour
    // the layouts are stretched sideways on a wide screen: the logo is narrowed by as much
    let at = |p: (f32, f32), z: f32| (cx + ((p.0 - 0.5) * width * cos + z * sin) * 0.75, cy - (p.1 - 0.5) * height);
    let mut quads: Vec<(f32, [(f32, f32); 4], [u8; 3])> = Vec::new();
    for (rgb, outline) in pieces.iter() {
        let n = outline.len();
        for i in 0..n {
            let (p, q) = (outline[i], outline[(i + 1) % n]);
            let dy = (q.1 - p.1) * height;
            // the outward normal (dy, -dx) faces the viewer when its depth, -nx * sin, is positive
            if dy * sin >= 0.0 {
                continue;
            }
            let depth = -((p.0 + q.0) * 0.5 - 0.5) * width * sin;
            quads.push((depth, [at(p, half), at(q, half), at(q, -half), at(p, -half)], [(rgb[0] as f32 * 0.6) as u8, (rgb[1] as f32 * 0.6) as u8, (rgb[2] as f32 * 0.6) as u8]));
        }
    }
    quads.sort_by(|a, b| a.0.total_cmp(&b.0));
    let face_z = if cos >= 0.0 { half } else { -half };
    let mut count = quads.len() as u32 * 6;
    for t in tris.iter() {
        count += t.len() as u32;
    }

    // a matrix that moves nothing: the vertices are already in layout units
    let matrix = {
        let mut m = MATRIX.lock().unwrap_or_else(|e| e.into_inner());
        if *m == 0 {
            *m = crate::messages::scratch(&c.mem, 64);
        }
        *m
    };
    for (i, v) in [1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0].iter().enumerate() {
        c.mem.w32(matrix + i as u32 * 4, v.to_bits());
    }
    gx(c, fn_805cb330, &[]); // GXClearVtxDesc
    gx(c, fn_805caee0, &[9, 1]); // position: direct
    gx(c, fn_805caee0, &[11, 1]); // colour 0: direct
    gx(c, fn_805cb370, &[7, 9, 1, 4, 0]); // format 7: positions x y z as floats
    gx(c, fn_805cb370, &[7, 11, 1, 5, 0]); // colours as 8-bit RGBA
    gx(c, fn_805cdc20, &[1]); // one colour channel
    gx(c, fn_805cdc50, &[4, 0, 0, 1, 0, 0, 2]); // no light: the colour is the vertex's
    gx(c, fn_805cba00, &[0]); // no texture
    gx(c, fn_805cfa90, &[1]);
    gx(c, fn_805cf930, &[0, 0xFF, 0xFF, 4]);
    gx(c, fn_805cf3f0, &[0, 4]); // the colour goes through
    gx(c, fn_805cfeb0, &[0, 7, 0]); // no depth: far to near
    gx(c, fn_805cfe00, &[1, 4, 5, 0xC]); // blending on (the pieces are opaque)
    gx(c, fn_805cca20, &[0]); // both sides
    gx(c, fn_805d05b0, &[matrix, 0]);
    gx(c, fn_805d0660, &[0]);
    gx(c, fn_805cc730, &[0x90, 7, count]); // triangles
    let alpha = 255u32;
    let put = |c: &Cpu, p: (f32, f32), rgb: [u8; 3]| {
        fifo_f32(c, p.0);
        fifo_f32(c, p.1);
        fifo_f32(c, 0.0);
        c.mem.w32(FIFO, (rgb[0] as u32) << 24 | (rgb[1] as u32) << 16 | (rgb[2] as u32) << 8 | alpha);
    };
    for (_, q, rgb) in &quads {
        for k in [0usize, 1, 2, 0, 2, 3] {
            put(c, q[k], *rgb);
        }
    }
    for ((rgb, outline), list) in pieces.iter().zip(tris.iter()) {
        for &i in list.iter() {
            put(c, at(outline[i as usize], face_z), *rgb);
        }
    }
}
