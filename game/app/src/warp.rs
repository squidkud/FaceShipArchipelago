//! Development aids for reaching places in the game: `--stage <name>[:<scenario>]` takes the game straight into a galaxy,
//! the way its world map does; `--place` puts Mario somewhere in the level and `--trace-mario` prints where he is.
//!
//! Once the Starship's scene is running (and some frames after it, so Mario stands at the front), the main loop's
//! frame hook asks for the galaxy as the world map's choice does (`GameSequenceFunction::requestChangeScenarioSelect`:
//! the game scene of that stage loads with the scenario select open) and then answers the select as a click on the
//! scenario's star does, so the level starts with its intro camera as if the player had picked it. Without these
//! options nothing here does anything.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use sb4_runtime::Cpu;

unsafe extern "Rust" {
    /// `GameSystem::frameLoop(this)`: one frame of the main loop (input, update, draw).
    safe fn orig_fn_804b6a70(c: &mut Cpu);
    /// `MR::isStageMarioFaceShip()`: the current stage is the Starship.
    safe fn fn_80056a20(c: &mut Cpu);
    /// `MR::getSceneController()`.
    safe fn fn_80056540(c: &mut Cpu);
    /// `GameSystemSceneController::isExistRequest(this)`: a scene change is asked for and not done yet.
    safe fn fn_804baf60(c: &mut Cpu);
    /// `LayoutActor::isNerve(this, nerve)`.
    safe fn fn_8047a430(c: &mut Cpu);
    /// `LayoutActor::setNerve(this, nerve)`.
    safe fn fn_8047a420(c: &mut Cpu);
    /// The scene's holder of Mario's actor.
    safe fn fn_803edfe0(c: &mut Cpu);
    /// `MR::getPlayerPos()`: where Mario is (a pointer to three floats).
    safe fn fn_8004f0f0(c: &mut Cpu);
    /// `MR::setPlayerPos(pos)`: puts Mario there (the game's own, used by its scripted warps).
    safe fn fn_8004f180(c: &mut Cpu);
    /// `GameSequenceFunction::requestChangeScenarioSelect(stageName)`: what the world map does when a galaxy is chosen.
    safe fn fn_804d68d0(c: &mut Cpu);
    /// Which world the Starship is in, `(world)`, from 1; and the request for that world's map.
    safe fn fn_804d3f10(c: &mut Cpu);
    safe fn fn_804d6460(c: &mut Cpu);
}

/// What `--stage` asked for.
struct Request {
    stage: String,
    scenario: u32,
    /// Not before this many main loop frames.
    not_before: u64,
    /// From wherever Mario is (the warp board), not only from the Starship once it has settled.
    anywhere: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Waiting for Mario to be on the Starship.
    WaitForShip,
    /// The galaxy is asked for; waiting for its scenario select.
    WaitForSelect,
    Done,
}

struct State {
    request: Option<Request>,
    /// `--place`: where Mario goes, and when the frame shown reaches the number (each once).
    places: Vec<(u64, [f32; 3])>,
    /// `--trace-mario`: the shown frames in which Mario's position is printed.
    trace: Option<std::ops::RangeInclusive<u64>>,
    /// The number of the last frame shown, as the frame sink counts it.
    shown: Option<Arc<AtomicU64>>,
    step: Step,
    /// Main loop frames so far.
    frames: u64,
    /// Frames the Starship's scene has been running.
    on_ship: u64,
    /// Frames since the galaxy was asked for.
    since_request: u64,
}

/// Set once any option asks for something, so that without them the hook only runs the game's own frame.
static ACTIVE: AtomicBool = AtomicBool::new(false);

static STATE: Mutex<State> = Mutex::new(State { request: None, places: Vec::new(), trace: None, shown: None, step: Step::WaitForShip, frames: 0, on_ship: 0, since_request: 0 });

/// Where Mario's holder keeps his actor, and the actor the part that moves him.
const HOLDER_MARIO: u32 = 0x14;
const MARIO_MOVER: u32 = 0x584;

/// Where the scene controller keeps its scenario select scene.
const SELECT_SCENE: u32 = 0x138;

/// The select scene's layout (`ScenarioSelectLayout`), and in it the chosen scenario and the flag that a star was chosen.
const SELECT_LAYOUT: u32 = 0x18;
const LAYOUT_CHOSEN_SCENARIO: u32 = 0x2c;
const LAYOUT_CHOSEN: u32 = 0x34;

/// The layout's states `WaitScenarioSelect` (waiting for a click on a star) and `Decide` (a star was clicked), as offsets
/// from `r13` of the nerve objects.
const NERVE_WAIT_SELECT: u32 = (-7020i32) as u32;
const NERVE_DECIDE: u32 = (-7012i32) as u32;

