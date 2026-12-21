//! A test ground on the Starship (`debug_ship` of `archipelago.toml`, on by default while the mod is made): the power-ups of every
//! form, the Yoshi egg and his fruits, and a Power Star, a Green Star and a Grand Star stand around Mario's place on the deck.
//!
//! The ship's own placement (the rows of its `ObjInfo` tables) is not touched. What is done instead:
//!
//! - **The objects are added to the placement the game is about to run** (`fn_80456490`, which creates the objects of one table, group
//!   by group of names). Each new object gets a group of its own whose single element is a copy of the data of a real row of the table
//!   (so that the game finds which zone the row belongs to), and the values the game reads from that row for these objects are given
//!   by the hooks of `JMapInfoIter::getValue` (the name, the position, the rotation, the numbers of the parameters).
//! - **The archives of the forms are mounted** with the ones of the ship (`fn_8045AA60`, the mounts of a stage's `UseResource` list),
//!   the way the stages that have those forms list them. The models of the power-ups, of Yoshi and of the stars are in every stage.
//!   What each object needs of Mario's own resources the game switches on itself when the object is created (`enablePlayerResource`).

use crate::archipelago::{log, ENABLED, LOG_DIR};
use sb4_runtime::{Cpu, Mem};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

unsafe extern "Rust" {
    /// The creation of the objects of one table of the placement: `(list)`, `*list` is the first group.
    safe fn orig_fn_80456490(c: &mut Cpu);
    /// The pass before the creation (`callPostCreation` of every object of one table, which switches on the resources of Mario's
    /// forms): `(list)`.
    safe fn orig_fn_804563e0(c: &mut Cpu);
    /// `ScenarioData::isPowerStarTypeGreen(this, scenario)` and `isPowerStarTypeHidden(this, scenario)`.
    safe fn orig_fn_804cb8e0(c: &mut Cpu);
    safe fn orig_fn_804cb880(c: &mut Cpu);
    /// `JMapInfoIter::getValue<f>(this, name, out)`.
    safe fn orig_fn_8000c000(c: &mut Cpu);
    /// `JMapInfoIter::getValue<l>(this, name, out)`.
    safe fn orig_fn_8000c080(c: &mut Cpu);
    /// `JMapInfoIter::getValue<const char*>(this, name, out)`.
    safe fn orig_fn_800175f0(c: &mut Cpu);
    /// The mounts of the archives of a stage's `UseResource` list: `(stage name)`.
    safe fn orig_fn_8045aa60(c: &mut Cpu);
    /// `operator new(size)`.
    safe fn fn_80501850(c: &mut Cpu);
    /// `MR::mountAsyncArchive(path, heap, 0, 1)`.
    safe fn fn_80025af0(c: &mut Cpu);
    /// `MR::isFileExist(path, bool)`.
    safe fn fn_80025520(c: &mut Cpu);
    /// `MR::getFileCacheHeap()` and `MR::getPlayerCacheHeap()`.
    safe fn fn_80040dd0(c: &mut Cpu);
    safe fn fn_80040de0(c: &mut Cpu);
    /// `(path, table, count)`: the path the table of pairs (Mario's archive, Luigi's) has for this one, or null.
    safe fn fn_8045a9e0(c: &mut Cpu);
    /// `TalkMessageCtrl::startTalk(this)`, and `TalkFunction::onTalkStateNone(ctrl)`.
    safe fn orig_fn_8037a970(c: &mut Cpu);
    safe fn fn_8037b7a0(c: &mut Cpu);
    /// `MR::getSceneObjHolder()`, `SceneObjHolder::getObj(holder, number)` and `TalkDirector::getTalkingActor(director)`.
    safe fn fn_8045a970(c: &mut Cpu);
    safe fn fn_80459a00(c: &mut Cpu);
    safe fn fn_80379cd0(c: &mut Cpu);
    /// `MR::isPlayerLuigi()`.
    safe fn fn_80023950(c: &mut Cpu);
}

/// `debug_ship` of `archipelago.toml`.
pub static ON: AtomicBool = AtomicBool::new(true);

/// The table of the pairs of archives (Mario's, Luigi's) of the players, the one `fn_8045AA60` looks the forms up in.
const PLAYER_PAIRS: u32 = 0x806f_0d88;
const PLAYER_PAIRS_LEN: u32 = 0x12;

/// The objects: the name of the placement, and the numbers of its parameters (`Obj_arg0`…). The names are the ones the game's factory knows.
const OBJECTS: &[(&str, [i32; 8])] = &[
    ("MorphItemNeoBee", [-1; 8]),
    ("MorphItemNeoTeresa", [-1; 8]),
    ("MorphItemNeoHopper", [-1; 8]),
    ("MorphItemNeoFire", [-1; 8]),
    ("MorphItemRock", [-1; 8]),
    ("SpinCloudItem", [-1; 8]),
    ("BenefitItemInvincible", [-1; 8]),
    ("YoshiEgg", [-1; 8]),
    ("DashFruit", [-1; 8]),
    ("BalloonFruit", [-1; 8]),
    ("LightFruit", [-1; 8]),
    ("PowerStar", [1, -1, -1, -1, -1, -1, -1, -1]),
    ("GreenStar", [2, -1, -1, -1, -1, -1, -1, -1]),
    ("GrandStar", [3, -1, -1, -1, -1, -1, -1, -1]),
];

/// The archives mounted for the forms and what the objects use (as the stages that have them list them).
const ARCHIVES: &[&str] = &[
    "BeeMario", "BeeMarioWing", "HopperMario", "InfernoMario", "MarioFireBall", "TeresaMario", "RockMario", "RockMarioRollingRock",
    "RockMarioRollingRockBlur", "RockMarioRollingRockBreak", "MarioFreezeIce", "InvincibleMario", "InvincibleMarioHandL",
    "InvincibleMarioHandR", "ItemBubble", "PowerUpInvincible", "PowerStarHalo", "DashFruit", "DashFruitStem", "BalloonFruit",
    "YoshiBalloon", "LightFruit", "YoshiLightAreaModel",
];

/// Where Mario stands on the deck (`GeneralPos` of the ship's table), and how far from there the objects are.
const CENTER: [f32; 3] = [0.0, 2150.0, 418.0];
const RING_INNER: f32 = 330.0;
const RING_OUTER: f32 = 560.0;

struct Placed {
    /// The element's data's iterator (what the game gives `getValue`).
    iter: u32,
    name: String,
    pos: [f32; 3],
    rot: [f32; 3],
    args: [i32; 8],
    id: i32,
    /// The line of the Luma's talk (`MessageId`), -1 for the others.
    msg: i32,
}

static PLACED: Mutex<Vec<Placed>> = Mutex::new(Vec::new());
/// The objects are added once in each time the ship's stage is loaded.
static DONE: AtomicBool = AtomicBool::new(false);
/// Some objects are placed: the hooks of `getValue` have something to answer.
static ANY: AtomicBool = AtomicBool::new(false);

/// The Luma Shop is open in this slot: its Luma is added to the ship (even when the test ground is off).
pub static SHOP: AtomicBool = AtomicBool::new(false);
/// `shop_luma` of `archipelago.toml`.
pub static SHOP_LUMA: AtomicBool = AtomicBool::new(true);
/// Where the shop's Luma stands (the game's own talk code asks for it by the position of its actor).
const SHOP_POS: [f32; 3] = [260.0, 2125.0, 1480.0];
/// The colour of the Luma (`shop_luma_color` of `archipelago.toml`).
pub static SHOP_COLOR: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(3);

fn shop_on() -> bool {
    SHOP.load(Ordering::Relaxed) && SHOP_LUMA.load(Ordering::Relaxed) && ENABLED.load(Ordering::Relaxed)
}

fn wanted() -> bool {
    active() || shop_on()
}

fn active() -> bool {
    ON.load(Ordering::Relaxed) && ENABLED.load(Ordering::Relaxed)
}

fn note(text: &str) {
    if let Some(dir) = LOG_DIR.get() {
        log(dir, &format!("[debug ship] {text}"));
    }
}

/// Guest memory from the game's heap, zeroed.
fn alloc(c: &mut Cpu, size: u32) -> u32 {
    c.r[3] = size;
    fn_80501850(c);
    let at = c.r[3];
    if at != 0 && Mem::is_ram(at, size) {
        for off in (0..size).step_by(4) {
            c.mem.w32(at + off, 0);
        }
    }
    at
}

fn alloc_str(c: &mut Cpu, text: &str) -> u32 {
    let at = alloc(c, (text.len() as u32 + 4) & !3);
    if at != 0 {
        c.mem.write_bytes(at, text.as_bytes());
        c.mem.w8(at + text.len() as u32, 0);
    }
    at
}