/// Frames on the Starship before the galaxy is asked for (Mario has stood up from the ship's fly-by by then).
const SHIP_SETTLE_FRAMES: u64 = 240;

/// `--stage`: the galaxy's name (a folder of the game's `StageData`) and scenario, from the main loop frame `not_before` on.
pub fn request(stage: &str, scenario: u32, not_before: u64) {
    ACTIVE.store(true, Ordering::Relaxed);
    STATE.lock().unwrap().request = Some(Request { stage: stage.to_string(), scenario, not_before, anywhere: false });
}

/// The warp board's choice: the galaxy and scenario are asked for at once, from wherever Mario is.
pub static RAW: AtomicBool = AtomicBool::new(false);

pub fn go(stage: &str, scenario: u32) {
    RAW.store(true, Ordering::Relaxed);
    ACTIVE.store(true, Ordering::Relaxed);
    let mut state = STATE.lock().unwrap();
    state.request = Some(Request { stage: stage.to_string(), scenario, not_before: 0, anywhere: true });
    state.step = Step::WaitForShip;
    state.on_ship = 0;
    state.since_request = 0;
}

/// Whether the galaxy exists on the disc and has that scenario: its `StageData` folder holds a scenario archive (Yaz0
/// compressed RARC) whose `ScenarioData.bcsv` has one row for each scenario. Asking the game for anything else crashes it.
pub fn check_stage(disc: &std::path::Path, stage: &str, scenario: u32) -> Result<(), String> {
    let path = disc.join("files").join("StageData").join(stage).join(format!("{stage}Scenario.arc"));
    let bytes = std::fs::read(&path).map_err(|_| format!("--stage: {stage} is not a galaxy of this game ({} not found)", path.display()))?;
    let count = scenario_count(bytes).ok_or_else(|| format!("--stage: cannot read the scenarios of {stage} from {}", path.display()))?;
    if scenario > count {
        return Err(format!("--stage: {stage} has {count} scenarios, not {scenario}"));
    }
    Ok(())
}

/// The number of scenarios in a scenario archive: the row count its `ScenarioData.bcsv` starts with.
fn scenario_count(archive: Vec<u8>) -> Option<u32> {
    let archive = sb4_formats::archive::Archive::open(archive)?;
    let file = archive.find_suffix("ScenarioData.bcsv")?;
    Some(u32::from_be_bytes(archive.bytes(file).get(..4)?.try_into().ok()?))
}

/// `--place`: Mario is put at `at` (the level's own coordinates, as `--trace-mario` prints them) when `frame` is shown.
pub fn place(frame: u64, at: [f32; 3]) {
    ACTIVE.store(true, Ordering::Relaxed);
    STATE.lock().unwrap().places.push((frame, at));
}

/// `--trace-mario`: print where Mario is in these shown frames.
pub fn trace_mario(frames: std::ops::RangeInclusive<u64>) {
    ACTIVE.store(true, Ordering::Relaxed);
    STATE.lock().unwrap().trace = Some(frames);
}

/// The counter of shown frames that `--place` and `--trace-mario` follow.
pub fn follow(shown: Arc<AtomicU64>) {
    STATE.lock().unwrap().shown = Some(shown);
}

/// Calls a game function with its arguments in r3 and r4, and returns its r3.
fn call(c: &mut Cpu, f: fn(&mut Cpu), r3: u32, r4: u32) -> u32 {
    c.r[3] = r3;
    c.r[4] = r4;
    f(c);
    c.r[3]
}

/// The main loop's frame: the game's own, then what the options ask for when due.
#[unsafe(no_mangle)]
pub fn hle_frame_loop(c: &mut Cpu) {
    let this = c.r[3];
    orig_fn_804b6a70(c);
    crate::archipelago::on_frame(c);
    crate::archipelago::fast_demo(c, this);
    if !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    let mut state = STATE.lock().unwrap();
    let state = &mut *state;
    state.frames += 1;
    let saved = (c.r[1], c.r[3], c.r[4]);
    // Calls below put their arguments on the stack under the caller's frame.
    c.r[1] -= 128;
    request_step(c, state);
    let shown = state.shown.as_ref().map_or(0, |shown| shown.load(Ordering::Relaxed));
    if state.step == Step::Done || state.request.is_none() {
        place_and_trace(c, state, shown);
    }
    (c.r[1], c.r[3], c.r[4]) = saved;
}