/// The position of the `i`th object of `n`: the first ones on the inner ring, the others on the outer one.
fn place(i: usize, n: usize) -> ([f32; 3], [f32; 3]) {
    let inner = n.min(8).max(1);
    let (ring, index, count) = if i < inner { (RING_INNER, i, inner) } else { (RING_OUTER, i - inner, (n - inner).max(1)) };
    let angle = std::f32::consts::TAU * index as f32 / count as f32 + if i < inner { 0.0 } else { 0.3 };
    let pos = [CENTER[0] + ring * angle.sin(), CENTER[1], CENTER[2] + ring * angle.cos()];
    // Facing Mario's place.
    let yaw = (-angle.sin()).atan2(-angle.cos()).to_degrees();
    (pos, [0.0, yaw, 0.0])
}

/// Is this list the ship's table of objects? Adds the objects to it when it is.
fn inject(c: &mut Cpu, list: u32) {
    if !Mem::is_ram(list, 4) {
        return;
    }
    let mut node = c.mem.r32(list);
    let (mut ship, mut template, mut guard) = (false, 0u32, 0);
    while node != 0 && Mem::is_ram(node, 16) && guard < 4096 {
        guard += 1;
        let info = c.mem.r32(node);
        if Mem::is_ram(info, 16) {
            let name = c.mem.read_cstr(c.mem.r32(info), 64);
            if name == "MarioFaceShipPlanet" || name == "MarioFaceShipPlanetCore" {
                ship = true;
            }
            let first = c.mem.r32(info + 0xc);
            if (template == 0 || name == "KickStone") && Mem::is_ram(first, 16) {
                let data = c.mem.r32(first);
                if Mem::is_ram(data, 0x20) {
                    template = data;
                }
            }
        }
        node = c.mem.r32(node + 0xc);
    }
    if !ship || template == 0 {
        return;
    }
    DONE.store(true, Ordering::Relaxed);
    let mut placed = Vec::new();
    let mut first_new = c.mem.r32(list);
    // What is added: the test ground's objects, and the shop's Luma (a talking one like the Luma of the deck, facing the middle of it).
    let mut specs: Vec<(&str, [i32; 8], [f32; 3], [f32; 3], i32)> = Vec::new();
    if active() {
        for (i, (name, args)) in OBJECTS.iter().enumerate() {
            let (pos, rot) = place(i, OBJECTS.len());
            specs.push((name, *args, pos, rot, -1));
        }
    }
    if shop_on() {
        let yaw = (-(SHOP_POS[0] - CENTER[0])).atan2(-(SHOP_POS[2] - CENTER[2])).to_degrees();
        specs.push(("Tico", [SHOP_COLOR.load(Ordering::Relaxed), -1, -1, -1, -1, -1, -1, -1], SHOP_POS, [0.0, yaw, 0.0], 1));
    }
    for (i, (name, args, pos, rot, msg)) in specs.iter().enumerate().rev() {
        let data = alloc(c, 0x30);
        let element = alloc(c, 0x10);
        let info = alloc(c, 0x10);
        let group = alloc(c, 0x10);
        let text = alloc_str(c, name);
        if data == 0 || element == 0 || info == 0 || group == 0 || text == 0 {
            note("out of memory: the objects are not added");
            return;
        }
        // The copy of the real row's data (the iterator is at +0x10: the table and the row).
        for off in (0..0x30).step_by(4) {
            let word = c.mem.r32(template + off);
            c.mem.w32(data + off, word);
        }
        c.mem.w32(element, data);
        c.mem.w32(info, text);
        c.mem.w32(info + 4, u32::MAX);
        c.mem.w32(info + 0xc, element);
        c.mem.w32(group, info);
        c.mem.w32(group + 0xc, first_new);
        first_new = group;
        placed.push(Placed { iter: data + 0x10, name: (*name).to_string(), pos: *pos, rot: *rot, args: *args, id: 9000 + i as i32, msg: *msg });
    }
    c.mem.w32(list, first_new);
    note(&format!("{} objects added to the ship's placement (copy of the row at {template:#x})", placed.len()));
    *PLACED.lock().unwrap() = placed;
    ANY.store(true, Ordering::Relaxed);
}

/// The pass over the objects of one table before they are created: the forms of Mario only get their models if an object of the
/// table switched their resources on here, so the added objects have to be in the table already.
#[unsafe(no_mangle)]
pub fn hle_ap_prepass(c: &mut Cpu) {
    let list = c.r[3];
    if wanted() && !DONE.load(Ordering::Relaxed) {
        inject(c, list);
    }
    c.r[3] = list;
    orig_fn_804563e0(c);
}

/// A star taken on the ship asks the data of a galaxy that does not have any (`MarioFaceShipGalaxy`): the data is null and the game
/// reads its first words. Green is answered "no" and hidden "no" when there is no data.
#[unsafe(no_mangle)]
pub fn hle_ap_star_green(c: &mut Cpu) {
    if c.r[3] == 0 {
        c.r[3] = 0;
        return;
    }
    orig_fn_804cb8e0(c);
}

#[unsafe(no_mangle)]
pub fn hle_ap_star_hidden(c: &mut Cpu) {
    if c.r[3] == 0 {
        c.r[3] = 0;
        return;
    }
    orig_fn_804cb880(c);
}

/// The creation of the objects of one table of the placement.
#[unsafe(no_mangle)]
pub fn hle_ap_place(c: &mut Cpu) {
    let list = c.r[3];
    if wanted() && !DONE.load(Ordering::Relaxed) {
        inject(c, list);
    }
    c.r[3] = list;
    orig_fn_80456490(c);
}

fn with_placed<R>(iter: u32, f: impl FnOnce(&Placed) -> R) -> Option<R> {
    let placed = PLACED.lock().ok()?;
    placed.iter().find(|p| p.iter == iter).map(f)
}

fn has_placed() -> bool {
    ANY.load(Ordering::Relaxed)
}

/// What the game reads as a float from a row of the objects: where it is, how it faces and how big it is.
#[unsafe(no_mangle)]
pub fn hle_ap_val_f(c: &mut Cpu) {
    if has_placed() {
        let (iter, name, out) = (c.r[3], c.r[4], c.r[5]);
        let key = c.mem.read_cstr(name, 32);
        let v = with_placed(iter, |p| match key.as_str() {
            "pos_x" => Some(p.pos[0]),
            "pos_y" => Some(p.pos[1]),
            "pos_z" => Some(p.pos[2]),
            "dir_x" => Some(p.rot[0]),
            "dir_y" => Some(p.rot[1]),
            "dir_z" => Some(p.rot[2]),
            "scale_x" | "scale_y" | "scale_z" => Some(1.0),
            _ => None,
        })
        .flatten();
        if let Some(v) = v {
            if Mem::is_ram(out, 4) {
                c.mem.w32(out, v.to_bits());
                c.r[3] = 1;
                return;
            }
        }
    }
    orig_fn_8000c000(c);
}

/// The whole numbers: the parameters, the identifier, and the links to other objects, switches and cameras (none).
#[unsafe(no_mangle)]
pub fn hle_ap_val_l(c: &mut Cpu) {
    if has_placed() {
        let (iter, name, out) = (c.r[3], c.r[4], c.r[5]);
        let key = c.mem.read_cstr(name, 32);
        let v = with_placed(iter, |p| {
            if let Some(n) = key.strip_prefix("Obj_arg") {
                return n.parse::<usize>().ok().and_then(|n| p.args.get(n).copied());
            }
            match key.as_str() {
                "l_id" => Some(p.id),
                "MessageId" => Some(p.msg),
                "CastId" => Some(-1),
                "GroupId" | "ClippingGroupId" | "CameraSetId" | "DemoGroupId" | "MapParts_ID" | "Obj_ID" | "CommonPath_ID" | "ShapeModelNo"
                | "SW_APPEAR" | "SW_DEAD" | "SW_A" | "SW_B" | "SW_AWAKE" | "SW_PARAM" | "CameraId" => Some(-1),
                _ => None,
            }
        })
        .flatten();
        if let Some(v) = v {
            if Mem::is_ram(out, 4) {
                c.mem.w32(out, v as u32);
                c.r[3] = 1;
                return;
            }
        }
    }
    orig_fn_8000c080(c);
}