/// Whether the scene has a Mario that can be moved. While one scene makes way for the next (a life lost, a galaxy left) the
/// holder still names the last scene's, whose memory is gone or used for something else: his class's function table and the
/// part that moves him say whether he is whole.
pub(crate) fn mario_is_there(c: &mut Cpu) -> bool {
    let controller = call(c, fn_80056540, 0, 0);
    if call(c, fn_804baf60, controller, 0) != 0 {
        return false;
    }
    let holder = call(c, fn_803edfe0, 0, 0);
    let ram = |p: u32| p >= 0x8000_0000 && sb4_runtime::Mem::is_ram(p, 4);
    if !ram(holder) {
        return false;
    }
    let mario = c.mem.r32(holder + HOLDER_MARIO);
    ram(mario) && (0x8064_0000..0x8080_0000).contains(&c.mem.r32(mario)) && ram(c.mem.r32(mario + MARIO_MOVER))
}

/// `--place` and `--trace-mario`, once Mario exists.
fn place_and_trace(c: &mut Cpu, state: &mut State, shown: u64) {
    if !mario_is_there(c) {
        return;
    }
    let slot = c.r[1] + 16;
    // Of the places that came due meanwhile, the last one asked for.
    if let Some((frame, at)) = state.places.iter().filter(|&&(frame, _)| shown >= frame).max_by_key(|&&(frame, _)| frame).copied() {
        state.places.retain(|&(f, _)| f > frame);
        for (k, v) in at.iter().enumerate() {
            c.mem.wf32(slot + 4 * k as u32, *v);
        }
        call(c, fn_8004f180, slot, 0);
        eprintln!("[warp] Mario put at {},{},{} (asked for frame {frame}, shown {shown})", at[0], at[1], at[2]);
    }
    if state.trace.as_ref().is_some_and(|frames| frames.contains(&shown)) {
        let pos = call(c, fn_8004f0f0, 0, 0);
        eprintln!("[warp] frame {shown}: Mario at {:.1},{:.1},{:.1}", c.mem.rf32(pos), c.mem.rf32(pos + 4), c.mem.rf32(pos + 8));
    }
}

/// The walk to the galaxy: wait for the Starship, ask for the galaxy, then answer its scenario select.
fn request_step(c: &mut Cpu, state: &mut State) {
    let Some(request) = state.request.as_ref() else { return };
    let (stage, scenario, not_before, anywhere) = (request.stage.clone(), request.scenario, request.not_before, request.anywhere);
    let controller = call(c, fn_80056540, 0, 0);
    match state.step {
        Step::WaitForShip => {
            let on_ship = call(c, fn_80056a20, 0, 0) != 0 && call(c, fn_804baf60, controller, 0) == 0;
            state.on_ship = if on_ship { state.on_ship + 1 } else { 0 };
            let free = anywhere && call(c, fn_804baf60, controller, 0) == 0;
            if (free || state.on_ship >= SHIP_SETTLE_FRAMES) && state.frames >= not_before {
                // The name goes onto the stack under the frame; the game copies it.
                let name = c.r[1] + 64;
                c.mem.write_bytes(name, stage.as_bytes());
                c.mem.w8(name + stage.len() as u32, 0);
                // (The world maps have no scenario select.)
                let world = stage.strip_prefix("WorldMap").and_then(|rest| rest.get(..2)).and_then(|n| n.parse().ok());
                state.step = match world {
                    Some(world) => {
                        call(c, fn_804d3f10, world, 0);
                        call(c, fn_804d6460, 0, 0);
                        Step::Done
                    }
                    None => {
                        call(c, fn_804d68d0, name, 0);
                        Step::WaitForSelect
                    }
                };
                eprintln!("[warp] asked for {stage} at frame {}", state.frames);
            }
        }
        Step::WaitForSelect => {
            state.since_request += 1;
            let scene = c.mem.r32(controller + SELECT_SCENE);
            let layout = if scene != 0 { c.mem.r32(scene + SELECT_LAYOUT) } else { 0 };
            let wait = c.r[13].wrapping_add(NERVE_WAIT_SELECT);
            if layout != 0 && call(c, fn_8047a430, layout, wait) != 0 {
                // What the click's handler (`ScenarioSelectLayout::trySelect` and its caller) does.
                c.mem.w32(layout + LAYOUT_CHOSEN_SCENARIO, scenario);
                c.mem.w8(layout + LAYOUT_CHOSEN, 1);
                let decide = c.r[13].wrapping_add(NERVE_DECIDE);
                call(c, fn_8047a420, layout, decide);
                eprintln!("[warp] scenario {scenario} chosen {} frames after", state.since_request);
                state.step = Step::Done;
            }
        }
        Step::Done => {}
    }
}