/// The text: the name of the object (a few classes ask for it again, with the iterator, to find their model).
#[unsafe(no_mangle)]
pub fn hle_ap_val_s(c: &mut Cpu) {
    if has_placed() {
        let (iter, name, out) = (c.r[3], c.r[4], c.r[5]);
        let key = c.mem.read_cstr(name, 32);
        if key == "name" || key == "type" {
            let text = with_placed(iter, |p| p.name.clone());
            if let Some(text) = text {
                // The string is kept as long as the object is (it is a guest string of the group's, found again by its text).
                if let Some(at) = find_name(c, &text) {
                    if Mem::is_ram(out, 4) {
                        c.mem.w32(out, at);
                        c.r[3] = 1;
                        return;
                    }
                }
            }
        }
    }
    orig_fn_800175f0(c);
}

/// The guest strings of the names given to the groups, by their text.
static NAME_PTRS: Mutex<Vec<(String, u32)>> = Mutex::new(Vec::new());

fn find_name(c: &mut Cpu, text: &str) -> Option<u32> {
    let mut names = NAME_PTRS.lock().ok()?;
    if let Some((_, at)) = names.iter().find(|(t, _)| t == text) {
        if Mem::is_ram(*at, 4) && c.mem.read_cstr(*at, 64) == text {
            return Some(*at);
        }
    }
    names.retain(|(t, _)| t != text);
    let at = alloc_str(c, text);
    if at == 0 {
        return None;
    }
    names.push((text.to_string(), at));
    Some(at)
}

/// The mounts of the archives of a stage: the ship gets the ones of the forms and of the objects too.
#[unsafe(no_mangle)]
pub fn hle_ap_stage_res(c: &mut Cpu) {
    let stage = c.r[3];
    // A new stage: the objects of the last one are gone.
    DONE.store(false, Ordering::Relaxed);
    ANY.store(false, Ordering::Relaxed);
    if let Ok(mut p) = PLACED.lock() {
        p.clear();
    }
    if let Ok(mut n) = NAME_PTRS.lock() {
        n.clear();
    }
    let ship = active() && Mem::is_ram(stage, 4) && c.mem.read_cstr(stage, 64) == "MarioFaceShipGalaxy";
    orig_fn_8045aa60(c);
    if ship {
        mount_all(c);
    }
}

fn mount_all(c: &mut Cpu) {
    let saved = (c.r[1], c.r[3], c.r[4]);
    c.r[1] -= 256;
    let at = c.r[1] + 64;
    let luigi = {
        fn_80023950(c);
        c.r[3] & 0xff != 0
    };
    fn_80040dd0(c);
    let file_heap = c.r[3];
    fn_80040de0(c);
    let player_heap = c.r[3];
    let mut mounted = 0;
    for name in ARCHIVES {
        let path = format!("/ObjectData/{name}.arc");
        c.mem.write_bytes(at, path.as_bytes());
        c.mem.w8(at + path.len() as u32, 0);
        // The players' own archives are in the table of pairs (and are mounted from the players' heap).
        c.r[3] = at;
        c.r[4] = PLAYER_PAIRS;
        c.r[5] = PLAYER_PAIRS_LEN;
        fn_8045a9e0(c);
        let pair = c.r[3];
        let (final_path, heap) = if pair != 0 { (if luigi { pair } else { at }, player_heap) } else { (at, file_heap) };
        c.r[3] = final_path;
        c.r[4] = 1;
        fn_80025520(c);
        if c.r[3] & 0xff == 0 {
            note(&format!("{path}: not in the game's files, not mounted"));
            continue;
        }
        c.r[3] = final_path;
        c.r[4] = heap;
        c.r[5] = 0;
        c.r[6] = 1;
        fn_80025af0(c);
        mounted += 1;
    }
    note(&format!("{mounted} archives mounted with the ship's"));
    c.r[1] = saved.0;
    c.r[3] = saved.1;
    c.r[4] = saved.2;
}

static FRAME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The last frame the game asked to talk to the shop's Luma (or the board was open).
static NEAR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LAST_ASK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The talk control of the shop's Luma while the game makes it talk (0: it does not).
static TALK_CTRL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);


/// The words the talk shows are the ones its node controller holds (taken from the message file when the node was last set up,
/// not when the talk starts): the shop's replace them, and the game puts its own back once the talk is over.
fn put_words(c: &mut Cpu, ctrl: u32) {
    if !Mem::is_ram(ctrl, 0x24) {
        return;
    }
    let node = c.mem.r32(ctrl + 0x18);
    if !Mem::is_ram(node, 0x20) {
        return;
    }
    if let Some(at) = crate::messages::shop_words(&c.mem) {
        c.mem.w32(node + 0xc, at);
    }
}

/// Once a frame: while the board is open the Luma counts as still being asked (so it is not opened again on closing, with Mario next to it).
/// When the Luma's talk is over, the board opens.
/// The actor the game's talk director is talking for (0 when there is no talk, or only a short bubble that appears by itself).
fn talking_actor(c: &mut Cpu) -> u32 {
    fn_8045a970(c);
    c.r[4] = 0x1a;
    fn_80459a00(c);
    if c.r[3] == 0 {
        return 0;
    }
    fn_80379cd0(c);
    c.r[3]
}

pub fn frame(c: &mut Cpu, board_open: bool) {
    let f = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
    let ctrl = TALK_CTRL.load(Ordering::Relaxed);
    if ctrl != 0 {
        let since = f.saturating_sub(TALK_STARTED.load(Ordering::Relaxed));
        let state = if Mem::is_ram(ctrl, 0x24) { c.mem.r32(ctrl + 0x20) } else { 0 };
        // Only the shop's Luma counts: another one talking is none of the shop's business.
        let host = if Mem::is_ram(ctrl, 0x24) { c.mem.r32(ctrl + 0x14) } else { 0 };
        let talking = host != 0 && talking_actor(c) == host;
        if state != 0 && talking {
            TALK_SEEN.store(true, Ordering::Relaxed);
            put_words(c, ctrl);
        }
        let seen = TALK_SEEN.load(Ordering::Relaxed);
        // The talk is over once the game has had it going and the talk director is done with it (or it never began).
        if (seen && !talking) || (!seen && since > 180) {
            TALK_CTRL.store(0, Ordering::Relaxed);
            TALK_SEEN.store(false, Ordering::Relaxed);
            if seen && !board_open {
                sb4_look::shop::request_open();
            }
        }
    }
    // The game shows its own "A" prompt over a Luma that can be talked to.
    sb4_look::shop::set_prompt(false);
    if board_open {
        LAST_ASK.store(f, Ordering::Relaxed);
    }
}

/// The game has had the Luma's talk going (its state was not "none" once).
static TALK_SEEN: AtomicBool = AtomicBool::new(false);
/// The frame the Luma's talk was started.
static TALK_STARTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The talk of an actor starts (`TalkMessageCtrl::startTalk`, from `MR::tryTalkNearPlayer`): the shop's Luma does not talk, it opens the
/// shop's board. The other Lumas talk as ever.
#[unsafe(no_mangle)]
pub fn hle_ap_start_talk(c: &mut Cpu) {
    let ctrl = c.r[3];
    if shop_on() && Mem::is_ram(ctrl, 0x24) {
        let host = c.mem.r32(ctrl + 0x14);
        if Mem::is_ram(host, 0x20) {
            let at = [c.mem.rf32(host + 0x14), c.mem.rf32(host + 0x18), c.mem.rf32(host + 0x1c)];
            if (at[0] - SHOP_POS[0]).abs() < 20.0 && (at[2] - SHOP_POS[2]).abs() < 20.0 {
                NEAR.store(FRAME.load(Ordering::Relaxed), Ordering::Relaxed);
                // The board is open: no talking over it.
                if sb4_look::shop::is_open() {
                    c.r[3] = ctrl;
                    fn_8037b7a0(c);
                    c.r[3] = 0;
                    return;
                }
                // The game decided this Luma talks (Mario pressed A by it): the talk goes on as the game's own, with the shop's words.
                if TALK_CTRL.load(Ordering::Relaxed) != ctrl {
                    TALK_CTRL.store(ctrl, Ordering::Relaxed);
                    TALK_SEEN.store(false, Ordering::Relaxed);
                    TALK_STARTED.store(FRAME.load(Ordering::Relaxed), Ordering::Relaxed);
                }
                put_words(c, ctrl);
                c.r[3] = ctrl;
                orig_fn_8037a970(c);
                let started = c.r[3] & 0xff != 0;
                put_words(c, ctrl);
                // The game asks every frame Mario is near: no talk began, nothing is waited for.
                if !started && !TALK_SEEN.load(Ordering::Relaxed) {
                    TALK_CTRL.store(0, Ordering::Relaxed);
                }
                c.r[3] = 0;
                return;
            }
        }
    }
    c.r[3] = ctrl;
    orig_fn_8037a970(c);
}
