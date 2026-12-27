//! FaceShip Archipelago: the game's side of an Archipelago multiworld.
//!
//! With an `archipelago.toml` beside the settings file (see `sb4_archipelago::config`), the game connects to the room in it and
//! takes part in the multiworld:
//!
//! - **Every Power Star is a location.** The game records a star it is given with `GameDataFunction::setPowerStar(stage,
//!   scenario)`; that routine is hooked, and each star collected is sent to the server as the location of its galaxy and scenario
//!   (`sb4_archipelago::data`). The game's own save is still written as usual, so the star select shows the stars taken.
//! - **The star counter counts items, not stars taken.** The two counts the game keeps (all stars, and the normal ones) are read
//!   from `GameDataAllGalaxyStorage`; both are hooked to give the number of Power Stars and Green Stars the multiworld has sent
//!   to this slot. Every galaxy and world that asks for a number of stars reads one of these.
//! - **Stars taken by others (a release, a collect) are put into the save** once Mario is in a scene, so that the star select
//!   shows them as taken.
//! - **1-Ups and Star Bits** received are given once each (how many were is kept in `archipelago-state.json`).
//! - **The goal**, the star of the last boss, is sent as soon as it is taken.
//!
//! The network is on a thread of its own (`sb4_archipelago::Client`); this module only talks to it from the game's frame
//! (`on_frame`, called from the main loop's hook) and from the hooks. Everything that happens is written to `archipelago.log`
//! beside the settings file, and to the game's own log.
//!
//! The game's functions are the ones at the addresses of `game/sb4.cfg`; their names are those of the decompilation (Garigari,
//! `config/SB4E01/symbols.txt`).

use sb4_archipelago::config;
use sb4_archipelago::data::shared;
use sb4_archipelago::state::{self, Slot, State as Saved};
use sb4_archipelago::{Client, Event, NetItem};
use sb4_runtime::{Cpu, Mem, Ps};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;
use std::sync::{Mutex, MutexGuard};

unsafe extern "Rust" {
    /// `GameDataFunction::setPowerStar(stage name, scenario)`: the star of this scenario is taken.
    safe fn orig_fn_804d2520(c: &mut Cpu);
    /// `GameDataFunction::setBronzeStar(stage name, scenario)`: only logged, to learn when the game does it.
    safe fn orig_fn_804d2630(c: &mut Cpu);
    /// `GameDataAllGalaxyStorage::calcCurrentPowerStarNum(this)`: the number of stars of every kind.
    safe fn orig_fn_804dd550(c: &mut Cpu);
    /// `GameDataAllGalaxyStorage::calcNormalPowerStarNum(this)`: the number of normal stars.
    safe fn orig_fn_804dd5c0(c: &mut Cpu);
    /// `StarCounter::appear(this)`.
    safe fn orig_fn_804970b0(c: &mut Cpu);
    /// `StarCounter::disappear(this)`.
    safe fn orig_fn_804971a0(c: &mut Cpu);
    /// `StarCounter::control(this)`.
    safe fn orig_fn_804971f0(c: &mut Cpu);
    /// `GameDataFunction::calcCurrentPowerStarNum()`: the number of stars of every kind, as the menus and the HUD ask for it.
    safe fn orig_fn_804d26e0(c: &mut Cpu);
    /// `UserFile::getPowerStarNum(this)`: the number of stars of the file.
    safe fn orig_fn_804df080(c: &mut Cpu);
    /// `UserFile::calcNormalPowerStarNum(this)`: the number of normal stars of the file.
    safe fn orig_fn_804df090(c: &mut Cpu);
    /// `GameDataFunction::getPowerStarNumOwned(stage name)`: how many stars of the galaxy the save has.
    safe fn orig_fn_804d27b0(c: &mut Cpu);
    /// The world map's question for a point that asks a star of a galaxy to be there: is it still shut (1) or not (0).
    safe fn orig_fn_804eb970(c: &mut Cpu);
    /// `GameDataFunction::hasPowerStar(stage name, scenario)`: the star of this scenario is in the save.
    safe fn fn_804d2590(c: &mut Cpu);
    /// `GameSystem::update(this)`: the game's logic for one frame, without drawing it.
    safe fn fn_804b6ba0(c: &mut Cpu);
    /// `MR::isDemoActive()`: a cutscene is running.
    safe fn fn_80020b80(c: &mut Cpu);
    /// `MR::testCorePadButtonPlus(channel)`: the + button is held.
    safe fn fn_8002a080(c: &mut Cpu);
    /// `GameSequenceFunction::requestChangeStageAfterFileSelect()`: where to go once a save is chosen.
    safe fn orig_fn_804d62c0(c: &mut Cpu);
    /// `GameDataFunction::addPlayerLeft(count)`: lives.
    safe fn fn_804d3ae0(c: &mut Cpu);
    safe fn fn_800502e0(c: &mut Cpu); // MR::changePlayerItemLifeUp: the Life Mushroom's effect
    safe fn fn_8004fe60(c: &mut Cpu); // MR::incPlayerLife(amount)
    /// `MR::addStarPiece(count)`: Star Bits.
    safe fn fn_800239c0(c: &mut Cpu);
    /// `MarioAccess::getPlayerActor()`: Mario's actor.
    safe fn fn_803b7310(c: &mut Cpu);
    /// `MR::isPlayerDead()`.
    safe fn fn_8004f040(c: &mut Cpu);
    /// `MR::getStarPieceNum()`: the Star Bits held.
    safe fn fn_80023960(c: &mut Cpu);
    /// `Mario::doFireDanceWithInitialDamage(this, amount)`: Mario burns (and loses `amount` health points).
    safe fn fn_80394940(c: &mut Cpu);
    /// `Mario::doParalyze(this)`: an electric shock.
    safe fn fn_80395210(c: &mut Cpu);
    /// `Mario::doFreeze(this)`: Mario is frozen.
    safe fn fn_80395140(c: &mut Cpu);
    /// `Mario::doNeedleWithInitialDamage(this, triangle)`: a hit from spikes.
    safe fn fn_80394b40(c: &mut Cpu);
    /// `MR::shakeCameraInfinity(actor, f1, f2)`: the camera shakes until it is stopped.
    safe fn fn_8004e440(c: &mut Cpu);
    /// `MR::stopShakingCamera(actor)`.
    safe fn fn_8004e4b0(c: &mut Cpu);
    /// `MarioActor::getStickValue(this, &x, &y)`: the control stick as Mario reads it.
    safe fn orig_fn_803bdc00(c: &mut Cpu);
    safe fn orig_fn_803ee4c0(c: &mut Cpu);
    // Only written down (see `journal`):
    /// `WorldMapPointPartsHolder::isLockedWorld(this, point)`: the point is the one of a world that is not open (its number above the
    /// worlds the Grand Stars have opened).
    safe fn orig_fn_804ed7e0(c: &mut Cpu);
    /// `WorldMapPointPartsHolder::getWorldWarp(this, point, out)`: the world and the galaxy a point leads to (1 if it leads somewhere).
    safe fn orig_fn_804ed1c0(c: &mut Cpu);
    /// `WorldMapPointPartsHolder::findPointPart(this, point)`: the part (name, kind, ..) of a point of the map.
    safe fn fn_804edc30(c: &mut Cpu);
    /// `isWorldWarpPoint(name)`: the part is a portal to the world before or after.
    safe fn fn_804eccd0(c: &mut Cpu);
    /// `WorldMapPointPartsHolder::getWorldNoOfPoint(this, point)`: the number of the world a portal or a world's point leads to (-1: none).
    safe fn orig_fn_804ed240(c: &mut Cpu);
    /// `MiniWorldWarpPoint::makeActorAppeared(this)`: the portal to the world before or after is shown.
    safe fn orig_fn_804e75a0(c: &mut Cpu);
    /// `WorldMapObjHolder::isMovablePoint(this, point)`: the ship can go to this point.
    safe fn orig_fn_804f2680(c: &mut Cpu);
    /// `MiniStarWorldPoint::initStateLayout(this)`: the icon of a world of the zoomed-out map (the crown of a finished world).
    safe fn orig_fn_804e6820(c: &mut Cpu);
    /// `MiniStarCheckPoint::MiniStarCheckPoint(this, holder, stars, ..)`: a star barrier of a world map, with the Power Stars it asks.
    safe fn orig_fn_804e5a20(c: &mut Cpu);
    /// `MiniTicoMaster::MiniTicoMaster(this, holder, parts index, params, point, ..)`: a Hungry Luma of a world map; `params` is the part's
    /// `Param00` (the Star Bits it asks), `Param01`, ..
    safe fn orig_fn_804e6ad0(c: &mut Cpu);
    /// `GameSequenceFunction::startGameDataSaveSequence(bool, bool with the confirm window, bool quiet)`.
    safe fn orig_fn_804d5da0(c: &mut Cpu);
    /// `GameSequenceFunction::isActiveSaveDataHandleSequence()`.
    safe fn fn_804d6070(c: &mut Cpu);
    /// `MR::showPaneRecursive(layout, pane name)`.
    safe fn fn_8002ed90(c: &mut Cpu);
    /// `MR::startSystemSE(name, long, long)`: a sound of the menus.
    safe fn fn_8005ae40(c: &mut Cpu);
    /// `GameDataFunction::tryOnDimensionBigCastleGalaxyComet` (the original, when the multiworld is off).
    safe fn orig_fn_804d2c30(c: &mut Cpu);
    /// `GameDataFunction::isOnGameEventFlagFinalGalaxyAppearance`.
    safe fn fn_804d2dd0(c: &mut Cpu);
    /// `MR::makeGalaxyStatusAccessor(stage name)`.
    safe fn fn_804d2280(c: &mut Cpu);
    /// `GalaxyStatusAccessor::hasPowerStar(scenario)`.
    safe fn fn_804d1d70(c: &mut Cpu);
    /// `GalaxyStatusAccessor::getCometScenarioId()`.
    safe fn fn_804d1b70(c: &mut Cpu);
    /// `MR::isStageMarioFaceShip()`.
    safe fn fn_80056a20(c: &mut Cpu);
    safe fn fn_80056550(c: &mut Cpu);
    /// `MR::getCurrentOrSelectedScenarioNo()`.
    safe fn fn_800564d0(c: &mut Cpu);
    /// `MR::isPowerStarGreen(stage, number)`.
    safe fn fn_80024c80(c: &mut Cpu);
    safe fn fn_800564c0(c: &mut Cpu);
    safe fn orig_fn_80452b40(c: &mut Cpu);
    safe fn orig_fn_80452b70(c: &mut Cpu);
    safe fn orig_fn_804d8150(c: &mut Cpu);
    safe fn fn_804d22c0(c: &mut Cpu);
    safe fn fn_804d19a0(c: &mut Cpu);
    safe fn fn_80057bf0(c: &mut Cpu);
    safe fn fn_80024a60(c: &mut Cpu);
    safe fn fn_804d1cf0(c: &mut Cpu);
    safe fn fn_804d2010(c: &mut Cpu);
    /// The original `GalaxyStatusAccessor::isOpenScenario(scenario)`.
    safe fn orig_fn_804d2010(c: &mut Cpu);
    /// `GalaxyStatusAccessor::getName()`.
    safe fn fn_804d1910(c: &mut Cpu);
    /// The original `GameDataFunction::isOnGalaxyFlagTicoCoin(galaxy)`.
    safe fn orig_fn_804d2b20(c: &mut Cpu);
    safe fn fn_804d1be0(c: &mut Cpu);
    safe fn fn_804d2d90(c: &mut Cpu);
    safe fn fn_804d1de0(c: &mut Cpu);
    safe fn fn_804d1e70(c: &mut Cpu);
    safe fn fn_8048e960(c: &mut Cpu);
    safe fn fn_8002efd0(c: &mut Cpu);
    safe fn fn_80024d60(c: &mut Cpu);
    safe fn fn_80057cd0(c: &mut Cpu);
    safe fn orig_fn_8048e5a0(c: &mut Cpu);
    safe fn orig_fn_8048e6a0(c: &mut Cpu);
    safe fn orig_fn_804d2bf0(c: &mut Cpu);
    safe fn orig_fn_804d2dd0(c: &mut Cpu);
    safe fn orig_fn_8034f300(c: &mut Cpu);
    safe fn orig_fn_804e32a0(c: &mut Cpu);
    safe fn orig_fn_8048f540(c: &mut Cpu);
    safe fn orig_fn_804e3230(c: &mut Cpu);
    safe fn orig_fn_802df5c0(c: &mut Cpu);
    safe fn orig_fn_80472aa0(c: &mut Cpu);
    safe fn orig_fn_80041d60(c: &mut Cpu);
    safe fn fn_80237570(c: &mut Cpu); // LiveActor::makeActorDead
    safe fn orig_fn_804d8180(c: &mut Cpu);
    safe fn orig_fn_804d81b0(c: &mut Cpu);
    safe fn orig_fn_80068fb0(c: &mut Cpu);
    /// `MR::isSystemTalking()`.
    safe fn fn_80021190(c: &mut Cpu);
    /// `GameSequenceFunction::isPadMode2()`.
    safe fn fn_804d7e30(c: &mut Cpu);
    /// `DemoDirector::getCurrentDemoName()`.
    safe fn fn_80136230(c: &mut Cpu);
    safe fn fn_80021020(c: &mut Cpu);
    safe fn fn_80020f90(c: &mut Cpu);
    /// `DemoFunction::getDemoDirector()`.
    safe fn fn_80138110(c: &mut Cpu);
    /// `MR::tryFrameToBlankCinemaFrame()`.
    /// The game's test of whether the cutscene being played is skipped now (A pressed, and the cutscene seen before).
    safe fn orig_fn_80020690(c: &mut Cpu);
    safe fn orig_fn_8013a960(c: &mut Cpu);
    safe fn orig_fn_80379110(c: &mut Cpu);
    safe fn fn_8037a900(c: &mut Cpu);
    safe fn orig_fn_80057cd0(c: &mut Cpu);
    safe fn orig_fn_804d2d90(c: &mut Cpu);
    safe fn orig_fn_80024cc0(c: &mut Cpu);
    safe fn orig_fn_80145750(c: &mut Cpu);
    safe fn orig_fn_80020e90(c: &mut Cpu);
    safe fn orig_fn_804d2300(c: &mut Cpu);
    safe fn orig_fn_804d1d70(c: &mut Cpu);
    safe fn orig_fn_80024f60(c: &mut Cpu);
    /// `MR::getJMapInfoDemoSkip(iter)`: whether a cutscene can be skipped.
    safe fn orig_fn_8002d090(c: &mut Cpu);
    /// What the game does to open a scenario of a galaxy (here: the comet of the Grandmaster Galaxy).
    safe fn fn_804d88f0(c: &mut Cpu);
    /// `GameDataFunction::isOnGameEventFlag`.
    safe fn orig_fn_804d2d50(c: &mut Cpu);
    /// `GameDataFunction::setGalaxyStateOpened`.
    safe fn fn_804d2ac0(c: &mut Cpu);
    /// `GameDataFunction::onGameEventFlag`.
    safe fn fn_804d2cd0(c: &mut Cpu);
    /// `GameSequenceFunction::requestChangeScenarioSelect`: what the world map does when a galaxy is chosen.
    safe fn orig_fn_804d68d0(c: &mut Cpu);
    /// `PauseMenu`'s `isInvalidBackMarioFaceShipOrWorldMap`: the pause menu has no button to go back to the ship.
    safe fn orig_fn_80486bd0(c: &mut Cpu);
    /// `MR::isStageMarioFaceShipOrWorldMap()`.
    safe fn fn_80056af0(c: &mut Cpu);
    /// The constructor of a dome of the world map: `(this, "", galaxy, model of the dome, kind, other)`.
    safe fn orig_fn_804e90a0(c: &mut Cpu);
    /// `GrandGalaxyMapIcon::GrandGalaxyMapIcon(this, galaxy, model)`: an icon of the zoomed-out map.
    safe fn orig_fn_804dfeb0(c: &mut Cpu);
    /// `MR::initActor(actor, model, bool)`.
    safe fn orig_fn_8000c200(c: &mut Cpu);
    /// `GameDataFunction::setCurrentWorldId(world)`.
    safe fn fn_804d3f10(c: &mut Cpu);
    safe fn orig_fn_80041480(c: &mut Cpu);
    safe fn orig_fn_804a9550(c: &mut Cpu);
    safe fn orig_fn_800414c0(c: &mut Cpu);
    /// `MR::makeObjectArchiveFileName(buffer, size, name)`, `MR::mountAsyncArchive(path, heap)`, `MR::receiveArchive(path)` and
    /// `MR::createAndAddResourceHolder("Name.arc")`: what loads the archive of a model that the map did not load.
    /// `MR::isFileExist(path, bool)`: the check the game's loader panics on.
    safe fn fn_80025520(c: &mut Cpu);
    safe fn fn_80025af0(c: &mut Cpu);
    safe fn fn_80025b90(c: &mut Cpu);
    safe fn fn_8004be40(c: &mut Cpu);
    /// `AudBgmMgr::start(this, kind, id, bool, long)`, `AudBgmMgr::setNextBGM(this, kind, id)`, `MR::isPlayingStageBgmID(id)`: where the game
    /// starts, queues and asks for a piece of music.
    safe fn orig_fn_80082e00(c: &mut Cpu);
    safe fn orig_fn_80082f50(c: &mut Cpu);
    safe fn orig_fn_8001b0e0(c: &mut Cpu);
    /// `Sky::getModelName(this, &name, iter)` and `WorldMapSky::getModelName(this, &name, iter)`: the model of a sky.
    safe fn orig_fn_80268ee0(c: &mut Cpu);
    safe fn orig_fn_80269370(c: &mut Cpu);
    /// `MR::getObjectName(&name, iter)`: the name of the object a placed actor stands for.
    safe fn orig_fn_8002bda0(c: &mut Cpu);
    /// `ResourceHolderManager::find(this, "Name.arc")`: the holder of an archive that is loaded, or 0.
    safe fn fn_804caf50(c: &mut Cpu);
}

/// A config file is there and enabled: the hooks do their work.
pub(crate) static ENABLED: AtomicBool = AtomicBool::new(false);
/// The star counters give the multiworld's counts (from the first connection on, or from the last one's state).
static COUNTING: AtomicBool = AtomicBool::new(false);
/// `count_stars` and `apply_stars` of `archipelago.toml`: parts that can be switched off to find the cause of a problem.
static COUNT_STARS: AtomicBool = AtomicBool::new(true);
static APPLY_STARS: AtomicBool = AtomicBool::new(true);
/// `fast_demos` of `archipelago.toml`: holding + during a cutscene runs it faster.
static FAST_DEMOS: AtomicBool = AtomicBool::new(false);
/// `skip_intro` of `archipelago.toml`: a new save goes straight to the ship.
static SKIP_INTRO: AtomicBool = AtomicBool::new(true);
/// `open_luigi_door` of `archipelago.toml`: the door marked L of the ship is open without the game being finished.
static LUIGI_DOOR: AtomicBool = AtomicBool::new(true);
/// "The Grand Galaxy Map was played for the first time": the world map hides its Zoom Out button until this flag is on (the question
/// `fn_804E8E00` asks, at 0x804e8e18, when the world map starts).
const ZOOM_OUT_FLAG: &[u8] = &[0x83, 0x4f, 0x83, 0x89, 0x83, 0x93, 0x83, 0x68, 0x83, 0x4d, 0x83, 0x83, 0x83, 0x89, 0x83, 0x4e, 0x83, 0x56, 0x81, 0x5b, 0x83, 0x7d, 0x83, 0x62, 0x83, 0x76, 0x8f, 0x89, 0x83, 0x76, 0x83, 0x8c, 0x83, 0x43];
/// "World N first played" (`ワールドN初プレイ`, N = 1..7): the world map plays Lubba's presentation of the world until it is on.
const WORLD_FIRST_FLAGS: [&[u8]; 7] = [
    &[0x83, 0x8f, 0x81, 0x5b, 0x83, 0x8b, 0x83, 0x68, 0x31, 0x8f, 0x89, 0x83, 0x76, 0x83, 0x8c, 0x83, 0x43],
    &[0x83, 0x8f, 0x81, 0x5b, 0x83, 0x8b, 0x83, 0x68, 0x32, 0x8f, 0x89, 0x83, 0x76, 0x83, 0x8c, 0x83, 0x43],
    &[0x83, 0x8f, 0x81, 0x5b, 0x83, 0x8b, 0x83, 0x68, 0x33, 0x8f, 0x89, 0x83, 0x76, 0x83, 0x8c, 0x83, 0x43],
    &[0x83, 0x8f, 0x81, 0x5b, 0x83, 0x8b, 0x83, 0x68, 0x34, 0x8f, 0x89, 0x83, 0x76, 0x83, 0x8c, 0x83, 0x43],
    &[0x83, 0x8f, 0x81, 0x5b, 0x83, 0x8b, 0x83, 0x68, 0x35, 0x8f, 0x89, 0x83, 0x76, 0x83, 0x8c, 0x83, 0x43],
    &[0x83, 0x8f, 0x81, 0x5b, 0x83, 0x8b, 0x83, 0x68, 0x36, 0x8f, 0x89, 0x83, 0x76, 0x83, 0x8c, 0x83, 0x43],
    &[0x83, 0x8f, 0x81, 0x5b, 0x83, 0x8b, 0x83, 0x68, 0x37, 0x8f, 0x89, 0x83, 0x76, 0x83, 0x8c, 0x83, 0x43],
];
const ZOOM_OUT_CALLER: u32 = 0x804e8e18;
/// `zoom_out` of `archipelago.toml` (on by default): the Zoom Out button is there from the first world.
static EARLY_ZOOM_OUT: AtomicBool = AtomicBool::new(true);

/// The flag the game sets when the story is finished (`ノーマルエンディング実行`): the door marked L (`ChangeRoom`) asks it twice when the ship loads.
const NORMAL_ENDING_FLAG: &[u8] = &[0x83, 0x6d, 0x81, 0x5b, 0x83, 0x7d, 0x83, 0x8b, 0x83, 0x47, 0x83, 0x93, 0x83, 0x66, 0x83, 0x42, 0x83, 0x93, 0x83, 0x4f, 0x8e, 0xc0, 0x8d, 0x73];
/// The addresses that follow the questions about the end of the story that are not about the door: `ChangeRoom::init` (the two questions of the
/// door), and the places where the game turns the player into Mario if the story is not finished (`forceMarioPlayer`: going to the world map,
/// the end of a scene, the choice of a file), which would turn Luigi back into Mario.
// (0x804b4ec0 and 0x804b55a0: the star taken, the return to the ship, which also turn Luigi into Mario if the story is not finished)
// (the last four: the ends of a stage, which send the player back to Mario when the story is not finished: with the door open Luigi stays)
const LUIGI_DOOR_CALLERS: [u32; 11] = [0x802813b8, 0x80281420, 0x804d6278, 0x804d648c, 0x804d62f0, 0x804d5e00, 0x804d66b0, 0x804d6700, 0x804d6734, 0x804b4ec0, 0x804b55a0];
/// The game event flag the opening sets when it starts and that the choice of the first scene after the file select asks
/// (`オープニング実行`, in Shift-JIS, as the game's own strings have it).
/// Where `GameSequenceFunction::requestChangeStageAfterFileSelect` asks for the number of stars (the return address).
const AFTER_FILE_SELECT_ASKS_STARS: u32 = 0x804d_6310;
/// The code of the ship that asks the star count (the first at the arrival, the others when coming back from a galaxy): below two
/// stars, the ship plays what a first visit has (Lubba's explanations, the first music). A save that skipped the opening has no
/// real star, so the ship is told it has at least two. The last three are in `MR::startMarioFaceShipBGM` and the functions next to it:
/// the ship's music is chosen by the star count.
const SHIP_ASKS_STARS: [u32; 8] =
    [0x804b_f33c, 0x804b_fd10, 0x804c_0860, 0x804c_1d5c, 0x804d_6dec, 0x8001_bd50, 0x8001_bd80, 0x8001_be0c];
const SHIP_MINIMUM_STARS: u32 = 2;
unsafe extern "Rust" {
    /// `PauseMenu::init(this, iter)`: builds the menu's buttons.
    safe fn orig_fn_80486cd0(c: &mut Cpu);
    /// `PauseMenu::exeDecided(this)`: a button of the menu was pressed.
    safe fn orig_fn_80487920(c: &mut Cpu);
    /// `PauseMenu::forceToWaitAllButton(this)`.
    safe fn fn_804874f0(c: &mut Cpu);
    /// `MR::setTextBoxMessageRecursive(actor, pane name, wide string)`.
    safe fn fn_8002e920(c: &mut Cpu);
}

/// The pause menu's third button is the Star List one: its pane group's name is at 0x806f5e60.
const STAR_LIST_BUTTON: u32 = 0x806f_5e60;

/// The pause menu is built: with an Archipelago game on, its third button (the Star List) says "Tracker".
#[unsafe(no_mangle)]
pub fn hle_ap_pause_init(c: &mut Cpu) {
    let this = c.r[3];
    let lr = c.lr;
    let args = [c.r[3], c.r[4], c.r[5], c.r[6]];
    orig_fn_80486cd0(c);
    let _ = args;
    if let Some(dir) = LOG_DIR.get() {
        log(dir, &format!("pause menu built: enabled {}, star list button {:#x}", ENABLED.load(Ordering::Relaxed), c.mem.r32(this + 0x34)));
    }
    if ENABLED.load(Ordering::Relaxed) && c.mem.r32(this + 0x34) != 0 {
        // "Tracker" in UTF-16 (the game's wide strings are big-endian), in a block of the names' room.
        let at = guest_name(c, "\u{1}tracker-label");
        let wide: Vec<u8> = "Tracker".encode_utf16().flat_map(|u| u.to_be_bytes()).chain([0, 0]).collect();
        c.mem.write_bytes(at, &wide);
        c.r[1] -= 128;
        c.r[3] = this;
        c.r[4] = STAR_LIST_BUTTON;
        c.r[5] = at;
        fn_8002e920(c);
        c.r[1] += 128;
    }
    c.r[3] = this;
    c.lr = lr;
}

/// A pause menu button was pressed: with the Star List's button (now the Tracker's), the tracker opens in place of the list, and the
/// menu goes back to waiting for a button.
#[unsafe(no_mangle)]
pub fn hle_ap_pause_decided(c: &mut Cpu) {
    let this = c.r[3];
    let lr = c.lr;
    if ENABLED.load(Ordering::Relaxed) {
        let third = c.mem.r32(this + 0x34);
        let decided = |c: &Cpu, at: u32| at != 0 && c.mem.r8(at + 0x24) != 0;
        if let Some(dir) = LOG_DIR.get() {
            let (a, b) = (c.mem.r32(this + 0x2c), c.mem.r32(this + 0x30));
            log(dir, &format!("pause menu button pressed: first {} second {} third {}", decided(c, a), decided(c, b), decided(c, third)));
        }
        if third != 0 && c.mem.r8(third + 0x24) != 0 {
            sb4_look::tracker::request_open();
            c.r[1] -= 128;
            c.r[3] = this;
            fn_804874f0(c);
            c.r[3] = this;
            c.r[4] = c.r[13].wrapping_sub(0x1bf8); // the menu's Selecting nerve
            fn_8047a420(c);
            c.r[1] += 128;
            c.r[3] = 0;
            c.lr = lr;
            return;
        }
    }
    c.r[3] = this;
    c.lr = lr;
    orig_fn_80487920(c);
}

/// `PauseMenu::init` asks the star count: with none, the menu is the one of the first galaxy, which has no way back to the ship.
const PAUSE_MENU_ASKS_STARS: u32 = 0x8048_6d68;
/// `ワールド1初プレイ` ("world 1, first play"): the game sets it when the map is opened for the first time.
const WORLD1_FLAG: &[u8] = &[0x83, 0x8f, 0x81, 0x5b, 0x83, 0x8b, 0x83, 0x68, 0x31, 0x8f, 0x89, 0x83, 0x76, 0x83, 0x8c, 0x83, 0x43];
const OPENING_FLAG: &[u8] = &[0x83, 0x49, 0x81, 0x5b, 0x83, 0x76, 0x83, 0x6a, 0x83, 0x93, 0x83, 0x4f, 0x8e, 0xc0, 0x8d, 0x73];
/// More runs of the game's logic in a frame while + is held in a cutscene (the frame itself is the first).
const FAST_DEMO_STEPS: u32 = 7;
/// `world_unlock: keys`: the worlds of the world map are opened by their keys (the Grand Stars open nothing).
/// The world a new save starts in (`starting_world` of the slot data, with the keys), 0 if it is not told.
static START_WORLD: AtomicU32 = AtomicU32::new(0);
static KEYS_MODE: AtomicBool = AtomicBool::new(false);
/// The keys had: a bit per world (bit 1 is world 1, bit 7 the special world).
static WORLD_KEYS: AtomicU32 = AtomicU32::new(0);
/// The transformations (and Yoshi with his fruits) that can be locked, a bit each, in the order of the slot data's names.
pub const FORM_ITEMS: [&str; 12] = ["Bee Mushroom", "Boo Mushroom", "Spring Mushroom", "Fire Flower", "Rock Mushroom", "Cloud Flower", "Rainbow Star", "Yoshi", "Dash Pepper", "Blimp Fruit", "Bulb Berry", "Spin Drill"];
/// The forms that need their item (a bit each, see `FORM_ITEMS`), and the ones whose item was received.
static FORMS_LOCKED: AtomicU32 = AtomicU32::new(0);
static FORMS_HAVE: AtomicU32 = AtomicU32::new(0);
/// A test (`locked_forms` of `archipelago.toml`): the forms are the file's, not the multiworld's.
static FORMS_TEST: AtomicBool = AtomicBool::new(false);

/// The bit of the forms for the names of the YAML option (`all` or the items' names).
fn forms_mask(names: &[String]) -> u32 {
    if names.iter().any(|n| n.eq_ignore_ascii_case("all")) {
        return (1 << FORM_ITEMS.len()) - 1;
    }
    FORM_ITEMS.iter().enumerate().filter(|(_, f)| names.iter().any(|n| n.eq_ignore_ascii_case(f))).fold(0, |m, (i, _)| m | 1 << i)
}

/// This form (a bit of `FORM_ITEMS`) is shut: the multiworld asks its item and it was not received.
pub fn form_locked(bit: u32) -> bool {
    ENABLED.load(Ordering::Relaxed) && (FORMS_LOCKED.load(Ordering::Relaxed) & !FORMS_HAVE.load(Ordering::Relaxed)) >> bit & 1 == 1
}

/// A test (`world_keys` of `archipelago.toml`): the keys are the file's, not the multiworld's.
static KEYS_TEST: AtomicBool = AtomicBool::new(false);
/// What the 14 star barriers of the world maps ask in the game (worlds 1 to 6: 3 and 7, 16, 28, 40, 55, 60 65 and 70; the special
/// world: 75, 80, 90, 100 and 110). Each number is the one of a single barrier, so it names it.
const GATES_VANILLA: [u32; 14] = [3, 7, 16, 28, 40, 55, 60, 65, 70, 75, 80, 90, 100, 110];
/// The Power Stars each barrier asks in this multiworld (the slot data's `star_gates`), in the order of `GATES_VANILLA`; `u32::MAX`: as in the game.
static GATES: [AtomicU32; 14] = [const { AtomicU32::new(u32::MAX) }; 14];

fn set_gates(gates: &[u32]) {
    for (i, cell) in GATES.iter().enumerate() {
        cell.store(gates.get(i).copied().unwrap_or(u32::MAX), Ordering::Relaxed);
    }
}

/// A star barrier is made with the Power Stars it asks in the game: with the multiworld's numbers it asks them instead, for the
/// check as for the text that says it.
#[unsafe(no_mangle)]
pub fn hle_ap_gate_new(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) {
        let asked = c.r[5];
        if let Some(i) = GATES_VANILLA.iter().position(|v| *v == asked) {
            let new = GATES[i].load(Ordering::Relaxed);
            if new != u32::MAX && new != asked {
                if let Some(dir) = LOG_DIR.get() {
                    log(dir, &format!("star barrier of {asked} Power Stars asks {new}"));
                }
                c.r[5] = new;
            }
        }
    }
    orig_fn_804e5a20(c);
}

/// The name of the player's slot (what the YAML calls the player).
static SLOT_NAME: Mutex<String> = Mutex::new(String::new());

pub(crate) fn slot_name() -> String {
    SLOT_NAME.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The galaxy of the goal star, once the slot data said it.
static GOAL_STAGE: Mutex<Option<String>> = Mutex::new(None);

/// What the goal asks, from the slot data: the Power Stars and the Green Stars the galaxy of the goal star needs (the Grandmaster
/// Galaxy asks for both kinds, the others only for the star barrier on the road to their place).
static GOAL_NEED: Mutex<Option<(u32, u32)>> = Mutex::new(None);
/// The Green Stars that end the game when all are taken (0: another goal), and how many are taken.
static GREEN_GOAL: AtomicU32 = AtomicU32::new(0);
static GREEN_TAKEN: AtomicU32 = AtomicU32::new(0);

/// What the file select says of the multiworld's file: the Power Stars, the Green Stars, and the goal with the stars still to find.
pub(crate) fn file_summary() -> (u32, u32, String) {
    let (power, green) = (STARS.load(Ordering::Relaxed), GREEN.load(Ordering::Relaxed));
    let shared = shared();
    let stage = GOAL_STAGE.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| shared.goal_stage.clone());
    let name = shared.galaxies.iter().find(|g| g.internal == stage).map(|g| g.name.clone()).unwrap_or(stage);
    let need = *GOAL_NEED.lock().unwrap_or_else(|e| e.into_inner());
    let green_goal = GREEN_GOAL.load(Ordering::Relaxed);
    let goal = match need {
        _ if green_goal > 0 => match green_goal.saturating_sub(GREEN_TAKEN.load(Ordering::Relaxed)) {
            0 => format!("Goal: all {green_goal} Green Stars"),
            left => format!("Goal: all {green_goal} Green Stars ({left} to go)"),
        },
        // The Grandmaster Galaxy: so many Power Stars and so many Green Stars, each kind counted for itself.
        Some((p, g)) if g > 0 => {
            let mut left = Vec::new();
            let (lp, lg) = (p.saturating_sub(power), g.saturating_sub(green));
            if lp > 0 {
                left.push(format!("{lp} Power"));
            }
            if lg > 0 {
                left.push(format!("{lg} Green"));
            }
            if MEDALS_ON.load(Ordering::Relaxed) {
                let lm = (shared.galaxies.len() as u32).saturating_sub(MEDALS.load(Ordering::Relaxed));
                if lm > 0 {
                    left.push(format!("{lm} Medals"));
                }
            }
            if left.is_empty() { format!("Goal: {name}") } else { format!("Goal: {name} ({} to go)", left.join(", ")) }
        }
        // The others: the barrier on the road to the place of the galaxy opens with Power Stars or Green Stars, as the game counts.
        Some((p, _)) => match p.saturating_sub(power + green) {
            0 => format!("Goal: {name}"),
            left => format!("Goal: {name} ({left} stars to go)"),
        },
        // Before the slot data: the last barrier of the game.
        None => {
            let last = match GATES[13].load(Ordering::Relaxed) {
                u32::MAX => GATES_VANILLA[13],
                n => n,
            };
            match last.saturating_sub(power + green) {
                0 => format!("Goal: {name}"),
                left => format!("Goal: {name} ({left} stars to go)"),
            }
        }
    };
    (power, green, goal)
}

/// What the 7 Hungry Lumas of the world maps ask in the game (worlds 1 to 7): the Star Bits. Each number is the one of a single Luma.
const LUMAS_VANILLA: [u32; 7] = [300, 700, 1000, 1200, 1500, 1800, 2000];
/// The Star Bits each Hungry Luma asks in this multiworld (the slot data's `hungry_lumas`), in the order of `LUMAS_VANILLA`.
static LUMAS: [AtomicU32; 7] = [const { AtomicU32::new(u32::MAX) }; 7];

fn set_lumas(lumas: &[u32]) {
    for (i, cell) in LUMAS.iter().enumerate() {
        cell.store(lumas.get(i).copied().unwrap_or(u32::MAX), Ordering::Relaxed);
    }
}

/// A Hungry Luma of a world map keeps what it asks in the part's parameters (its first number): with the multiworld's numbers the
/// part is changed before the Luma reads it, so that the Luma, the counter and the ship's Luma (which take it from there) agree.
#[unsafe(no_mangle)]
pub fn hle_ap_luma_new(c: &mut Cpu) {
    let params = c.r[6];
    if ENABLED.load(Ordering::Relaxed) && Mem::is_ram(params, 4) {
        let asked = c.mem.r32(params);
        if let Some(i) = LUMAS_VANILLA.iter().position(|v| *v == asked) {
            let new = LUMAS[i].load(Ordering::Relaxed);
            if new != u32::MAX && new != asked {
                if let Some(dir) = LOG_DIR.get() {
                    log(dir, &format!("Hungry Luma of {asked} Star Bits asks {new}"));
                }
                c.mem.w32(params, new);
            }
        }
    }
    orig_fn_804e6ad0(c);
}

/// The names of the keys, by world.
const KEY_ITEMS: [(u32, &str); 7] = [(1, "World 1 Key"), (2, "World 2 Key"), (3, "World 3 Key"), (4, "World 4 Key"), (5, "World 5 Key"), (6, "World 6 Key"), (7, "World S Key")];
static STARS: AtomicU32 = AtomicU32::new(0);
static GREEN: AtomicU32 = AtomicU32::new(0);
/// With the Comet Medals in the multiworld (`comet_medals` in the slot data): the medals received, which are the ones the game counts.
static MEDALS: AtomicU32 = AtomicU32::new(0);
/// ...and which: the galaxies (their folder's names) whose own Comet Medal item was received.
static MEDAL_OWNED: Mutex<Vec<String>> = Mutex::new(Vec::new());
static MEDALS_ON: AtomicBool = AtomicBool::new(false);
/// With the game's own medals (`comet_vanilla` in the slot data): the comet of a galaxy opens as soon as the medal of that galaxy is taken.
static COMET_SAVED_MODE: AtomicBool = AtomicBool::new(false);
/// The scenario number that the medal of a galaxy has as a location (the stars are 1 to 6).
const MEDAL_SCENARIO: i64 = 50;
/// Where `archipelago.log` is, for the hooks that cannot take the runtime's lock.
pub(crate) static LOG_DIR: OnceLock<PathBuf> = OnceLock::new();
/// For each counter hook: how many times the game has asked, and the last answer written down.
/// The callers (return addresses) of the counter functions that have been written down.
static SEEN_CALLERS: Mutex<BTreeMap<(usize, u32), u32>> = Mutex::new(BTreeMap::new());
/// Callers (return addresses) that always get the save's own star count, because the game decides story things by that count
/// and crashes with a count the save never went through (tried in game: the load of a save stopped during the black fade
/// as long as any of them got the multiworld count). Only the screens that show the count are left to the multiworld:
/// the file select, the coin counter and the pause menu.
///  - `8035b300`: `fn_8035B2B0`, next to `PostmanEvent` (Rosalina's letters)
///  - `80353938`: `fn_803538C0`, next to `MeisterDemoSimple` (a demo)
///  - `804bf33c`: `fn_804BF300`, runs when the ship is entered
///  - `804d6310`: `GameSequenceFunction::requestChangeStageAfterFileSelect`, picks the stage after the file select
///  - `804e5ba8`: `MiniStarCheckPoint::init`
const MINI_STAR_CHECK_POINT_INIT: u32 = 0x804e_5ba8;
const ALWAYS_REAL_COUNT: [u32; 5] = [0x8035_b300, 0x8035_3938, 0x804b_f33c, 0x804d_6310, 0x804e_5ba8];
/// `count_skip` of `archipelago.toml`, with `ALWAYS_REAL_COUNT`.
static COUNT_SKIP: OnceLock<Vec<u32>> = OnceLock::new();
/// The galaxy that is in the place of each galaxy of the ship, from the slot data (`galaxy_slots`): choosing a galaxy on the world map
/// starts the one that is in its place.
static GALAXY_SLOTS: std::sync::Mutex<Option<HashMap<String, String>>> = std::sync::Mutex::new(None);

fn set_galaxy_slots(slots: &std::collections::BTreeMap<String, String>) {
    let map: HashMap<String, String> = slots.iter().filter(|(slot, galaxy)| slot != galaxy).map(|(a, b)| (a.clone(), b.clone())).collect();
    *GALAXY_SLOTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(map);
}

/// The piece of music that plays in place of each piece (index of `ap_music::PIECES` -> index), from the slot data (`music`).
static MUSIC_SLOTS: std::sync::Mutex<Option<HashMap<usize, usize>>> = std::sync::Mutex::new(None);
/// The sky that is shown in place of each sky (model name -> model name), from the slot data (`skies`).
static SKY_SLOTS: std::sync::Mutex<Option<HashMap<String, String>>> = std::sync::Mutex::new(None);

fn set_music(music: &std::collections::BTreeMap<String, String>) {
    let map: HashMap<usize, usize> = music
        .iter()
        .filter_map(|(a, b)| Some((crate::ap_music::index_of(a)?, crate::ap_music::index_of(b)?)))
        .filter(|(a, b)| a != b)
        .collect();
    *MUSIC_SLOTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(map);
}

fn set_skies(skies: &std::collections::BTreeMap<String, String>) {
    let map: HashMap<String, String> = skies.iter().filter(|(a, b)| a != b).map(|(a, b)| (a.clone(), b.clone())).collect();
    *SKY_SLOTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(map);
}

/// `mario_color` and `luigi_color` of `archipelago.toml`: tests that take the place of the slot data's colours.
static COLOR_TEST: OnceLock<[Option<String>; 2]> = OnceLock::new();

/// Puts the colours of the outfits (the slot's, or the ones of the test lines of `archipelago.toml`) into effect.
fn set_colors(colors: &std::collections::BTreeMap<String, String>) {
    let test = COLOR_TEST.get();
    let pick = |who: &str, i: usize| test.and_then(|t| t[i].clone()).or_else(|| colors.get(who).cloned()).unwrap_or_default();
    crate::outfit::set_colors(&pick("mario", 0), &pick("luigi", 1));
}

/// `world_map_sky` of `archipelago.toml`: a test that puts one sky on every world map.
static WORLD_MAP_SKY_TEST: OnceLock<String> = OnceLock::new();

/// `count_set` of `archipelago.toml`: callers that are always answered the one number (to find what the ship looks at).
static COUNT_SET: OnceLock<Vec<(u32, u32)>> = OnceLock::new();
static COUNTER_HITS: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];
static COUNTER_LAST: [AtomicU32; 5] = [const { AtomicU32::new(u32::MAX) }; 5];

static RUNTIME: Mutex<Option<Runtime>> = Mutex::new(None);

struct Runtime {
    client: Client,
    dir: PathBuf,
    slot_name: String,
    saved: Saved,
    key: Option<String>,
    slot: Slot,
    /// Locations known to be checked (taken here, or checked on the server).
    checked: BTreeSet<i64>,
    /// Locations whose star is to be put into the save.
    to_apply: Vec<i64>,
    received: Vec<NetItem>,
    /// Stars per galaxy, from the slot data: what to look for in the save once connected.
    scenarios: HashMap<String, i64>,
    scan_pending: bool,
    goal: (String, i64),
    goal_sent: bool,
    /// With the Green Stars alone ending the game: the locations of the Green Stars (the game is over when all are taken).
    green_ids: BTreeSet<i64>,
    frames: u64,
    unknown_logged: BTreeSet<(String, i64)>,
    /// Stars of others were put into the save, which is not written yet: it is, as soon as the game is not writing it already.
    save_due: bool,
    /// The first list of items after a connection came (the ones after it can be new ones).
    items_seen: bool,
    /// The slot data of the connection, for the tracker, and what the tracker was last drawn from (so it is made again only when that changes).
    slot_data: Option<sb4_archipelago::serde_json::Value>,
    tracker_sig: (usize, usize, u32, u32),
    /// The Luma Shop: what each shelf costs (from the slot data), what the server says they hold, the line about the last purchase and
    /// what the board was last drawn from.
    shop_prices: Vec<u32>,
    shop_held: Vec<sb4_archipelago::Scouted>,
    shop_message: String,
    shop_sig: (u32, usize, usize),
}

/// The ids of the shop's locations are this plus the shelf's number (1, 2, ...): `shop_base` of `ap/shared.json`.
const SHOP_BASE: i64 = 5_290_000;

fn lock() -> MutexGuard<'static, Option<Runtime>> {
    RUNTIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// Writes a line to the game's log and to `archipelago.log`.
pub(crate) fn log(dir: &Path, text: &str) {
    eprintln!("[archipelago] {text}");
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("archipelago.log")) {
        let _ = writeln!(file, "{text}");
    }
}

/// Reads `archipelago.toml` from the folder of the settings file and, when there is one to follow, starts the client.
pub fn start(dir: &Path, room: &sb4_settings::ArchipelagoSettings) {
    let file = std::fs::read_to_string(dir.join("archipelago.toml")).ok();
    if file.is_none() && !room.is_set() {
        return;
    }
    // The room of the launcher's Archipelago page, when there is one, comes last, so that it is the one read; the rest of the file
    // (the options and the tests) stays.
    let mut text = file.unwrap_or_default();
    if !room.options.trim().is_empty() {
        text.push('\n');
        text.push_str(&room.options);
        text.push('\n');
    }
    if room.is_set() {
        let quoted = |v: &str| format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""));
        text.push_str(&format!("\nserver = {}\nslot = {}\npassword = {}\n", quoted(&room.server), quoted(&room.slot), quoted(&room.password)));
    }
    let shared = shared();
    let parsed = config::parse(&text, &shared.game, &format!("faceship-{}", std::process::id()));
    if !parsed.enabled {
        eprintln!("[archipelago] archipelago.toml has no server or slot, or is switched off: the game is the plain game");
        return;
    }
    // A new log for each run.
    let _ = std::fs::write(dir.join("archipelago.log"), "");
    let _ = LOG_DIR.set(dir.to_path_buf());
    COUNT_STARS.store(parsed.count_stars, Ordering::Relaxed);
    APPLY_STARS.store(parsed.apply_stars, Ordering::Relaxed);
    FAST_DEMOS.store(parsed.fast_demos, Ordering::Relaxed);
    SKIP_INTRO.store(parsed.skip_intro, Ordering::Relaxed);
    if parsed.warp_menu {
        let worlds = (1..=7u32)
            .map(|w| sb4_look::warp::World {
                name: if w == 7 { "World S".to_string() } else { format!("World {w}") },
                galaxies: shared
                    .galaxies
                    .iter()
                    .filter(|g| g.world == w && shared.scenario_count(&g.internal) > 0)
                    .map(|g| sb4_look::warp::Entry { name: g.name.clone(), internal: g.internal.clone(), scenarios: shared.scenario_count(&g.internal) })
                    .collect(),
            })
            .collect();
        sb4_look::warp::enable(worlds);
        eprintln!("[archipelago] warp board on: F9");
    }
    LUIGI_DOOR.store(parsed.open_luigi_door, Ordering::Relaxed);
    EARLY_ZOOM_OUT.store(parsed.zoom_out, Ordering::Relaxed);
    crate::debug_ship::ON.store(parsed.debug_ship, Ordering::Relaxed);
    REAL_FREEZE.store(parsed.real_freeze, Ordering::Relaxed);
    crate::debug_ship::SHOP_COLOR.store(parsed.shop_color, Ordering::Relaxed);
    crate::debug_ship::SHOP_LUMA.store(parsed.shop_luma, Ordering::Relaxed);
    // The shop's Luma is on the ship from the first load, before the server has told whether this slot has a shop (the slot data
    // sets it right afterwards): a ship that loads before the connection still has it.
    crate::debug_ship::SHOP.store(true, Ordering::Relaxed);
    let mut skip = ALWAYS_REAL_COUNT.to_vec();
    if parsed.barrier_count {
        // The star barriers (`MiniStarCheckPoint::init`) read the multiworld's count too: untested in game, the load of a save may stop.
        skip.retain(|a| *a != MINI_STAR_CHECK_POINT_INIT);
    }
    skip.extend(parsed.count_skip.iter().copied());
    let _ = COUNT_SKIP.set(skip);
    let _ = COUNT_SET.set(parsed.count_set.clone());
    if parsed.mario_color.is_some() || parsed.luigi_color.is_some() {
        let _ = COLOR_TEST.set([parsed.mario_color.clone(), parsed.luigi_color.clone()]);
    }
    if let Some(mask) = parsed.world_keys {
        KEYS_TEST.store(true, Ordering::Relaxed);
        KEYS_MODE.store(true, Ordering::Relaxed);
        WORLD_KEYS.store(mask, Ordering::Relaxed);
        crate::outfit::set_padlock(true);
    }
    if let Some(names) = parsed.locked_forms.as_ref() {
        FORMS_TEST.store(true, Ordering::Relaxed);
        FORMS_LOCKED.store(forms_mask(names), Ordering::Relaxed);
        FORMS_HAVE.store(0, Ordering::Relaxed);
    }
    if let Some(sky) = parsed.world_map_sky.clone() {
        let _ = WORLD_MAP_SKY_TEST.set(sky);
    }
    if !parsed.count_stars || !parsed.apply_stars {
        eprintln!("[archipelago] switched off by archipelago.toml: star counters {}, stars of others in the save {}", !parsed.count_stars, !parsed.apply_stars);
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("archipelago.log")) {
            let _ = writeln!(file, "switched off by archipelago.toml:{}{}", if parsed.count_stars { "" } else { " count_stars" }, if parsed.apply_stars { "" } else { " apply_stars" });
        }
    }
    let saved = Saved::load(&dir.join("archipelago-state.json"));
    let previous_last = saved.last.clone();
    let slot = saved.last.as_deref().map(|k| saved.slot(k)).unwrap_or_default();
    if saved.last.is_some() {
        STARS.store(slot.stars, Ordering::Relaxed);
        GREEN.store(slot.green, Ordering::Relaxed);
        MEDALS_ON.store(slot.medals.is_some(), Ordering::Relaxed);
        MEDALS.store(slot.medals.unwrap_or(0), Ordering::Relaxed);
        COUNTING.store(true, Ordering::Relaxed);
        set_galaxy_slots(&slot.galaxies);
        KEYS_MODE.store(slot.keys_mode, Ordering::Relaxed);
        WORLD_KEYS.store(slot.keys, Ordering::Relaxed);
        if !FORMS_TEST.load(Ordering::Relaxed) {
            FORMS_LOCKED.store(slot.forms_locked, Ordering::Relaxed);
            FORMS_HAVE.store(slot.forms, Ordering::Relaxed);
        }
        set_gates(&slot.gates);
        set_lumas(&slot.lumas);
        crate::outfit::set_padlock(slot.keys_mode);
        set_music(&slot.music);
        set_skies(&slot.skies);
    }
    set_colors(&slot.colors);
    log(dir, &format!("FaceShip Archipelago: connecting as {} to {}", parsed.config.slot, parsed.config.server));
    log(dir, &format!("this log is {}", dir.join("archipelago.log").display()));
    let slot_name = parsed.config.slot.clone();
    *SLOT_NAME.lock().unwrap_or_else(|e| e.into_inner()) = slot_name.clone();
    let client = Client::start(parsed.config);
    *lock() = Some(Runtime {
        client,
        dir: dir.to_path_buf(),
        slot_name,
        saved,
        key: None,
        slot,
        checked: BTreeSet::new(),
        to_apply: Vec::new(),
        received: Vec::new(),
        scenarios: HashMap::new(),
        scan_pending: false,
        goal: (shared.goal_stage.clone(), shared.goal_scenario),
        goal_sent: false,
        green_ids: BTreeSet::new(),
        frames: 0,
        unknown_logged: BTreeSet::new(),
        save_due: false,
        items_seen: false,
        slot_data: None,
        tracker_sig: (usize::MAX, 0, 0, 0),
        shop_prices: Vec::new(),
        shop_held: Vec::new(),
        shop_message: String::new(),
        shop_sig: (u32::MAX, 0, 0),
    });
    ENABLED.store(true, Ordering::Relaxed);
    if parsed.swap_saves {
        let dir = dir.to_path_buf();
        sb4_hw::saves::set_gate(move |data| swap_saves(&dir, data, previous_last.as_deref()));
    }
}

const SAVE_FILES: [&str; 2] = ["GameData.bin", "banner.bin"];

/// A folder name from a multiworld's key (letters, digits, `-` and `_`; the rest is `_`).
fn folder_name(key: &str) -> String {
    key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

fn copy_saves(from: &Path, to: &Path) -> bool {
    let mut any = false;
    for name in SAVE_FILES {
        if from.join(name).is_file() {
            if std::fs::create_dir_all(to).is_err() || std::fs::copy(from.join(name), to.join(name)).is_err() {
                return false;
            }
            any = true;
        }
    }
    any
}

/// Before the game first reads its save: waits for the connection to say which multiworld this is, then makes sure the save in
/// place is that multiworld's. The save of the multiworld that was left is kept in `saves-multiworlds/<multiworld>`, the one put
/// back is the one of the multiworld that is joined again, and a multiworld never played starts from an empty save. What is
/// replaced is first copied to `saves-backup/<date>`. `archipelago-saves.txt` says which multiworld the save in place belongs to.
/// Returns `true` when it is done (not to be run again).
fn swap_saves(dir: &Path, data: &Path, previous_last: Option<&str>) -> bool {
    let started = std::time::Instant::now();
    // The connection is read here, as the game's main loop would, until the multiworld is known.
    let key = loop {
        {
            let Ok(mut guard) = RUNTIME.try_lock() else { return false };
            let Some(rt) = guard.as_mut() else { return true };
            for event in rt.client.poll() {
                let refused = matches!(event, Event::Refused(_));
                rt.handle(event);
                if refused {
                    log(dir, "saves: the slot was refused, the save in place stays as it is");
                    return true;
                }
            }
            if let Some(key) = rt.key.clone() {
                break key;
            }
        }
        if started.elapsed() > std::time::Duration::from_secs(20) {
            log(dir, "saves: the connection did not come in time, the save in place stays as it is");
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let record = dir.join("archipelago-saves.txt");
    let owner = std::fs::read_to_string(&record).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    let has_live = data.join("GameData.bin").is_file();
    // A save from before this existed belongs to the multiworld that was played last.
    let owner = owner.or_else(|| previous_last.filter(|_| has_live).map(str::to_string));
    if owner.as_deref() == Some(key.as_str()) {
        let _ = std::fs::write(&record, &key);
        log(dir, "saves: the save in place is this multiworld's");
        return true;
    }
    let worlds = dir.join("saves-multiworlds");
    if has_live {
        if let Some(old) = &owner {
            if copy_saves(data, &worlds.join(folder_name(old))) {
                log(dir, &format!("saves: the save of the multiworld left is kept ({old})"));
            }
        }
        let backup = dir.join("saves-backup").join(sb4_hw::saves::stamp_now());
        if copy_saves(data, &backup) {
            log(dir, &format!("saves: the save in place is backed up in {}", backup.display()));
        }
    }
    for name in SAVE_FILES {
        let _ = std::fs::remove_file(data.join(name));
    }
    let back = worlds.join(folder_name(&key));
    if back.join("GameData.bin").is_file() {
        let _ = std::fs::create_dir_all(data);
        copy_saves(&back, data);
        log(dir, &format!("saves: the save of this multiworld is put back ({key})"));
    } else {
        log(dir, &format!("saves: a multiworld not played yet, the game starts from an empty save ({key})"));
    }
    let _ = std::fs::write(&record, &key);
    true
}

/// A star was taken (or put into the save: the original routine runs first).
#[unsafe(no_mangle)]
pub fn hle_ap_set_power_star(c: &mut Cpu) {
    let (name, scenario) = (c.r[3], c.r[4] as i32 as i64);
    let stage = ENABLED.load(Ordering::Relaxed).then(|| c.mem.read_cstr(name, 64));
    orig_fn_804d2520(c);
    if let Some(stage) = stage {
        star_taken(&stage, scenario);
    }
}

/// The galaxy Mario is in and its scenario, read from the game when something is touched (the star's own check goes at once,
/// not after the cutscene: the save of it, later, finds the location already sent).
fn here(c: &mut Cpu) -> Option<(String, i64)> {
    let (saved, lr) = (c.r[1], c.lr);
    c.r[1] -= 128;
    let name = call(c, fn_80056550, 0, 0);
    let scenario = call(c, fn_800564c0, 0, 0) as i32 as i64;
    c.r[1] = saved;
    c.lr = lr;
    (Mem::is_ram(name, 1) && scenario > 0).then(|| (c.mem.read_cstr(name, 64), scenario))
}

fn touched(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) {
        if let Some((stage, scenario)) = here(c) {
            star_taken(&stage, scenario);
        }
    }
}

/// A Power Star or a Green Star is touched: its check is sent at once.
#[unsafe(no_mangle)]
pub fn hle_ap_star_get(c: &mut Cpu) {
    touched(c);
    orig_fn_80452b40(c);
}

/// A Grand Star is touched.
#[unsafe(no_mangle)]
pub fn hle_ap_grand_get(c: &mut Cpu) {
    touched(c);
    // The Grand Star's own cutscene (GrandStarReturnDemoStarter) crashes once the multiworld skips the cutscenes around it, so every
    // Grand Star but the last one (Bowser's Galaxy Generator: the credits) goes back to the ship like a Power Star.
    let last = here(c).map(|(stage, _)| stage == "VsKoopaLv3Galaxy").unwrap_or(true);
    if ENABLED.load(Ordering::Relaxed) && !last {
        orig_fn_80452b40(c);
    } else {
        orig_fn_80452b70(c);
    }
}

/// A Comet Medal is touched.
#[unsafe(no_mangle)]
pub fn hle_ap_medal_get(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) && MEDALS_ON.load(Ordering::Relaxed) {
        if let Some((stage, _)) = here(c) {
            star_taken(&stage, MEDAL_SCENARIO);
        }
    }
    orig_fn_804d8150(c);
}

/// Where `CometMedalCounter::control` asks whether the stage's medal is in hand (the return address of its call).
const COMET_MEDAL_INDICATOR_ASKS: u32 = 0x8046_4d9c;

/// `GameSequenceFunction::isCollectTicoCoinInStage`: the medal of the stage is "in hand" (counter, picture) only when the multiworld gave
/// the medal of this very galaxy; the check itself went out when it was touched.
#[unsafe(no_mangle)]
pub fn hle_ap_medal_in_stage(c: &mut Cpu) {
    let lr = c.lr;
    orig_fn_804d8180(c);
    // The stage's own indicator (the ring under the counters) fills as soon as the medal is touched: it is the place's check, which is
    // already sent, not the medal's item.
    if lr == COMET_MEDAL_INDICATOR_ASKS {
        c.lr = lr;
        return;
    }
    if c.r[3] & 0xff != 0 && ENABLED.load(Ordering::Relaxed) && MEDALS_ON.load(Ordering::Relaxed) {
        let taken = c.r[3];
        let here = here(c).map(|(stage, _)| MEDAL_OWNED.lock().map(|m| m.contains(&stage)).unwrap_or(false)).unwrap_or(false);
        c.r[3] = if here { taken } else { 0 };
    }
    c.lr = lr;
}

/// `PauseMenu::appear` adds one to the Comet Medals it shows when the medal of the stage was touched (`isCollectTicoCoinSaved`), whatever
/// the item of that place is. With the medals in the multiworld the count is the medals received (`calcTicoCoinNum`), which already
/// has the stage's own medal if it was received: the menu adds nothing.
const PAUSE_MENU_ASKS_MEDAL_SAVED: u32 = 0x8048_70f8;

#[unsafe(no_mangle)]
pub fn hle_ap_medal_saved(c: &mut Cpu) {
    let lr = c.lr;
    orig_fn_804d81b0(c);
    if lr == PAUSE_MENU_ASKS_MEDAL_SAVED && ENABLED.load(Ordering::Relaxed) && MEDALS_ON.load(Ordering::Relaxed) {
        c.r[3] = 0;
    }
    c.lr = lr;
}

/// `TriggerChecker::getLevel`: the title screen (`TitleSequenceProduct::exeLogoDisplay`) leaves when A and B are both held. With
/// Archipelago, A alone leaves it: the B check, asked at that place, is always met.
#[unsafe(no_mangle)]
pub fn hle_ap_title_b(c: &mut Cpu) {
    let lr = c.lr;
    orig_fn_80068fb0(c);
    if lr == 0x804a_5234 && ENABLED.load(Ordering::Relaxed) {
        c.r[3] = 1;
    }
    c.lr = lr;
}

// --- the star select: every star that can be taken is there --------------------------------------------------------------------------

/// What the multiworld says of the stars of a galaxy (by the name of its folder): the ones that are not places of this game, the forms each
/// one needs (a mask of `FORM_ITEMS`), the comet stars that ask for the Comet Medal of the galaxy, and whether the comet asks for all of them.
#[derive(Default, Clone)]
struct SelectData {
    absent: Vec<u32>,
    #[allow(dead_code)] // the select shows these stars anyway; kept with the data
    forms: HashMap<u32, u32>,
    comet_own: Vec<u32>,
    /// The comet stars of the galaxy with the game's own medals: they wait for the medal of the galaxy.
    comet_saved: Vec<u32>,
    comet_all: bool,
}

static SELECT: Mutex<Option<HashMap<String, SelectData>>> = Mutex::new(None);
/// The Green Stars are on the star select (every game mode but Bowser's).
/// The goal is a Green Star one (the Power Stars are given, the seed has none to find).
static GREEN_ONLY: AtomicBool = AtomicBool::new(false);
static GREEN_SELECT: AtomicBool = AtomicBool::new(false);

fn set_select(slot_data: &sb4_archipelago::serde_json::Value) {
    let mut map = HashMap::new();
    if let Some(galaxies) = slot_data.pointer("/tracker/galaxies").and_then(|g| g.as_object()) {
        for (name, entry) in galaxies {
            let list = |key: &str| -> Vec<u32> { entry.get(key).and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|n| n.as_u64().map(|n| n as u32)).collect()).unwrap_or_default() };
            let forms = entry
                .get("forms")
                .and_then(|f| f.as_object())
                .map(|f| {
                    f.iter()
                        .filter_map(|(n, names)| {
                            let names: Vec<String> = names.as_array()?.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
                            Some((n.parse().ok()?, forms_mask(&names)))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let comet_all = entry.get("comet").and_then(|c| c.as_object()).is_some_and(|c| !c.is_empty());
            map.insert(name.clone(), SelectData { absent: list("absent"), forms, comet_own: list("comet_own"), comet_saved: list("comet_saved"), comet_all });
        }
    }
    // (A seed from before the key was in the slot data: with the Green Stars alone no Power Star is a place of the game, so Bowser's Galaxy
    // Generator has no first star.)
    let no_power_stars = map.get("VsKoopaLv3Galaxy").is_some_and(|d| d.absent.contains(&1));
    let vanilla = slot_data.get("comet_vanilla").and_then(|v| v.as_bool()).unwrap_or(false);
    COMET_SAVED_MODE.store(vanilla, Ordering::Relaxed);
    // With the medals left to the game, the stages have the game's medal (and its picture); else the one with the Archipelago logo.
    if MODEL_CUSTOM.swap(!vanilla, Ordering::Relaxed) == vanilla {
        crate::medal_icon::set_model(!vanilla);
    }
    GREEN_ONLY.store(slot_data.get("stars_with_green").and_then(|v| v.as_bool()).unwrap_or(no_power_stars), Ordering::Relaxed);
    GREEN_SELECT.store(slot_data.get("green_select").and_then(|v| v.as_bool()).unwrap_or(false), Ordering::Relaxed);
    *SELECT.lock().unwrap_or_else(|e| e.into_inner()) = (!map.is_empty()).then_some(map);
}

fn select_data(stage: &str) -> Option<SelectData> {
    if !ENABLED.load(Ordering::Relaxed) {
        return None;
    }
    SELECT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(stage).cloned())
}

/// The Comet Medal of the galaxy is saved in the game (its own flag, `isOnGalaxyFlagTicoCoin`).
fn medal_saved(c: &mut Cpu, stage: &str) -> bool {
    let saved = c.r[1];
    c.r[1] -= 192;
    let at = stage_name(c, stage);
    c.r[3] = at;
    orig_fn_804d2b20(c);
    let on = c.r[3] & 0xff != 0;
    c.r[1] = saved;
    on
}

/// The comet of a galaxy is there when the Comet Medal of the galaxy was received (the Grandmaster comet: all of them); with the game's own
/// medals, when the medal of the galaxy is saved.
fn comet_there(c: &mut Cpu, stage: &str) -> bool {
    if COMET_SAVED_MODE.load(Ordering::Relaxed) && !MEDALS_ON.load(Ordering::Relaxed) {
        return medal_saved(c, stage);
    }
    if stage == "DimensionBigCastleGalaxy" {
        return MEDALS.load(Ordering::Relaxed) >= shared().galaxies.len() as u32;
    }
    MEDAL_OWNED.lock().map(|m| m.iter().any(|g| g == stage)).unwrap_or(false)
}

/// `MiniComet::appear`: the little animation of a comet arriving on the world map (it only plays and goes away). With the multiworld the
/// comets come with the Comet Medals, so it is not played: the object stays where it was, dead.
#[unsafe(no_mangle)]
pub fn hle_ap_minicomet_appear(c: &mut Cpu) {
    if !ENABLED.load(Ordering::Relaxed) {
        orig_fn_804e32a0(c);
    }
}

/// `MiniComet::init`: the comet icon floating by a galaxy on the world map (a yellow star): the object comes alive as soon as it is made (the
/// `appear` above is only its animation), so with the multiworld it is put to rest right after.
#[unsafe(no_mangle)]
pub fn hle_ap_minicomet_init(c: &mut Cpu) {
    let this = c.r[3];
    orig_fn_804e3230(c);
    if ENABLED.load(Ordering::Relaxed) {
        call(c, fn_80237570, this, 0);
    }
}

/// `PowerStar::init`: a Green Star placed in the level (`+0x135` is its `GreenStar` flag, `+0x90` its number) that is not a place of this
/// multiworld (the Green Stars the seed did not pick) is no use: it is put to rest at once, so the level holds only the ones that count.
#[unsafe(no_mangle)]
pub fn hle_ap_power_star_init(c: &mut Cpu) {
    let this = c.r[3];
    orig_fn_802df5c0(c);
    if !ENABLED.load(Ordering::Relaxed) || c.mem.r8(this + 0x135) == 0 {
        return;
    }
    let number = c.mem.r32(this + 0x90) as i32;
    if number <= 0 {
        return;
    }
    let stage_at = call(c, fn_80056550, 0, 0);
    let stage = if Mem::is_ram(stage_at, 1) { c.mem.read_cstr(stage_at, 64) } else { String::new() };
    if let Some(data) = select_data(&stage) {
        if data.absent.contains(&(number as u32)) {
            journal(format!("green star {number} of {stage} is not in the multiworld: removed from the level"), true);
            call(c, fn_80237570, this, 0);
        }
    }
}

/// `GalaxyStatusIcon::control`, each frame: the little icon by each galaxy on the world map (the star, the comet, the crown, the medal of its
/// state). With the multiworld the star and the comet say nothing true (the game's own stars are not the multiworld's): they are hidden.
#[unsafe(no_mangle)]
pub fn hle_ap_status_icon_control(c: &mut Cpu) {
    let (this, lr) = (c.r[3], c.lr);
    orig_fn_80472aa0(c);
    if ENABLED.load(Ordering::Relaxed) {
        // The star and the comet go; the crown and the medal (the game's own, true ones) stay.
        for pane in ["PicStar", "PicComet"] {
            let name = guest_name(c, pane);
            call(c, fn_8002edd0, this, name);
        }
    }
    c.r[3] = this;
    c.lr = lr;
}

/// `MR::addGalaxyPowerStarIcons(buffer, ?, galaxy, pad, placeholders)`: the row of star icons of a galaxy's panel on the world map. The game
/// keeps three places for the normal stars and a grey star for each one that is not there. With the Green Stars alone the Power Stars are
/// not places of the multiworld, so the row holds the Green Stars only.
#[unsafe(no_mangle)]
pub fn hle_ap_panel_icons(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) {
        let name = if Mem::is_ram(c.r[5], 1) { c.mem.read_cstr(c.r[5], 64) } else { String::new() };
        journal(format!("panel icons of {name:?}: pad r6={} placeholders r7={} green_only={}", c.r[6], c.r[7], GREEN_ONLY.load(Ordering::Relaxed)), true);
    }
    if ENABLED.load(Ordering::Relaxed) && GREEN_ONLY.load(Ordering::Relaxed) {
        c.r[6] = 0;
        c.r[7] = 0;
    }
    orig_fn_80041d60(c);
}

/// `GalaxyStatusAccessor::hasPowerStar(star)`, asked by the row of star icons of a panel (the two calls of `addGalaxyPowerStarIcons`, at
/// 0x80041da4 and 0x80041ebc). The save holds the Power Stars that were received, so the game draws a star it thinks is taken for each
/// of them, whether the star is a place of the multiworld or not. With the Green Stars alone the answer is "no" there: the star then
/// goes through `isOpenScenario`, which says what the multiworld says.
#[unsafe(no_mangle)]
pub fn hle_ap_has_power_star(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) && GREEN_ONLY.load(Ordering::Relaxed) && (c.lr == 0x80041da8 || c.lr == 0x80041ec0) {
        journal(format!("panel row: star {} is taken in the save, drawn as not taken (from {:#x})", c.r[4] as i32, c.lr), true);
        c.r[3] = 0;
        return;
    }
    orig_fn_804d1d70(c);
}

/// `MR::isOnGalaxyFlagComet(galaxy)`, asked by the row of star icons of a panel (0x80041ff0) for a star of a comet: the game draws the
/// icon of a comet star when the galaxy's comet is on. With the Green Stars alone the comet stars are not places of the multiworld.
#[unsafe(no_mangle)]
pub fn hle_ap_panel_comet_flag(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) && GREEN_ONLY.load(Ordering::Relaxed) && c.lr == 0x80041ff4 {
        journal(format!("panel row: the comet of the galaxy is on, the comet star is not drawn (from {:#x})", c.lr), true);
        c.r[3] = 0;
        return;
    }
    orig_fn_80024f60(c);
}

/// The name of the return of the stars with the presentation of a new inhabitant of the ship ("パワースター帰還[NPC紹介]": Lubba comes to
/// speak and takes Mario to the other side of the ship), and the name of the plain return, whose text is the start of the first (Shift-JIS).
const NPC_RETURN_DEMO: &[u8] = b"\x83p\x83\x8f\x81[\x83X\x83^\x81[\x8bA\x8a\xd2[NPC\x8f\xd0\x89\xee]\0";
const PLAIN_RETURN_DEMO: &[u8] = b"\x83p\x83\x8f\x81[\x83X\x83^\x81[\x8bA\x8a\xd2\0";
/// Where the game keeps the name of the plain return (its data, in the same table as the one of the presentation).
const PLAIN_RETURN_DEMO_AT: u32 = 0x80680dc4;

/// The conversation that follows the return of the stars when a new inhabitant has come (Lubba speaks, the camera looks at him): the names of
/// its event ("顔惑星注目会話イベント301") and of its demo ("注目会話デモ"), Shift-JIS.
const NPC_TALK_EVENT: &[u8] = b"\x8a\xe7\x98f\x90\xaf\x92\x8d\x96\xda\x89\xef\x98b\x83C\x83x\x83\x93\x83g";
const NPC_TALK_DEMO: &[u8] = b"\x92\x8d\x96\xda\x89\xef\x98b\x83f\x83\x82";

/// The talk that the conversation brings (without its cutscene the game lets it go on with Mario free): the first talk asked in the 30
/// seconds after the cutscene is refused (its owner asks again at every frame and is refused again) for the next 3 minutes.
static NPC_TALK_CTRL: AtomicU32 = AtomicU32::new(0);
static NPC_TALK_ARMED_UNTIL: AtomicU32 = AtomicU32::new(0);
static NPC_TALK_REFUSED_UNTIL: AtomicU32 = AtomicU32::new(0);

/// `TalkDirector::request(director, talk, ...)`: a talk asks to start.
#[unsafe(no_mangle)]
pub fn hle_ap_talk_request(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) && SKIP_INTRO.load(Ordering::Relaxed) && Mem::is_ram(c.r[4], 0x58) {
        let (ctrl, now) = (c.r[4], FRAME_NOW.load(Ordering::Relaxed));
        if NPC_TALK_CTRL.load(Ordering::Relaxed) == 0 && now < NPC_TALK_ARMED_UNTIL.load(Ordering::Relaxed) {
            let id = call(c, fn_8037a900, ctrl, 0);
            journal(format!("a talk {id} ({ctrl:#x}) comes after the skipped conversation: refused"), true);
            NPC_TALK_CTRL.store(ctrl, Ordering::Relaxed);
            NPC_TALK_REFUSED_UNTIL.store(now + 10800, Ordering::Relaxed);
        }
        if NPC_TALK_CTRL.load(Ordering::Relaxed) == ctrl && now < NPC_TALK_REFUSED_UNTIL.load(Ordering::Relaxed) {
            c.r[3] = 0;
            return;
        }
    }
    orig_fn_80379110(c);
}

/// `DemoStartRequestUtil::startDemoSystem(object, name, ...)`, where every start of a cutscene goes through: the return of the stars with the presentation of a new inhabitant is started as the plain return (the
/// same actors are registered for both), so that the stars come back without Lubba coming to speak.
#[unsafe(no_mangle)]
pub fn hle_ap_try_start_demo(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) && Mem::is_ram(c.r[4], 1) {
        journal(format!("a cutscene starts: {} (from {:#x})", raw_name(c, c.r[4]), c.lr), true);
    }
    if ENABLED.load(Ordering::Relaxed) && SKIP_INTRO.load(Ordering::Relaxed) && Mem::is_ram(c.r[4], 32) {
        let name = c.mem.read_bytes(c.r[4], 32);
        if name.starts_with(NPC_TALK_EVENT) || name.starts_with(NPC_TALK_DEMO) {
            journal(format!("the conversation about a new inhabitant is not started ({})", raw_name(c, c.r[4])), true);
            NPC_TALK_CTRL.store(0, Ordering::Relaxed);
            NPC_TALK_ARMED_UNTIL.store(FRAME_NOW.load(Ordering::Relaxed) + 1800, Ordering::Relaxed);
            return;
        }
    }
    if ENABLED.load(Ordering::Relaxed) && SKIP_INTRO.load(Ordering::Relaxed) && Mem::is_ram(c.r[4], NPC_RETURN_DEMO.len() as u32) && Mem::is_ram(PLAIN_RETURN_DEMO_AT, PLAIN_RETURN_DEMO.len() as u32) {
        if c.mem.read_bytes(c.r[4], NPC_RETURN_DEMO.len() as u32) == NPC_RETURN_DEMO && c.mem.read_bytes(PLAIN_RETURN_DEMO_AT, PLAIN_RETURN_DEMO.len() as u32) == PLAIN_RETURN_DEMO {
            journal("the return of the stars with a presentation by Lubba starts as the plain return".to_string(), true);
            c.r[4] = PLAIN_RETURN_DEMO_AT;
        }
    }
    orig_fn_8013a960(c);
}

/// `ScenarioSelectLayout::exeAppearCometWarning`: the "comet detected" notice that shows when a galaxy's select opens. With the multiworld
/// the comets come with the Comet Medals and the notice is only a wait, so the select goes straight to the stars (its wait nerve).
#[unsafe(no_mangle)]
pub fn hle_ap_comet_warning(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) {
        let this = c.r[3];
        let nerve = c.r[13].wrapping_sub(0x1b6c);
        call(c, fn_8047a420, this, nerve);
    } else {
        orig_fn_8048f540(c);
    }
}

/// `KinopioPostman::init`: with the multiworld the Toad postman and his letters are not there (the letters tell nothing the multiworld uses).
#[unsafe(no_mangle)]
pub fn hle_ap_postman_init(c: &mut Cpu) {
    let this = c.r[3];
    orig_fn_8034f300(c);
    if ENABLED.load(Ordering::Relaxed) {
        call(c, fn_80237570, this, 0);
    }
}

/// `GameDataFunction::isOnGameEventFlagFinalGalaxyAppearance`: with the multiworld the Grandmaster Galaxy is shut by the world's key and
/// the star barriers (the multiworld's logic), not by the game's own event (120 stars taken in the save).
#[unsafe(no_mangle)]
pub fn hle_ap_final_galaxy(c: &mut Cpu) {
    let lr = c.lr;
    orig_fn_804d2dd0(c);
    if ENABLED.load(Ordering::Relaxed) && SELECT.lock().map(|s| s.is_some()).unwrap_or(false) {
        c.r[3] = 1;
    }
    c.lr = lr;
}

/// Where the game's code of a galaxy's panel on the world map (`addGalaxyPowerStarIcons`) asks if a star is there to be taken: the normal
/// stars (two loops) and the Green Stars (the last).
const PANEL_STARS: [u32; 2] = [0x8004_1e48, 0x8004_2038];
const PANEL_GREENS: u32 = 0x8004_20e8;

/// `GalaxyStatusAccessor::isOpenScenario(scenario)`: in the panels of the world map every star of the select is there, in black while it is not
/// taken (the stars that are not in this multiworld, the comets without their medal, the Green Stars that are not in the yaml are not).
#[unsafe(no_mangle)]
pub fn hle_ap_open_scenario(c: &mut Cpu) {
    let (acc, n, lr) = (c.r[3], c.r[4], c.lr);
    orig_fn_804d2010(c);
    let result = c.r[3];
    if ENABLED.load(Ordering::Relaxed) && (PANEL_STARS.contains(&lr) || lr == PANEL_GREENS) {
        c.lr = 0;
        let name = call(c, fn_804d1910, acc, 0);
        let stage = if Mem::is_ram(name, 1) { c.mem.read_cstr(name, 64) } else { String::new() };
        if let Some(data) = select_data(&stage) {
            let taken = call(c, fn_804d1d70, acc, n) & 0xff != 0;
            let shown = taken || select_visible(c, acc, &stage, &data, n, lr == PANEL_GREENS);
            journal(format!("panel {stage} star {n} {} taken={taken} absent={:?} green_select={} game_says={result} -> {shown}", if lr == PANEL_GREENS { "green" } else { "normal" }, data.absent, GREEN_SELECT.load(Ordering::Relaxed)), true);
            c.r[3] = shown as u32;
            c.lr = lr;
            return;
        }
        journal(format!("panel {stage:?} star {n}: no data, game says {result}"), true);
        c.r[3] = result;
    }
    c.lr = lr;
}

/// `GameDataFunction::isOnGalaxyFlagTicoCoin(galaxy)`: the panels of the world map (the galaxy's, and the world's list) show the Comet Medal as
/// taken only when it was received in the multiworld, not when the object was only touched.
#[unsafe(no_mangle)]
pub fn hle_ap_medal_shown(c: &mut Cpu) {
    let (name, lr) = (c.r[3], c.lr);
    let stage = (ENABLED.load(Ordering::Relaxed) && MEDALS_ON.load(Ordering::Relaxed) && matches!(lr, 0x804a_9654 | 0x8045_e530) && Mem::is_ram(name, 1)).then(|| c.mem.read_cstr(name, 64));
    orig_fn_804d2b20(c);
    if let Some(stage) = stage {
        c.r[3] = comet_there(c, &stage) as u32;
    }
    c.lr = lr;
}

/// `GameDataFunction::isOnGalaxyFlagComet(galaxy)`: with the Comet Medals in the multiworld, a comet is there when its medal is held.
#[unsafe(no_mangle)]
pub fn hle_ap_comet_flag(c: &mut Cpu) {
    let lr = c.lr;
    let stage = (ENABLED.load(Ordering::Relaxed) && (MEDALS_ON.load(Ordering::Relaxed) || COMET_SAVED_MODE.load(Ordering::Relaxed)) && Mem::is_ram(c.r[3], 1)).then(|| c.mem.read_cstr(c.r[3], 64));
    orig_fn_804d2bf0(c);
    if let Some(stage) = stage {
        if let Some(data) = select_data(&stage) {
            if data.comet_all || !data.comet_own.is_empty() || !data.comet_saved.is_empty() {
                c.r[3] = comet_there(c, &stage) as u32;
            }
        }
    }
    c.lr = lr;
}

/// The star `n` of the galaxy is on the select: taken, or one the player can go for (it is a place of this game, and the game's own test
/// says it is open: the comet only with its medal, the Green Stars from the start).
fn select_visible(c: &mut Cpu, acc: u32, stage: &str, data: &SelectData, n: u32, green: bool) -> bool {
    if data.absent.contains(&n) {
        return false;
    }
    // (A star whose form is not held is on the select all the same: the tracker says what it asks for.)
    if green {
        return GREEN_SELECT.load(Ordering::Relaxed);
    }
    if (data.comet_own.contains(&n) || data.comet_saved.contains(&n)) && !comet_there(c, stage) {
        return false;
    }
    // The game's own test (`isOpenScenario`) is not asked for the stars that are places of this game: it says no to a star that its story
    // opens later (the Bowser galaxies, the stars that come after another), and with the multiworld the star is there to be taken, or the
    // select of a galaxy would be empty. (The comets still wait for their medal, above.)
    let _ = acc;
    true
}

/// A word of guest memory to hand the game's functions a pointer to (the accessors are passed by address).
fn select_scratch(c: &Cpu) -> u32 {
    static MEM: OnceLock<u32> = OnceLock::new();
    *MEM.get_or_init(|| crate::messages::scratch(&c.mem, 16))
}

/// `ScenarioSelectLayout::calcDisplayScenarioNum(long* normal, long* green)`: how many stars the select shows.
#[unsafe(no_mangle)]
pub fn hle_ap_select_count(c: &mut Cpu) {
    let (this, normal_out, green_out, lr) = (c.r[3], c.r[4], c.r[5], c.lr);
    let stage_at = call(c, fn_80056550, 0, 0);
    let stage = if Mem::is_ram(stage_at, 1) { c.mem.read_cstr(stage_at, 64) } else { String::new() };
    let Some(data) = select_data(&stage) else {
        c.r[3] = this;
        c.r[4] = normal_out;
        c.r[5] = green_out;
        c.lr = lr;
        return orig_fn_8048e5a0(c);
    };
    let at = select_scratch(c);
    let handle = call(c, fn_804d22c0, 0, 0);
    c.mem.w32(at, handle);
    let green_n = call(c, fn_804d19a0, at, 0);
    let total = call(c, fn_80057bf0, 0, 0) as i32;
    let (mut normal, mut greens) = (0u32, 0u32);
    for n in 1..=(total - green_n as i32).max(0) as u32 {
        if call(c, fn_80024a60, n, 0) & 0xff != 0 {
            normal += 1;
        } else if call(c, fn_804d1cf0, at, n) & 0xff == 0 && select_visible(c, at, &stage, &data, n, false) {
            normal += 1;
        }
    }
    for i in 0..green_n {
        let n = (total as u32 - green_n) + i + 1;
        if call(c, fn_80024a60, n, 0) & 0xff != 0 || select_visible(c, at, &stage, &data, n, true) {
            greens += 1;
        }
    }
    c.mem.w32(normal_out, normal);
    c.mem.w32(green_out, greens);
    c.lr = lr;
    let _ = this;
}

/// `ScenarioSelectLayout::appearAllStar(long, long greens, bool)`: the stars of the select, in their places. Every star that can be taken
/// is there (the game shows one new star at a time); the first of them carries the mark of the new star.
#[unsafe(no_mangle)]
pub fn hle_ap_select_appear(c: &mut Cpu) {
    let (this, r4, greens_shown, r6, lr) = (c.r[3], c.r[4], c.r[5], c.r[6], c.lr);
    let stage_at = call(c, fn_80056550, 0, 0);
    let stage = if Mem::is_ram(stage_at, 1) { c.mem.read_cstr(stage_at, 64) } else { String::new() };
    let Some(data) = select_data(&stage) else {
        c.r[3] = this;
        c.r[4] = r4;
        c.r[5] = greens_shown;
        c.r[6] = r6;
        c.lr = lr;
        return orig_fn_8048e6a0(c);
    };
    let at = select_scratch(c);
    let handle = call(c, fn_804d22c0, 0, 0);
    c.mem.w32(at, handle);
    let flag120 = call(c, fn_804d2d90, 0, 0) & 0xff != 0;
    let done = if flag120 { call(c, fn_804d1de0, at, 0) } else { call(c, fn_804d1e70, at, 0) } & 0xff != 0;
    let owned_type = if done { 2 } else { 1 };
    let (pane_comet, pane_new, pane_hidden) = (c.mem.r32(c.r[2].wrapping_add(0x29f0)), c.mem.r32(c.r[2].wrapping_add(0x29e8)), c.mem.r32(c.r[2].wrapping_add(0x29ec)));
    const TABLE1: u32 = 0x8064_caf0;
    const TABLE2: u32 = 0x8064_cb08;
    let green_n = call(c, fn_804d19a0, at, 0);
    let total = call(c, fn_80057bf0, 0, 0) as i32;
    let (mut slot, mut marked) = (0u32, false);
    for n in 1..=(total - green_n as i32).max(0) as u32 {
        let name = call(c, fn_80056550, 0, 0);
        if call(c, fn_80024a60, n, 0) & 0xff != 0 {
            call3(c, fn_8048e960, this, slot, n, owned_type);
            slot += 1;
            continue;
        }
        if call(c, fn_804d1cf0, at, n) & 0xff == 0 {
            if !select_visible(c, at, &stage, &data, n, false) {
                continue;
            }
            call3(c, fn_8048e960, this, slot, n, 0);
            if !marked {
                marked = true;
                let place = c.mem.r32(TABLE1 + slot * 4);
                if call(c, fn_804d1be0, at, n) & 0xff != 0 {
                    call(c, fn_8002ed90, this, pane_comet);
                    call3(c, fn_8002efd0, this + 0x88, this, place, 0);
                } else {
                    call(c, fn_8002ed90, this, pane_new);
                    call3(c, fn_8002efd0, this + 0x78, this, place, 0);
                }
            }
            slot += 1;
        } else if call(c, fn_80024d60, name, 0) & 0xff != 0 && (call(c, fn_804d2010, at, n) & 0xff != 0 || !data.absent.contains(&n)) {
            // the hidden star (a star that is not a normal one, the one a letter on the ship brings) is there when it is a place of this
            // game, the letter or not
            let hidden = call(c, fn_80057cd0, name, n).wrapping_sub(1);
            call(c, fn_8002ed90, this, pane_hidden);
            let place = c.mem.r32(TABLE1 + hidden * 4);
            call3(c, fn_8002efd0, this + 0x80, this, place, 0);
        }
    }
    // The Green Stars, in the places that come after the three first.
    let mut shown = 0u32;
    for i in 0..green_n {
        let n = (total as u32 - green_n) + i + 1;
        let owned = call(c, fn_80024a60, n, 0) & 0xff != 0;
        if !owned && !select_visible(c, at, &stage, &data, n, true) {
            continue;
        }
        if shown >= greens_shown {
            break;
        }
        let place = 3 + shown;
        let kind = if owned {
            owned_type
        } else {
            let pane = c.mem.r32(TABLE2 + shown * 4);
            call(c, fn_8002ed90, this, pane);
            let spot = c.mem.r32(TABLE1 + (shown * 4 + 0xc));
            call3(c, fn_8002efd0, this + shown * 8 + 0x90, this, spot, 0);
            0
        };
        call3(c, fn_8048e960, this, place, n, kind);
        shown += 1;
    }
    c.lr = lr;
}

/// Like `call` with a third argument.
fn call3(c: &mut Cpu, f: fn(&mut Cpu), r3: u32, r4: u32, r5: u32, r6: u32) -> u32 {
    c.r[5] = r5;
    c.r[6] = r6;
    call(c, f, r3, r4)
}

/// `GameDataFunction::calcTicoCoinNum`: the Comet Medals. With the medals in the multiworld, the ones it has given; the comets of the game
/// (and the counters) follow this number.
#[unsafe(no_mangle)]
pub fn hle_ap_medals(c: &mut Cpu) {
    orig_fn_804d2b60(c);
    if ENABLED.load(Ordering::Relaxed) && MEDALS_ON.load(Ordering::Relaxed) {
        c.r[3] = MEDALS.load(Ordering::Relaxed);
    }
}

/// `GameDataFunction::onGalaxyFlagTicoCoin(galaxy)`: the Comet Medal of the galaxy is saved. It is a check of the multiworld.
#[unsafe(no_mangle)]
pub fn hle_ap_medal_taken(c: &mut Cpu) {
    let (name, lr) = (c.r[3], c.lr);
    let stage = (ENABLED.load(Ordering::Relaxed) && MEDALS_ON.load(Ordering::Relaxed)).then(|| c.mem.read_cstr(name, 64));
    // The game's own medals: the first time the medal of a galaxy is saved, its comet opens (the client says so).
    let own = (stage.is_none() && ENABLED.load(Ordering::Relaxed) && COMET_SAVED_MODE.load(Ordering::Relaxed) && Mem::is_ram(name, 1)).then(|| c.mem.read_cstr(name, 64));
    let was = own.as_ref().map(|s| medal_saved(c, s));
    c.r[3] = name;
    orig_fn_804d2af0(c);
    if let (Some(stage), Some(false)) = (own, was) {
        if let Some(g) = shared().galaxies.iter().find(|g| g.internal == stage) {
            if SELECT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&stage)).is_some_and(|d| !d.comet_saved.is_empty()) {
                sb4_look::notices::push(sb4_look::notices::Kind::Info, format!("{} found their Comet Medal: {}", slot_name(), g.name));
            }
        }
    }
    if let Some(stage) = stage {
        star_taken(&stage, MEDAL_SCENARIO);
    }
    c.lr = lr;
}

/// The game gives a bronze star: only written down.
#[unsafe(no_mangle)]
pub fn hle_ap_set_bronze_star(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) {
        let (name, scenario) = (c.r[3], c.r[4] as i32);
        eprintln!("[archipelago] setBronzeStar({}, {scenario})", c.mem.read_cstr(name, 64));
    }
    orig_fn_804d2630(c);
}

/// A name from the game's data as text for the log: what is plain ASCII as it is, the rest (the flags have Japanese names, in
/// Shift-JIS) as `\xNN`, which can be turned back into the name.
fn raw_name(c: &Cpu, at: u32) -> String {
    let mut out = String::new();
    for i in 0..64 {
        let b = c.mem.r8(at + i);
        match b {
            0 => break,
            0x20..=0x7e if b != b'\\' => out.push(b as char),
            _ => out.push_str(&format!("\\x{b:02x}")),
        }
    }
    out
}

/// Written down for the work on what opens the worlds and the galaxies (nothing here changes what the game does).
static JOURNAL_SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static JOURNAL_LINES: AtomicU32 = AtomicU32::new(0);

/// One line in `archipelago.log` about a question or a change of the state of the worlds. A question is written once for each
/// answer and caller (`once`).
fn journal(text: String, once: bool) {
    if !ENABLED.load(Ordering::Relaxed) || JOURNAL_LINES.load(Ordering::Relaxed) >= 4000 {
        return;
    }
    if once && !JOURNAL_SEEN.lock().unwrap_or_else(|e| e.into_inner()).insert(text.clone()) {
        return;
    }
    JOURNAL_LINES.fetch_add(1, Ordering::Relaxed);
    if let Some(dir) = LOG_DIR.get() {
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("archipelago.log")) {
            let _ = writeln!(file, "game {text}");
        }
    }
}

/// `GameDataFunction::tryOnDimensionBigCastleGalaxyComet`: the comet of the Grandmaster Galaxy (its second star) appears once the
/// first star is taken and the Star Bits are 9999. Here the 9999 Star Bits are not asked: the rest is the game's own test.
#[unsafe(no_mangle)]
pub fn hle_ap_grandmaster_comet(c: &mut Cpu) {
    static MEM: OnceLock<u32> = OnceLock::new();
    if !ENABLED.load(Ordering::Relaxed) {
        return orig_fn_804d2c30(c);
    }
    let at = *MEM.get_or_init(|| crate::messages::scratch(&c.mem, 64));
    let (name, acc) = (at, at + 40);
    let text = b"DimensionBigCastleGalaxy\0";
    c.mem.write_bytes(name, text);
    if call(c, fn_804d2dd0, 0, 0) == 0 {
        return;
    }
    c.r[3] = name;
    fn_804d2280(c);
    let handle = c.r[3];
    c.mem.w32(acc, handle);
    if call(c, fn_804d1d70, acc, 1) == 0 {
        return;
    }
    let comet = call(c, fn_804d1b70, acc, 0);
    if call(c, fn_804d1d70, acc, comet) != 0 {
        return;
    }
    call(c, fn_804d88f0, name, 1);
}

/// `MR::getPlacedHiddenStarScenarioNo`: the scenario in which a Green (or hidden) Star chosen on the select really is placed. Only logged.
#[unsafe(no_mangle)]
pub fn hle_ap_placed_scenario(c: &mut Cpu) {
    let (stage, chosen) = (raw_name(c, c.r[3]), c.r[4]);
    orig_fn_80057cd0(c);
    journal(format!("star {chosen} of {stage} (green or hidden) is placed in the scenario {}", c.r[3] as i32), true);
}

/// `GameDataFunction::isOnGameEventFlagEnding120Stars`: when the stars of a stage are placed, the game keeps its Green Stars only after the
/// ending of the 120 stars. In a multiworld with Green Stars they are there from the start.
#[unsafe(no_mangle)]
pub fn hle_ap_ending120(c: &mut Cpu) {
    let lr = c.lr;
    orig_fn_804d2d90(c);
    if lr == 0x8035_bc0c {
        let wanted = GREEN_SELECT.load(Ordering::Relaxed);
        journal(format!("stage stars: the ending of the 120 stars is {} (Green Stars wanted: {wanted})", c.r[3] & 0xff), true);
        if wanted {
            c.r[3] = 1;
        }
    }
}

/// `MR::isPowerStarGreenInCurrentStage()`: asked right after, with the same place in the code; the stage is not yet the selected one.
#[unsafe(no_mangle)]
pub fn hle_ap_green_here(c: &mut Cpu) {
    let lr = c.lr;
    orig_fn_80024cc0(c);
    if lr == 0x8035_bc20 {
        journal(format!("stage stars: the stage is green: {}", c.r[3] & 0xff), true);
        // The Green Stars of the level are there only when a Green Star was chosen on the star select: the number chosen (not the
        // scenario it is placed in) is asked of the game's own test.
        if GREEN_SELECT.load(Ordering::Relaxed) {
            let number = call(c, fn_800564d0, 0, 0);
            let stage = call(c, fn_80056550, 0, 0);
            let green = call(c, fn_80024c80, stage, number) & 0xff != 0;
            journal(format!("stage stars: star {} chosen, a Green Star: {green}", number as i32), true);
            c.r[3] = green as u32;
        }
    }
    c.lr = lr;
}

/// `GameDataConst::isGrandStar(stage, id)`: for the return to the ship (the choice of the cutscene, the star's model and flight) a Grand
/// Star is a Power Star: it comes back like one. The last one (Bowser's Galaxy Generator: the credits) keeps its own.
#[unsafe(no_mangle)]
pub fn hle_ap_is_grand_star(c: &mut Cpu) {
    // The callers (the address after their `bl`): the choice of the cutscene, the test "the first Grand Star" (0x804d5d2c: the ship's
    // events, its music and the cutscene of the first Grand Star all ask it), and the starter of the return (init, appear, exeMove).
    const RETURN_CALLERS: [u32; 6] = [0x804b5710, 0x801453fc, 0x80145470, 0x80145558, 0x8014591c, 0x804d5d2c];
    let (stage, lr) = (c.r[3], c.lr);
    let classic = ENABLED.load(Ordering::Relaxed) && RETURN_CALLERS.contains(&lr) && c.mem.read_cstr(stage, 64) != "VsKoopaLv3Galaxy";
    orig_fn_804d2300(c);
    if classic {
        c.r[3] = 0;
    }
}

/// Set while the star's wait on the ship finds its cutscene already over.
static DEMO_OVER: AtomicBool = AtomicBool::new(false);

/// `MR::isDemoPartLastStep`: yes for the star that waits on the ship once its cutscene is over (the game asks it once it is
/// over and crashes: without it the window of the result of the stage never comes).
#[unsafe(no_mangle)]
pub fn hle_ap_demo_last_step(c: &mut Cpu) {
    if DEMO_OVER.load(Ordering::Relaxed) {
        c.r[3] = 1;
        return;
    }
    orig_fn_80020e90(c);
}

/// `StarReturnDemoStarter::tryStartStageResult` (each frame of its wait): the window of the result (the star, the medal) starts at
/// the last step of the cutscene; if the cutscene is over before that, it starts at once.
#[unsafe(no_mangle)]
pub fn hle_ap_return_result(c: &mut Cpu) {
    let this = c.r[3];
    let over = ENABLED.load(Ordering::Relaxed) && call(c, fn_80020b80, 0, 0) & 0xff == 0;
    // Started while the cutscene still runs (its last steps), the result window keeps the cutscene's camera (Mario seen from the front);
    // started once it is over, the game is back to the camera of the ship.
    let mut early = false;
    if ENABLED.load(Ordering::Relaxed) && !over {
        let name = c.mem.r32(c.r[2].wrapping_sub(0x53d4));
        let (step, total) = (call(c, fn_80021020, name, 0) as i32, call(c, fn_80020f90, name, 0) as i32);
        early = total > 3 && step >= total - 3;
    }
    DEMO_OVER.store(over || early, Ordering::Relaxed);
    c.r[3] = this;
    orig_fn_80145750(c);
    DEMO_OVER.store(false, Ordering::Relaxed);
}

/// Is this cutscene one of the stars coming back to the ship (帰還 = return, スター = star)? The name is read up to its end.
fn is_returning_demo(c: &mut Cpu, name: u32) -> bool {
    if !Mem::is_ram(name, 1) {
        return false;
    }
    let mut bytes = c.mem.read_bytes(name, 48);
    if let Some(end) = bytes.iter().position(|&b| b == 0) {
        bytes.truncate(end);
    }
    let has = |part: &[u8]| bytes.windows(part.len()).any(|w| w == part);
    has(&[0x8b, 0x41, 0x8a, 0xd2]) || has(&[0x83, 0x58, 0x83, 0x5e, 0x81, 0x5b])
}

/// `MR::getJMapInfoDemoSkip`: every cutscene of the ship can be skipped (the game only lets those that its data marks).
#[unsafe(no_mangle)]
pub fn hle_ap_demo_skippable(c: &mut Cpu) {
    orig_fn_8002d090(c);
    let original = c.r[3];
    let mut result = original;
    if ENABLED.load(Ordering::Relaxed) && call(c, fn_80056a20, 0, 0) & 0xff != 0 {
        // The return of the stars is left as the game has it (nothing of it can be skipped).
        let director = call(c, fn_80138110, 0, 0);
        let current = call(c, fn_80136230, director, 0);
        if !is_returning_demo(c, current) {
            result = 1;
        }
    }
    c.r[3] = result;
}

/// The game's test of a skip (A pressed, the cutscene seen before). On the ship the cutscenes are skipped at once, without A: the game
/// then runs the cutscene to its end in one go (what a skip does anyway, so that what the cutscene brings is kept). Not while
/// somebody speaks, so the words are still read.
#[unsafe(no_mangle)]
pub fn hle_ap_demo_skip_now(c: &mut Cpu) {
    let (this, name) = (c.r[3], c.r[4]);
    if ENABLED.load(Ordering::Relaxed) && call(c, fn_80056a20, 0, 0) & 0xff != 0 {
        if call(c, fn_80021190, 0, 0) & 0xff == 0 && call(c, fn_804d7e30, 0, 0) & 0xff == 0 {
            let director = call(c, fn_80138110, 0, 0);
            // The return of the stars to the ship (帰還) cannot be cut short: its actors go on with a cutscene that is gone. The game's own skip is kept.
            let current = call(c, fn_80136230, director, 0);
            let returning = is_returning_demo(c, current);
            journal(format!("cutscene of the ship {} ({})", raw_name(c, current), if returning { "played" } else { "skipped at once" }), true);
            if returning {
                RETURN_UNTIL.store(FRAME_NOW.load(Ordering::Relaxed) + 180, Ordering::Relaxed);
                static FRAMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                let n = FRAMES.fetch_add(1, Ordering::Relaxed);
                if n % 120 == 0 {
                    journal(format!("the return to the ship goes on: {n} frames, director {:#x}", c.mem.r32(director + 0x10)), false);
                }
            }
            if !returning && c.mem.r8(director + 0x13) == 0 {
                // no fade to black (tryFrameToBlankCinemaFrame): the cutscene just ends
                c.mem.w8(director + 0x13, 1);
                c.r[3] = 1;
                return;
            }
        }
        c.r[3] = 0;
        return;
    }
    c.r[3] = this;
    c.r[4] = name;
    orig_fn_80020690(c);
}

#[unsafe(no_mangle)]
pub fn hle_ap_j_event_flag(c: &mut Cpu) {
    let (lr, name, at) = (c.lr, raw_name(c, c.r[3]), c.r[3]);
    orig_fn_804d2d50(c);
    // The door marked L: it asks if the story is finished (when the ship loads); here it is told yes.
    let mut note = "";
    if ENABLED.load(Ordering::Relaxed) && LUIGI_DOOR.load(Ordering::Relaxed) && LUIGI_DOOR_CALLERS.contains(&lr) && c.r[3] & 0xff == 0 {
        if Mem::is_ram(at, NORMAL_ENDING_FLAG.len() as u32) && c.mem.read_bytes(at, NORMAL_ENDING_FLAG.len() as u32) == NORMAL_ENDING_FLAG {
            c.r[3] = 1;
            note = " (the door marked L is open: open_luigi_door)";
        }
    }
    if ENABLED.load(Ordering::Relaxed) && EARLY_ZOOM_OUT.load(Ordering::Relaxed) && lr == ZOOM_OUT_CALLER && c.r[3] & 0xff == 0 {
        if Mem::is_ram(at, ZOOM_OUT_FLAG.len() as u32) && c.mem.read_bytes(at, ZOOM_OUT_FLAG.len() as u32) == ZOOM_OUT_FLAG {
            c.r[3] = 1;
            note = " (the Zoom Out button is there from the first world: zoom_out)";
        }
    }
    // The presentations of the worlds (Lubba's talk, the first time in each): the flags say they were seen.
    // (The "Grand Galaxy Map first played" flag is left alone: forcing it blocked the moves between the worlds in the Zoom Out.)
    if ENABLED.load(Ordering::Relaxed) && SKIP_INTRO.load(Ordering::Relaxed) && c.r[3] & 0xff == 0 && Mem::is_ram(at, 1) {
        let len = WORLD_FIRST_FLAGS.iter().map(|f| f.len()).max().unwrap_or(0) as u32;
        let bytes = c.mem.read_bytes(at, len);
        if WORLD_FIRST_FLAGS.iter().any(|f| bytes.starts_with(f) && bytes.get(f.len()) == Some(&0)) {
            c.r[3] = 1;
            note = " (a presentation by Lubba is skipped)";
        }
    }
    journal(format!("isOnGameEventFlag{name}) = {} from {lr:08x}{note}", c.r[3] as i32), true);
}

/// Whether the key of the world is had (always, if the worlds are not opened by keys).
fn world_open(world: u32) -> bool {
    !(ENABLED.load(Ordering::Relaxed) && KEYS_MODE.load(Ordering::Relaxed)) || (1..=7).contains(&world) && WORLD_KEYS.load(Ordering::Relaxed) >> world & 1 == 1
}

/// Whether a point of the world map is shut (the map does not show it and the ship does not go there). Without the keys: a world
/// the Grand Stars have not opened. With the keys: every world is open here (the ship moves over the whole zoomed-out map, and
/// `hle_ap_world_warp` keeps the worlds without their key shut), but the portals to the world before and after are shut.
#[unsafe(no_mangle)]
pub fn hle_ap_world_locked(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) && KEYS_MODE.load(Ordering::Relaxed) {
        // The portals to the world before and after (at the sides of each world) are shut for good: the worlds are gone to by the
        // zoomed-out map. A shut point is not shown and the ship does not go there.
        let (holder, point, lr) = (c.r[3], c.r[4], c.lr);
        fn_804edc30(c);
        let part = c.r[3];
        let mut portal = false;
        if part != 0 && Mem::is_ram(part, 4) {
            c.r[3] = c.mem.r32(part);
            fn_804eccd0(c);
            portal = c.r[3] & 0xff != 0;
        }
        c.lr = lr;
        c.r[3] = portal as u32;
        let _ = (holder, point);
        return;
    }
    orig_fn_804ed7e0(c);
}

/// The portals to the world before and after (`MiniWorldWarpPoint`) are not shown with the keys: the paths that lead to them are
/// opened all the same, and it is these paths that make a portal appear.
#[unsafe(no_mangle)]
pub fn hle_ap_portal_appear(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) && KEYS_MODE.load(Ordering::Relaxed) {
        return;
    }
    orig_fn_804e75a0(c);
}

/// Whether the ship can go to a point (the pointer and the stick ask it): with the keys, never to a portal, which would send the
/// ship to the world before or after as soon as it arrives.
#[unsafe(no_mangle)]
pub fn hle_ap_point_movable(c: &mut Cpu) {
    let (holder, point, lr) = (c.r[3], c.r[4], c.lr);
    if ENABLED.load(Ordering::Relaxed) && KEYS_MODE.load(Ordering::Relaxed) && Mem::is_ram(holder + 0x14, 4) {
        let parts = c.mem.r32(holder + 0x14);
        c.r[3] = parts;
        fn_804edc30(c);
        let part = c.r[3];
        if part != 0 && Mem::is_ram(part, 4) {
            c.r[3] = c.mem.r32(part);
            fn_804eccd0(c);
            if c.r[3] & 0xff != 0 {
                c.lr = lr;
                c.r[3] = 0;
                return;
            }
        }
        c.r[3] = holder;
        c.r[4] = point;
        c.lr = lr;
    }
    orig_fn_804f2680(c);
}

/// The icon of a world on the zoomed-out map shows a padlock (the speech bubble painted by `outfit::set_padlock`) when the key of the
/// world is not had.
#[unsafe(no_mangle)]
pub fn hle_ap_world_icon(c: &mut Cpu) {
    let (this, lr) = (c.r[3], c.lr);
    orig_fn_804e6820(c);
    if ENABLED.load(Ordering::Relaxed) && KEYS_MODE.load(Ordering::Relaxed) && Mem::is_ram(this + 0x98, 8) {
        let (world, icon) = (c.mem.r32(this + 0x98), c.mem.r32(this + 0x9c));
        if icon != 0 && !world_open(world) {
            let pane = guest_name(c, "EventScore");
            c.r[3] = icon;
            c.r[4] = pane;
            fn_8002ed90(c);
            c.r[3] = icon;
            fn_8047a3b0(c);
        }
    }
    c.lr = lr;
    c.r[3] = this;
}

/// The world a point leads to, asked by the arrows and the warp of the world map: for a portal with the keys, none.
#[unsafe(no_mangle)]
pub fn hle_ap_portal_world(c: &mut Cpu) {
    let (holder, point, lr) = (c.r[3], c.r[4], c.lr);
    if ENABLED.load(Ordering::Relaxed) && KEYS_MODE.load(Ordering::Relaxed) {
        fn_804edc30(c);
        let part = c.r[3];
        if part != 0 && Mem::is_ram(part, 4) {
            c.r[3] = c.mem.r32(part);
            fn_804eccd0(c);
            if c.r[3] & 0xff != 0 {
                c.lr = lr;
                c.r[3] = u32::MAX;
                return;
            }
        }
        c.r[3] = holder;
        c.r[4] = point;
        c.lr = lr;
    }
    orig_fn_804ed240(c);
}

/// The ship is sent to a world when A or Up is pressed over its point: with the keys, a world whose key is not had refuses, with a
/// sound.
#[unsafe(no_mangle)]
pub fn hle_ap_world_warp(c: &mut Cpu) {
    let (out, lr) = (c.r[5], c.lr);
    orig_fn_804ed1c0(c);
    if c.r[3] == 1 && ENABLED.load(Ordering::Relaxed) && KEYS_MODE.load(Ordering::Relaxed) && Mem::is_ram(out, 0x18) {
        let world = c.mem.r32(out + 0x10);
        if !world_open(world) {
            if let Some(dir) = LOG_DIR.get() {
                log(dir, &format!("world {world} is shut: its key is not had (keys {:#b})", WORLD_KEYS.load(Ordering::Relaxed)));
            }
            let name = guest_name(c, "SE_SY_CAMERA_NG");
            c.r[3] = name;
            c.r[4] = u32::MAX;
            c.r[5] = u32::MAX;
            fn_8005ae40(c);
            c.r[3] = 0;
        }
    }
    c.lr = lr;
}

/// Where the HUD's `StarCounter` asks for the number (`MR::getPowerStarNum`, which branches to the function): the returns into
/// `StarCounter::appear` (twice) and the wait nerve's `execute`, and the pause menu's two counts.
const HUD_STAR_COUNTER: [u32; 5] = [0x8049_70d4, 0x8049_7140, 0x8049_7448, 0x8048_6d68, 0x8048_7108];

/// The HUD's star counter (the game's own) and the second one that counts the Green Stars: a `StarCounter` of its own, made with the
/// controller, kept under the first and following it (it comes, goes and drifts with it), so the game draws it under its pointer.
static GREEN_COUNTER: AtomicU32 = AtomicU32::new(0);
static MAIN_COUNTER: AtomicU32 = AtomicU32::new(0);
/// The Green Star count the second counter shows now.
static GREEN_SHOWN: AtomicU32 = AtomicU32::new(u32::MAX);

unsafe extern "Rust" {
    /// The init of the game's layout that holds the world map's counters.
    safe fn orig_fn_804a8db0(c: &mut Cpu);
    /// `CounterLayoutController::init(this, iter)`: the HUD's counters are made.
    safe fn orig_fn_80465780(c: &mut Cpu);
    /// `operator new(size)`.
    safe fn fn_80501850(c: &mut Cpu);
    /// `MR::createLytTexMap(ResTIMG*)`: a layout texture from a picture in memory.
    safe fn fn_8002f4a0(c: &mut Cpu);
    /// `MR::replacePaneTexture(layout, pane name, texture, index)`.
    safe fn fn_8002f640(c: &mut Cpu);
    /// `StarCounter::StarCounter(this)`.
    safe fn fn_80496f90(c: &mut Cpu);
    /// `NameObj::initWithoutIter(this)`.
    safe fn fn_80339720(c: &mut Cpu);
    /// `MR::setTextBoxNumberRecursive(actor, pane name, number)`.
    safe fn fn_8002e900(c: &mut Cpu);
    /// `LayoutActor::kill(this)`.
    safe fn fn_8047a3d0(c: &mut Cpu);
    /// `CoinCounter::CoinCounter(this, name)`.
    safe fn fn_80464220(c: &mut Cpu);
    /// `CoinCounter::forceAppear(this, stays)`.
    safe fn fn_80464460(c: &mut Cpu);
    /// `CoinCounter::disappear(this, quick)`.
    safe fn fn_804644e0(c: &mut Cpu);
    /// `CoinCounter::control(this)`.
    safe fn orig_fn_80464580(c: &mut Cpu);
    /// `MR::hidePane(actor, pane name)`.
    safe fn fn_8002edd0(c: &mut Cpu);
    /// `MR::showPane(actor, pane name)`.
    safe fn fn_8002ed50(c: &mut Cpu);
    /// `CometMedalCounter::CometMedalCounter(this)`: the layout of the Comet Medal's picture.
    safe fn fn_80464a80(c: &mut Cpu);
    /// `CometMedalCounter::disappear(this)`.
    safe fn fn_80464d00(c: &mut Cpu);
    /// `CounterLayoutAppearer::reset(this)`.
    safe fn fn_80465410(c: &mut Cpu);
    /// `LayoutActor::setNerve(this, nerve)`.
    safe fn fn_8047a420(c: &mut Cpu);
    /// `LayoutActor::appear(this)`.
    safe fn fn_8047a3b0(c: &mut Cpu);
    /// `MR::requestMovementOn(layout)`.
    safe fn fn_8004b850(c: &mut Cpu);
    /// `MR::startAnimAndSetFrameAndStop(layout, name, group)`, the frame in f1.
    safe fn fn_8002f910(c: &mut Cpu);
    /// `LayoutActor::isNerve(this, nerve)`.
    safe fn fn_8047a430(c: &mut Cpu);
    /// `MR::showLayout(layout)`.
    safe fn fn_800308c0(c: &mut Cpu);
    /// `GameSequenceFunction::isCollectTicoCoinInStage()`: the stage's Comet Medal is in hand, saved or not.
    safe fn fn_804d8180(c: &mut Cpu);
    /// `GameSequenceFunction::isCollectTicoCoinSaved()`: the stage's Comet Medal was collected before this visit.
    safe fn fn_804d81b0(c: &mut Cpu);
    /// `GameDataFunction::calcTicoCoinNum()`: the Comet Medals of the save (hooked: what the multiworld has given, with the medals in it).
    safe fn orig_fn_804d2b60(c: &mut Cpu);
    /// The same, through the hook (what the HUD's medal counter asks).
    safe fn fn_804d2b60(c: &mut Cpu);
    /// `GameDataFunction::onGalaxyFlagTicoCoin(galaxy)`.
    safe fn orig_fn_804d2af0(c: &mut Cpu);
}

/// The third counter, under the Green Star one: the game's `CoinCounter` in the shape it has on the ship and the world map, which shows the
/// Comet Medal's picture, kept up and given the number of Comet Medals.
static MEDAL_COUNTER: AtomicU32 = AtomicU32::new(0);
/// The Comet Medal's picture beside it: the game's `CometMedalCounter` layout, its picture only.
static MEDAL_ICON: AtomicU32 = AtomicU32::new(0);
/// Whether the game's HUD asks for its counters now (its Power Star counter has appeared and not gone since): what the medal counter follows.
static HUD_WANTED: AtomicU32 = AtomicU32::new(0);
/// The save's Comet Medals as the medal counter last saw them.
static SEEN_SAVED: AtomicU32 = AtomicU32::new(u32::MAX);
/// The game's HUD controller, which holds its own Comet Medal indicator (at +0x48).
static CONTROLLER: AtomicU32 = AtomicU32::new(0);

/// The name of the game's coin counter layout (`"CoinCounter"`), as its own code gives it.
const COIN_COUNTER_NAME: u32 = 0x806f_1f68;

/// Where the medal counter's layout goes: from the place of the coin counter (bottom right) to the third row on the left.
const MEDAL_COUNTER_AT: (f32, f32) = (-482.0, 224.0);

/// The picture's place (the layout's own is next to the Power Star counter's): the third row.
const MEDAL_ICON_AT: (f32, f32) = (1.0, -44.0);

/// The picture's size: the layout's 0.8, a fifth larger, as large as the Power Star's.
const MEDAL_ICON_SCALE: f32 = 0.96;

/// How far under the game's counter (in layout units, the layout's Y going up) the Green Star one is.
const GREEN_COUNTER_DROP: f32 = 46.0;

/// The Green Star counter, the Comet Medal counter and its picture, made beside the game's own Power Star counter (`MAIN_COUNTER`).
fn make_extra_counters(c: &mut Cpu) {
    GREEN_COUNTER.store(0, Ordering::Relaxed);
    GREEN_SHOWN.store(u32::MAX, Ordering::Relaxed);
    if ENABLED.load(Ordering::Relaxed) {
        let object = call(c, fn_80501850, 0x38, 0);
        if object != 0 {
            call(c, fn_80496f90, object, 0);
            call(c, fn_80339720, object, 0);
            GREEN_COUNTER.store(object, Ordering::Relaxed);
        }
    }
    MEDAL_COUNTER.store(0, Ordering::Relaxed);
    if ENABLED.load(Ordering::Relaxed) {
        let object = call(c, fn_80501850, 0x50, 0);
        if object != 0 {
            call(c, fn_80464220, object, COIN_COUNTER_NAME);
            call(c, fn_80339720, object, 0);
            // The coin counter gives the cross and the number; the picture is the Comet Medal's, from its own layout.
            medal_icon(c, object);
            // The game's coin counter slides in from and out to the right edge: this one does as the stars' do, from the left.
            let (appearer, stars) = (c.mem.r32(object + 0x38), c.mem.r32(MAIN_COUNTER.load(Ordering::Relaxed) + 0x30));
            if appearer != 0 && stars != 0 {
                let (x, y) = (c.mem.r32(stars + 0xc), c.mem.r32(stars + 0x10));
                c.mem.w32(appearer + 0xc, x);
                c.mem.w32(appearer + 0x10, y);
            }
            MEDAL_COUNTER.store(object, Ordering::Relaxed);
        }
    }
    MEDAL_ICON.store(0, Ordering::Relaxed);
    if ENABLED.load(Ordering::Relaxed) && MEDAL_COUNTER.load(Ordering::Relaxed) != 0 {
        let object = call(c, fn_80501850, 0x44, 0);
        if object != 0 {
            call(c, fn_80464a80, object, 0);
            call(c, fn_80339720, object, 0);
            // The picture that holds the medal, not the blank one.
            let name = guest_name(c, "Icon");
            c.r[3] = object;
            c.r[4] = name;
            c.r[5] = 2;
            c.f[1] = Ps::s(1.0);
            fn_8002f910(c);
            MEDAL_ICON.store(object, Ordering::Relaxed);
        }
    }
}

/// The world map's own counters (a layout of the game's with a Power Star counter of its own): the same extra counters are made for it.
#[unsafe(no_mangle)]
pub fn hle_ap_map_counter_init(c: &mut Cpu) {
    let (this, lr) = (c.r[3], c.lr);
    orig_fn_804a8db0(c);
    MAIN_COUNTER.store(c.mem.r32(this + 0x38), Ordering::Relaxed);
    CONTROLLER.store(0, Ordering::Relaxed);
    make_extra_counters(c);
    c.r[3] = this;
    c.lr = lr;
}

/// `CounterLayoutController::init`: the game makes its counters, and one more for the Green Stars.
#[unsafe(no_mangle)]
pub fn hle_ap_counter_init(c: &mut Cpu) {
    let (this, lr) = (c.r[3], c.lr);
    orig_fn_80465780(c);
    MAIN_COUNTER.store(c.mem.r32(this + 0x40), Ordering::Relaxed);
    CONTROLLER.store(this, Ordering::Relaxed);
    make_extra_counters(c);
    c.r[3] = this;
    c.lr = lr;
}

/// Writes the Green Star count in the second counter, when it is not what it shows.
fn show_green(c: &mut Cpu, counter: u32, force: bool) {
    let count = GREEN.load(Ordering::Relaxed);
    if !force && GREEN_SHOWN.load(Ordering::Relaxed) == count {
        return;
    }
    GREEN_SHOWN.store(count, Ordering::Relaxed);
    let name = guest_name(c, "Counter");
    c.r[1] -= 64;
    c.r[3] = counter;
    c.r[4] = name;
    c.r[5] = count;
    fn_8002e900(c);
    c.r[1] += 64;
}

/// `StarCounter::appear`: the HUD's star counter comes up, and so does the Green Star counter under it.
#[unsafe(no_mangle)]
pub fn hle_ap_star_counter_appear(c: &mut Cpu) {
    let (this, lr) = (c.r[3], c.lr);
    orig_fn_804970b0(c);
    let green = GREEN_COUNTER.load(Ordering::Relaxed);
    if green != 0 && this == MAIN_COUNTER.load(Ordering::Relaxed) {
        c.r[3] = green;
        c.lr = lr;
        orig_fn_804970b0(c);
        // The game's number is the Power Stars' one; it counts up when it is below what the game has: not this one.
        c.mem.w32(green + 0x2c, 0x7fff_ffff);
        show_green(c, green, true);
        let medal = MEDAL_COUNTER.load(Ordering::Relaxed);
        HUD_WANTED.store(1, Ordering::Relaxed);
        if medal != 0 && c.mem.r8(green + 0x24) == 0 {
            // Every time: from its beginning (its Appear state and animation), whatever state it was left in.
            call(c, fn_80464460, medal, 1);
            c.mem.w8(medal + 0x4c, 0);
            show_medal_icon(c);
        }
    }
    c.r[3] = this;
    c.lr = lr;
}

/// `StarCounter::disappear`: it goes away, and the Green Star one with it.
#[unsafe(no_mangle)]
pub fn hle_ap_star_counter_disappear(c: &mut Cpu) {
    let (this, lr) = (c.r[3], c.lr);
    orig_fn_804971a0(c);
    let green = GREEN_COUNTER.load(Ordering::Relaxed);
    if green != 0 && this == MAIN_COUNTER.load(Ordering::Relaxed) && c.mem.r8(green + 0x24) == 0 {
        c.r[3] = green;
        c.lr = lr;
        orig_fn_804971a0(c);
        HUD_WANTED.store(0, Ordering::Relaxed);
        let medal = MEDAL_COUNTER.load(Ordering::Relaxed);
        if medal != 0 {
            call(c, fn_804644e0, medal, 0);
            let icon = MEDAL_ICON.load(Ordering::Relaxed);
            if icon != 0 {
                call(c, fn_80464d00, icon, 0);
            }
        }
    }
    c.r[3] = this;
    c.lr = lr;
}

/// `StarCounter::control`, each frame it is alive. For the Green Star counter: it keeps under the game's, green, and shows its count.
#[unsafe(no_mangle)]
pub fn hle_ap_star_counter_control(c: &mut Cpu) {
    let (this, lr) = (c.r[3], c.lr);
    orig_fn_804971f0(c);
    let green = GREEN_COUNTER.load(Ordering::Relaxed);
    if green == 0 || this != green {
        return;
    }
    let main = MAIN_COUNTER.load(Ordering::Relaxed);
    if main != 0 && c.mem.r8(main + 0x24) != 0 {
        // The game took its counter down for good (a scene change, a cutscene): so does this one.
        c.r[3] = green;
        c.lr = lr;
        fn_8047a3d0(c);
        return;
    }
    show_green(c, green, false);
    // One row under the game's counter, whose place and scale it takes.
    place(c, green, (0.0, -GREEN_COUNTER_DROP), false);
    // The star's picture is multiplied by a green: its four corners' colours.
    let pane_name = guest_name(c, "PicStar");
    let pane = call(c, fn_80030b10, green, pane_name);
    if pane != 0 {
        for corner in 0..4 {
            for (i, v) in [20u8, 235, 120].iter().enumerate() {
                c.mem.w8(pane + 0xd8 + corner * 4 + i as u32, *v);
            }
        }
    }
    c.r[3] = this;
    c.lr = lr;
}

/// What `CometMedalCounter::forceAppear(true)` does, whatever the stage: its Appear state, and it stays.
fn show_medal_icon(c: &mut Cpu) {
    let icon = MEDAL_ICON.load(Ordering::Relaxed);
    if icon == 0 {
        return;
    }
    let (reset, nerve) = (c.mem.r32(icon + 0x30), c.r[13].wrapping_sub(0x1e9c));
    call(c, fn_80465410, reset, 0);
    call(c, fn_8047a420, icon, nerve);
    call(c, fn_8047a3b0, icon, 0);
    c.mem.w8(icon + 0x3d, 1);
    call(c, fn_8004b850, icon, 0);
}

/// Whether `object` is in the state at `r13 - back`.
fn in_nerve(c: &mut Cpu, object: u32, back: u32) -> bool {
    let nerve = c.r[13].wrapping_sub(back);
    call(c, fn_8047a430, object, nerve) & 0xff != 0
}

/// Puts a layout of the extra counters at `at`, counted from where the game has put its own Power Star counter: the layout's own place and scale carry over (the world map moves and shrinks it, a stage leaves it be).
fn place(c: &mut Cpu, actor: u32, at: (f32, f32), with_offset: bool) {
    let root = guest_name(c, "RootPane");
    let pane = call(c, fn_80030b10, actor, root);
    if pane == 0 {
        return;
    }
    let (mut tx, mut ty, mut sx, mut sy) = (0.0f32, 0.0f32, 1.0f32, 1.0f32);
    let main = MAIN_COUNTER.load(Ordering::Relaxed);
    if main != 0 && main != actor {
        let main_pane = call(c, fn_80030b10, main, root);
        if main_pane != 0 {
            let read = |c: &Cpu, o: u32| f32::from_bits(c.mem.r32(main_pane + o));
            let (x, y, w, h) = (read(c, 0x2c), read(c, 0x30), read(c, 0x44), read(c, 0x48));
            if x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() && w > 0.05 && h > 0.05 {
                (tx, ty, sx, sy) = (x, y, w, h);
            }
            static LAST: AtomicU32 = AtomicU32::new(0);
            let hash = x.to_bits() ^ y.to_bits().rotate_left(7) ^ w.to_bits().rotate_left(13) ^ h.to_bits().rotate_left(19);
            if LAST.swap(hash, Ordering::Relaxed) != hash {
            }
        }
    }
    // The offset the game gives its Power Star counter when it appears (the world map's is a few rows down): the layouts that are not its own take it too.
    if with_offset {
        let main = MAIN_COUNTER.load(Ordering::Relaxed);
        let appearer = if main != 0 { c.mem.r32(main + 0x30) } else { 0 };
        if appearer != 0 {
            let (x, y) = (f32::from_bits(c.mem.r32(appearer + 0x1c)), f32::from_bits(c.mem.r32(appearer + 0x20)));
            if x.is_finite() && y.is_finite() && x.abs() < 2000.0 && y.abs() < 2000.0 {
                // The offset counts downward, the panes' places count upward.
                tx += x;
                ty -= y;
                static LAST: AtomicU32 = AtomicU32::new(0);
                let hash = x.to_bits() ^ y.to_bits().rotate_left(11);
                if LAST.swap(hash, Ordering::Relaxed) != hash {
                }
            }
        }
    }
    c.mem.w32(pane + 0x2c, (tx + sx * at.0).to_bits());
    c.mem.w32(pane + 0x30, (ty + sy * at.1).to_bits());
    c.mem.w32(pane + 0x44, sx.to_bits());
    c.mem.w32(pane + 0x48, sy.to_bits());
}

/// Keeps the medal counter with the HUD: whatever the game does around a pause, it is up when the Power Star counter is and gone when it is.
fn follow_hud(c: &mut Cpu, medal: u32) {
    // The Green Star counter is the game's own, with its own coming and going: the medal counter does what it does. Its states: Appear 0x1a10, Wait 0x1a0c, CountUp 0x1a08, Disappear 0x1a04.
    let green = GREEN_COUNTER.load(Ordering::Relaxed);
    let wanted = green != 0 && (in_nerve(c, green, 0x1a10) || in_nerve(c, green, 0x1a0c) || in_nerve(c, green, 0x1a08));
    // It has just come back: the medal counter starts again from the beginning, whatever state it was left in.
    static WAS: AtomicU32 = AtomicU32::new(0);
    if WAS.swap(wanted as u32, Ordering::Relaxed) == 0 && wanted {
        call(c, fn_80464460, medal, 1);
        c.mem.w8(medal + 0x4c, 0);
        show_medal_icon(c);
    }
    // The coin counter: Hide 0x1eb0, Appear 0x1eac, Wait 0x1ea8, Disappear 0x1ea4.
    let up = in_nerve(c, medal, 0x1eac) || in_nerve(c, medal, 0x1ea8);
    if wanted && !up {
        call(c, fn_80464460, medal, 0);
    } else if wanted && c.mem.r8(medal + 0x26) != 0 {
        call(c, fn_800308c0, medal, 0);
    } else if !wanted && up {
        call(c, fn_804644e0, medal, 0);
    }
    let icon = MEDAL_ICON.load(Ordering::Relaxed);
    if icon != 0 && c.mem.r8(icon + 0x24) == 0 {
        // The picture: Appear 0x1e9c, Wait 0x1e98, Flash 0x1e94.
        let up = in_nerve(c, icon, 0x1e9c) || in_nerve(c, icon, 0x1e98) || in_nerve(c, icon, 0x1e94);
        if wanted && !up {
            show_medal_icon(c);
        } else if !wanted && up {
            call(c, fn_80464d00, icon, 0);
        }
    }
}

/// The game's own medal indicator, as last placed.
static OWN_INDICATOR: AtomicU32 = AtomicU32::new(0);

/// Just before a layout is drawn: the stage's medal indicator gets the logo's picture (the layout's animation sets the game's each frame, before the drawing).
pub fn draw_own_picture(c: &mut Cpu, this: u32) {
    if this != 0 && this == OWN_INDICATOR.load(Ordering::Relaxed) {
        let lr = c.lr;
        // Only once the stage's medal is touched: before, the ring stays empty as the game draws it.
        if call(c, orig_fn_804d8180, 0, 0) & 0xff != 0 {
            own_picture(c, this);
        }
        c.lr = lr;
    }
}

/// The medal of the stages is the one with the logo (as the mod made it) or the game's.
static MODEL_CUSTOM: AtomicBool = AtomicBool::new(true);
/// The texture of the medal with the logo (`MR::createLytTexMap`), made once.
static LOGO_TEXMAP: AtomicU32 = AtomicU32::new(0);

/// The stage's own medal indicator shows the medal with the Archipelago logo, not the game's: its picture pane is given that texture.
/// The counters keep the game's medal.
fn own_picture(c: &mut Cpu, own: u32) {
    if COMET_SAVED_MODE.load(Ordering::Relaxed) {
        return; // the medals are the game's own: so is the picture
    }
    let mut texture = LOGO_TEXMAP.load(Ordering::Relaxed);
    if texture == 0 {
        let Some(pixels) = crate::medal_icon::picture() else {
            return;
        };
        // A picture of the game's own kind (`ResTIMG`): a 0x20 header, then the pixels.
        // The graphics chip reads a picture from an address in steps of 32: the pixels are put on one.
        let size = 0x20 + pixels.len() as u32;
        let room = call(c, fn_80501850, size + 0x40, 0);
        if room == 0 || !Mem::is_ram(room, size + 0x40) {
            return;
        }
        let image = (room + 0x20 + 31) / 32 * 32 - 0x20;
        for off in (0..size).step_by(4) {
            c.mem.w32(image + off, 0);
        }
        c.mem.w8(image, 5); // RGB5A3
        c.mem.w8(image + 1, 1); // with alpha
        c.mem.w16(image + 2, 40);
        c.mem.w16(image + 4, 40);
        c.mem.w8(image + 0x14, 1); // linear
        c.mem.w8(image + 0x15, 1);
        c.mem.w8(image + 0x18, 1); // one level
        c.mem.w32(image + 0x1c, 0x20);
        c.mem.write_bytes(image + 0x20, pixels);
        texture = call(c, fn_8002f4a0, image, 0);
        if texture == 0 {
            return;
        }
        LOGO_TEXMAP.store(texture, Ordering::Relaxed);
        journal("medal indicator: the logo's picture is made".to_string(), false);
    }
    c.r[3] = own;
    c.r[4] = guest_name(c, "PicMedal");
    c.r[5] = texture;
    c.r[6] = 0;
    fn_8002f640(c);
}

/// The coin counter without its picture: neither the coin's nor the total's.
fn medal_icon(c: &mut Cpu, object: u32) {
    for pane in ["ShaCoin", "ShaTCoin"] {
        let name = guest_name(c, pane);
        call(c, fn_8002edd0, object, name);
    }
    // The cross stays: the layout's own shadow and picture of it.
    for pane in ["ShaX", "PicX"] {
        let name = guest_name(c, pane);
        call(c, fn_8002ed50, object, name);
    }
}

/// `CoinCounter::control`, each frame it is alive. For the Comet Medal counter: its number, its place, and its end with the game's counter.
#[unsafe(no_mangle)]
pub fn hle_ap_coin_counter_control(c: &mut Cpu) {
    let (this, lr) = (c.r[3], c.lr);
    orig_fn_80464580(c);
    let medal = MEDAL_COUNTER.load(Ordering::Relaxed);
    if medal == 0 || this != medal {
        return;
    }
    let main = MAIN_COUNTER.load(Ordering::Relaxed);
    if main != 0 && c.mem.r8(main + 0x24) != 0 {
        let icon = MEDAL_ICON.load(Ordering::Relaxed);
        for dead in [icon, medal] {
            if dead != 0 && c.mem.r8(dead + 0x24) == 0 {
                c.r[3] = dead;
                c.lr = lr;
                fn_8047a3d0(c);
            }
        }
        return;
    }
    medal_icon(c, medal);
    follow_hud(c, medal);
    let icon = MEDAL_ICON.load(Ordering::Relaxed);
    if icon != 0 && c.mem.r8(icon + 0x24) == 0 {
        place(c, icon, MEDAL_ICON_AT, true);
        // The game's own indicator (the stage's medal, empty or taken) sits where the Green Star counter is: one row under this one.
        let controller = CONTROLLER.load(Ordering::Relaxed);
        let own = if controller != 0 { c.mem.r32(controller + 0x48) } else { 0 };
        if own != 0 && own != icon && c.mem.r8(own + 0x24) == 0 {
            place(c, own, (MEDAL_ICON_AT.0 + 26.5, MEDAL_ICON_AT.1 - 42.5), true);
            OWN_INDICATOR.store(own, Ordering::Relaxed);
        }
        let medal_pane = guest_name(c, "Medal");
        let pane = call(c, fn_80030b10, icon, medal_pane);
        if pane != 0 {
            c.mem.w32(pane + 0x44, MEDAL_ICON_SCALE.to_bits());
            c.mem.w32(pane + 0x48, MEDAL_ICON_SCALE.to_bits());
        }
    }
    // The save's medals, and the one taken in this stage that the game has not put in the save yet.
    let saved = call(c, fn_804d2b60, 0, 0);
    let in_stage = call(c, fn_804d8180, 0, 0) & 0xff != 0;
    let before = call(c, fn_804d81b0, 0, 0) & 0xff != 0;
    static PENDING: AtomicU32 = AtomicU32::new(0);
    static SEEN: AtomicU32 = AtomicU32::new(u32::MAX);
    let seen = saved | (in_stage as u32) << 16 | (before as u32) << 17;
    let old = SEEN.swap(seen, Ordering::Relaxed);
    if old != seen {
        journal(
            format!("medal counter: save {saved} (multiworld {}), in stage {in_stage}, touched {before}", MEDALS.load(Ordering::Relaxed)),
            false,
        );
        let last = SEEN_SAVED.swap(saved, Ordering::Relaxed);
        // The medal has just been taken: it was not in hand a moment ago, and the save has not changed with it.
        let taken = old != u32::MAX && old >> 16 & 1 == 0 && in_stage;
        if last != saved || !in_stage {
            // The game has saved (or left the stage): what was waiting is in the count now, or gone.
            PENDING.store(0, Ordering::Relaxed);
        }
        if taken && last == saved {
            PENDING.store(1, Ordering::Relaxed);
        }
    }
    // The medals the multiworld gave are the count: a medal touched is not one more until its own item comes.
    let count = saved;
    let counter = guest_name(c, "Counter");
    c.r[1] -= 64;
    c.r[3] = medal;
    c.r[4] = counter;
    c.r[5] = count;
    fn_8002e900(c);
    c.r[1] += 64;
    place(c, medal, MEDAL_COUNTER_AT, true);
    c.r[3] = this;
    c.lr = lr;
}

unsafe extern "Rust" {
    /// `PauseMenu::appear`.
    safe fn orig_fn_80487070(c: &mut Cpu);
    /// `MR::getPane(actor, name)`.
    safe fn fn_80030b10(c: &mut Cpu);
    /// `MR::isStageNoPauseMenuStars`.
    safe fn fn_80056610(c: &mut Cpu);
    /// `MR::setTextBoxArgNumberRecursive(actor, pane name, number, index)`.
    safe fn fn_8002ea60(c: &mut Cpu);
    /// `nw4r::lyt::TextBox::AllocStringBuffer(text box, units)`.
    safe fn fn_805aa710(c: &mut Cpu);
}

/// A message tag of the game's text boxes, as the message files hold them (16-bit big-endian units): the escape, the group, the type, the
/// size of what follows and the parameters.
fn message_tag(out: &mut Vec<u8>, group: u16, kind: u16, params: &[u8]) {
    for unit in [0x000e, group, kind, params.len() as u16] {
        out.extend_from_slice(&unit.to_be_bytes());
    }
    out.extend_from_slice(params);
}

/// `PauseMenu::appear`: the menu comes up with its counters. The Power Star row's text becomes two lines, the Power Stars and, under
/// them, the Green Stars (the game's own picture of the star, tinted green, the same cross and the same gold digits), so the game
/// draws both with its own layout (under its pointer, fading with the menu). Where the game shows no star row, nothing changes.
#[unsafe(no_mangle)]
pub fn hle_ap_pause_appear(c: &mut Cpu) {
    let (this, lr) = (c.r[3], c.lr);
    let no_stars = call(c, fn_80056610, 0, 0) & 0xff != 0;
    c.r[3] = this;
    c.lr = lr;
    orig_fn_80487070(c);
    if no_stars || !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    // No unit of the string may be zero (the game reads it up to the first one): the numbers' tags carry placeholders, with a different
    // marker each in the tag's second parameter, and the game's own call then writes each value where its marker is.
    const POWER: u32 = 0x0101_0101;
    const GREEN_MARK: u32 = 0x0202_0202;
    let number = |mark: u32| [POWER.to_be_bytes(), mark.to_be_bytes()].concat();
    let mut message = Vec::new();
    message_tag(&mut message, 3, 7, &7u16.to_be_bytes());
    message_tag(&mut message, 3, 0x10, &0x10u16.to_be_bytes());
    message_tag(&mut message, 6, 2, &number(POWER));
    message.extend_from_slice(&0x000au16.to_be_bytes());
    message_tag(&mut message, 3, 0x1f, &0x1fu16.to_be_bytes());
    message_tag(&mut message, 3, 0x10, &0x10u16.to_be_bytes());
    message_tag(&mut message, 6, 2, &number(GREEN_MARK));
    message.extend_from_slice(&[0, 0]);
    let room = guest_name(c, &"\u{1}green-pause-row".repeat(8));
    c.mem.write_bytes(room, &message);
    let sha = guest_name(c, "ShaStar");
    // The text boxes keep the room of the game's own message (19 units, the length of "PauseMenu_Star"): anything longer is cut. They
    // are given a bigger one first.
    for pane_name in ["ShaStar", "TxtStar"] {
        let name = guest_name(c, pane_name);
        let pane = call(c, fn_80030b10, this, name);
        if pane != 0 {
            call(c, fn_805aa710, pane, 64);
        }
    }
    c.r[1] -= 128;
    c.r[3] = this;
    c.r[4] = sha;
    c.r[5] = room;
    fn_8002e920(c);
    for (count, mark) in [(STARS.load(Ordering::Relaxed), POWER), (GREEN.load(Ordering::Relaxed), GREEN_MARK)] {
        c.r[3] = this;
        c.r[4] = sha;
        c.r[5] = count;
        c.r[6] = mark;
        fn_8002ea60(c);
    }
    // The two lines are centred on the pane: it goes to the middle of the two rows.
    let pane = call(c, fn_80030b10, this, sha);
    if pane != 0 {
        c.mem.w32(pane + 0x30, (-110.5f32).to_bits());
    }
    c.r[1] += 128;
    c.r[3] = this;
    c.lr = lr;
}

/// The number of stars of every kind: what the multiworld has given.
#[unsafe(no_mangle)]
pub fn hle_ap_calc_stars(c: &mut Cpu) {
    let lr = c.lr;
    orig_fn_804dd550(c);
    counter(c, 0, "GameDataAllGalaxyStorage::calcCurrentPowerStarNum", lr, STARS.load(Ordering::Relaxed) + GREEN.load(Ordering::Relaxed));
}

/// The number of normal stars (not the green ones): what the multiworld has given.
#[unsafe(no_mangle)]
pub fn hle_ap_calc_normal(c: &mut Cpu) {
    let lr = c.lr;
    orig_fn_804dd5c0(c);
    counter(c, 1, "GameDataAllGalaxyStorage::calcNormalPowerStarNum", lr, STARS.load(Ordering::Relaxed));
}

/// The frame of the main loop, and the frame until which the counters are the game's own (the return of the stars to the ship).
static FRAME_NOW: AtomicU32 = AtomicU32::new(0);
static RETURN_UNTIL: AtomicU32 = AtomicU32::new(0);

/// The same count, asked through `GameDataFunction` (what the menus and the HUD call).
#[unsafe(no_mangle)]
pub fn hle_ap_calc_stars_top(c: &mut Cpu) {
    let lr = c.lr;
    orig_fn_804d26e0(c);
    // The HUD's own star counter counts the Power Stars alone: the Green Stars have a counter of their own under it.
    let count = if HUD_STAR_COUNTER.contains(&lr) { STARS.load(Ordering::Relaxed) } else { STARS.load(Ordering::Relaxed) + GREEN.load(Ordering::Relaxed) };
    counter(c, 2, "GameDataFunction::calcCurrentPowerStarNum", lr, count);
}

/// The same count, asked of the file.
#[unsafe(no_mangle)]
pub fn hle_ap_user_stars(c: &mut Cpu) {
    let lr = c.lr;
    orig_fn_804df080(c);
    counter(c, 3, "UserFile::getPowerStarNum", lr, STARS.load(Ordering::Relaxed) + GREEN.load(Ordering::Relaxed));
}

/// The normal stars, asked of the file.
#[unsafe(no_mangle)]
pub fn hle_ap_user_normal(c: &mut Cpu) {
    let lr = c.lr;
    orig_fn_804df090(c);
    counter(c, 4, "UserFile::calcNormalPowerStarNum", lr, STARS.load(Ordering::Relaxed));
}

/// Gives the game the multiworld's count in place of its own, except to the callers `count_skip` names, and writes down (in
/// `archipelago.log`) each function with each caller the first time it is asked, and every time the answer changes: this shows
/// which of them the game really uses, and who asks.
fn counter(c: &mut Cpu, which: usize, what: &str, lr: u32, count: u32) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let skipped = COUNT_SKIP.get().is_some_and(|list| list.contains(&lr));
    // While the stars come back to the ship (and three seconds after) the counters are the game's own, as in the plain game.
    let returning = FRAME_NOW.load(Ordering::Relaxed) < RETURN_UNTIL.load(Ordering::Relaxed);
    let counting = COUNTING.load(Ordering::Relaxed) && COUNT_STARS.load(Ordering::Relaxed) && !skipped;
    // While the stars come back to the ship the HUD's counter counts up from the game's own number, as in the plain game; every other
    // asker (what opens the worlds and the galaxies) never gets more than the multiworld gave.
    let (saved, mut answer) = (
        c.r[3],
        if !counting {
            c.r[3]
        } else if returning {
            if HUD_STAR_COUNTER.contains(&lr) { c.r[3] } else { c.r[3].min(count) }
        } else {
            count
        },
    );
    // The choice of the scene after the file select sends a save with no star to the first galaxy, and the others to the ship: a
    // new save that skipped the opening (`skip_intro`) is told it has one star there, and only there.
    if lr == AFTER_FILE_SELECT_ASKS_STARS && SKIP_INTRO.load(Ordering::Relaxed) && answer == 0 {
        answer = 1;
    }
    // The ship of a save that skipped the opening is not the ship of a first visit.
    if SHIP_ASKS_STARS.contains(&lr) && SKIP_INTRO.load(Ordering::Relaxed) && answer < SHIP_MINIMUM_STARS {
        answer = SHIP_MINIMUM_STARS;
    }
    if lr == PAUSE_MENU_ASKS_STARS && SKIP_INTRO.load(Ordering::Relaxed) && answer < 1 {
        answer = 1;
    }
    let set = COUNT_SET.get().and_then(|list| list.iter().find(|(addr, _)| *addr == lr)).map(|(_, number)| *number);
    if let Some(number) = set {
        answer = number;
    }
    let hits = COUNTER_HITS[which].fetch_add(1, Ordering::Relaxed);
    // What each caller was answered last: the log says it when it changes (not when two callers alternate).
    let last = SEEN_CALLERS.lock().unwrap_or_else(|e| e.into_inner()).insert((which, lr), answer);
    let (new_caller, changed) = (last.is_none(), last.is_some_and(|before| before != answer));
    COUNTER_LAST[which].store(answer, Ordering::Relaxed);
    if (new_caller || changed) && hits < 200_000 {
        if let Some(dir) = LOG_DIR.get() {
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("archipelago.log")) {
                let _ = writeln!(
                    file,
                    "counter {what} from {lr:08x}: the save says {saved}, the multiworld {count}, answered {answer}{}",
                    if set.is_some() { " (number set by count_set)" } else if skipped { " (caller skipped)" } else if !counting { " (not counting)" } else if returning { " (stars coming back to the ship)" } else { "" }
                );
            }
        }
    }
    c.r[3] = answer;
}

fn star_taken(stage: &str, scenario: i64) {
    let mut guard = lock();
    let Some(rt) = guard.as_mut() else { return };
    let shared = shared();
    let Some(id) = shared.location_id(stage, scenario) else {
        if rt.unknown_logged.insert((stage.to_string(), scenario)) {
            log(&rt.dir, &format!("a star of {stage}, scenario {scenario}, is not a location of this world (not sent)"));
        }
        return;
    };
    if rt.checked.insert(id) {
        log(&rt.dir, &format!("star taken: {stage} scenario {scenario} (location {id})"));
        rt.client.locations(&[id]);
    }
    if rt.green_ids.contains(&id) {
        let taken = rt.checked.iter().filter(|i| rt.green_ids.contains(i)).count() as u32;
        GREEN_TAKEN.store(taken, Ordering::Relaxed);
        let total = GREEN_GOAL.load(Ordering::Relaxed);
        if total > 0 && taken >= total && !rt.goal_sent {
            rt.goal_sent = true;
            log(&rt.dir, "the last Green Star is taken: the goal is sent");
            rt.client.goal();
        }
    }
    if !rt.goal_sent && !rt.goal.0.is_empty() && stage == rt.goal.0 && scenario == rt.goal.1 {
        rt.goal_sent = true;
        log(&rt.dir, "the goal star is taken: the goal is sent");
        rt.client.goal();
    }
}

impl Runtime {
    /// Makes the tracker page again when what it shows changed: the stars, the items received, the locations checked.
    fn refresh_tracker(&mut self) {
        for note in sb4_look::tracker::take_trace() {
            if let Some(dir) = LOG_DIR.get() {
                log(dir, &note);
            }
        }
        let Some(slot_data) = self.slot_data.as_ref() else { return };
        let sig = (self.received.len(), self.checked.len(), STARS.load(Ordering::Relaxed), GREEN.load(Ordering::Relaxed));
        if sig == self.tracker_sig {
            return;
        }
        self.tracker_sig = sig;
        let shared = shared();
        let items: std::collections::HashSet<String> = self.received.iter().filter_map(|i| shared.item_name(i.item).map(str::to_string)).collect();
        let checked: std::collections::HashSet<i64> = self.checked.iter().copied().collect();
        let locked: Vec<String> = slot_data.get("unlock_transformations").and_then(|g| g.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let have = sb4_archipelago::tracker::Have { stars: sig.2, green: sig.3, medals: MEDALS.load(Ordering::Relaxed), items: &items, checked: &checked };
        let view = sb4_archipelago::tracker::view(slot_data, &locked, &have);
        use sb4_archipelago::tracker::StarState;
        use sb4_look::tracker as t;
        let worlds = view
            .worlds
            .into_iter()
            .map(|w| t::World {
                name: w.name,
                open: w.open,
                needs: w.needs,
                galaxies: w
                    .galaxies
                    .into_iter()
                    .map(|g| t::Galaxy {
                        name: g.name,
                        stars: g.stars.into_iter().map(|s| t::Star { needs: s.needs, green: s.green, medal: s.medal, mark: match s.state { StarState::Done => t::Mark::Done, StarState::Doable => t::Mark::Doable, StarState::Locked => t::Mark::Locked } }).collect(),
                    })
                    .collect(),
            })
            .collect();
        t::set(Some(t::Data { stars: view.stars, green: view.green, done: view.done, total: view.total, items: view.items, worlds }));
    }

    /// The Luma Shop: takes the purchase the board asked for, and makes the board's data again when something changed (the Star Bits, the
    /// shelves sold, what they hold). Called with Mario in a stage.
    fn shop_tick(&mut self, c: &mut Cpu) {
        if self.shop_prices.is_empty() {
            return;
        }
        let wallet = call(c, fn_80023960, 0, 0);
        if let Some(index) = sb4_look::shop::take_purchase() {
            let id = SHOP_BASE + index as i64 + 1;
            let price = self.shop_prices.get(index).copied().unwrap_or(u32::MAX);
            self.shop_message = if index >= self.shop_prices.len() || self.checked.contains(&id) {
                "Already sold.".into()
            } else if wallet < price {
                format!("Not enough Star Bits ({price} needed).")
            } else {
                call(c, fn_800239c0, price.wrapping_neg(), 0);
                self.checked.insert(id);
                self.client.locations(&[id]);
                let what = self.shop_held.iter().find(|h| h.location == id).map_or_else(|| format!("shelf {}", index + 1), |h| h.item.clone());
                log(&self.dir, &format!("shop: bought shelf {} ({what}) for {price} Star Bits", index + 1));
                format!("Bought {what}!")
            };
            self.shop_sig = (u32::MAX, 0, 0);
        }
        // The first time the shop is opened: what is for the other players becomes hints for them (once for this multiworld).
        if sb4_look::shop::is_open() && !self.slot.shop_hinted && self.shop_held.len() >= self.shop_prices.len() {
            let ids: Vec<i64> = self.shop_held.iter().filter(|h| !h.mine && !self.checked.contains(&h.location)).map(|h| h.location).collect();
            self.client.hint(&ids);
            log(&self.dir, &format!("shop: opened for the first time, {} of the {} items are hinted to the players they are for", ids.len(), self.shop_held.len()));
            self.slot.shop_hinted = true;
            self.persist();
        }
        let wallet = call(c, fn_80023960, 0, 0);
        let sig = (wallet, self.checked.len(), self.shop_held.len());
        if sig == self.shop_sig {
            return;
        }
        self.shop_sig = sig;
        let shelves = self
            .shop_prices
            .iter()
            .enumerate()
            .map(|(i, price)| {
                let id = SHOP_BASE + i as i64 + 1;
                let held = self.shop_held.iter().find(|h| h.location == id);
                sb4_look::shop::Shelf {
                    item: held.map(|h| h.item.clone()).unwrap_or_default(),
                    owner: held.map(|h| h.player_name.clone()).unwrap_or_default(),
                    game: held.map(|h| h.game.clone()).unwrap_or_default(),
                    flags: held.map_or(0, |h| h.flags),
                    mine: held.is_some_and(|h| h.mine),
                    price: *price,
                    sold: self.checked.contains(&id),
                    unknown: held.is_none(),
                }
            })
            .collect();
        sb4_look::shop::set(Some(sb4_look::shop::Data { shelves, wallet, message: self.shop_message.clone() }));
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Status(text) => log(&self.dir, &text),
            Event::Disconnected(why) => log(&self.dir, &format!("disconnected: {why}")),
            Event::Refused(errors) => log(&self.dir, &format!("the server refused the slot: {} (check archipelago.toml: server, slot name, password)", errors.join(", "))),
            Event::Connected { slot, checked, slot_data, players, .. } => {
                let seed = slot_data.get("seed").and_then(|s| s.as_str()).unwrap_or("?");
                let key = state::key(seed, &self.slot_name);
                self.slot = self.saved.slot(&key);
                STARS.store(self.slot.stars, Ordering::Relaxed);
                GREEN.store(self.slot.green, Ordering::Relaxed);
                let medals_on = slot_data.get("comet_medals").and_then(|v| v.as_bool()).unwrap_or(false);
                self.slot.medals = medals_on.then(|| self.slot.medals.unwrap_or(0));
                MEDALS_ON.store(medals_on, Ordering::Relaxed);
                MEDALS.store(self.slot.medals.unwrap_or(0), Ordering::Relaxed);
                COUNTING.store(true, Ordering::Relaxed);
                self.key = Some(key);
                self.received.clear();
                self.items_seen = false;
                self.slot_data = Some(slot_data.clone());
                self.tracker_sig = (usize::MAX, 0, 0, 0);
                self.scenarios = slot_data
                    .get("scenarios")
                    .and_then(|s| s.as_object())
                    .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_i64()?))).collect())
                    .unwrap_or_default();
                let ids = |key: &str| -> Vec<i64> { slot_data.get(key).and_then(|g| g.as_array()).map(|a| a.iter().filter_map(|v| v.as_i64()).collect()).unwrap_or_default() };
                set_select(&slot_data);
                self.green_ids = ids("green_locations").into_iter().collect();
                let green_goal = slot_data.get("goal_green_total").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                GREEN_GOAL.store(green_goal, Ordering::Relaxed);
                GREEN_TAKEN.store(checked.iter().filter(|id| self.green_ids.contains(id)).count() as u32, Ordering::Relaxed);
                // With the Green Stars alone the Power Stars count as taken: they are put into the save, as stars of others are.
                if let Some(done) = slot_data.get("stars_done").and_then(|d| d.as_object()) {
                    let shared = shared();
                    for (stage, list) in done {
                        for n in list.as_array().into_iter().flatten().filter_map(|n| n.as_i64()) {
                            if let Some(id) = shared.location_id(stage, n) {
                                if !self.to_apply.contains(&id) {
                                    self.to_apply.push(id);
                                }
                            }
                        }
                    }
                }
                if let (Some(stage), Some(scenario)) = (slot_data.get("goal_stage").and_then(|s| s.as_str()), slot_data.get("goal_scenario").and_then(|s| s.as_i64())) {
                    self.goal = (stage.to_string(), scenario);
                    *GOAL_STAGE.lock().unwrap_or_else(|e| e.into_inner()) = Some(stage.to_string());
                    let entry = slot_data.pointer(&format!("/tracker/galaxies/{stage}"));
                    let number = |key: &str| entry.and_then(|e| e.get(key)).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    *GOAL_NEED.lock().unwrap_or_else(|e| e.into_inner()) = entry.map(|_| (number("gate"), number("green")));
                }
                self.scan_pending = !self.scenarios.is_empty();
                if let Some(slots) = slot_data.get("galaxy_slots").and_then(|s| s.as_object()) {
                    self.slot.galaxies = slots.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
                    set_galaxy_slots(&self.slot.galaxies);
                    let moved = self.slot.galaxies.iter().filter(|(a, b)| a != b).count();
                    log(&self.dir, &format!("galaxies: {moved} of {} are not in their own place", self.slot.galaxies.len()));
                    self.persist();
                }
                let strings = |name: &str| -> std::collections::BTreeMap<String, String> {
                    slot_data.get(name).and_then(|s| s.as_object()).map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()).unwrap_or_default()
                };
                self.slot.music = strings("music");
                self.slot.skies = strings("skies");
                set_music(&self.slot.music);
                set_skies(&self.slot.skies);
                for (who, name) in [("mario", "mario_color"), ("luigi", "luigi_color")] {
                    if let Some(color) = slot_data.get(name).and_then(|c| c.as_str()) {
                        self.slot.colors.insert(who.to_string(), color.to_string());
                    }
                }
                set_colors(&self.slot.colors);
                START_WORLD.store(slot_data.get("starting_world").and_then(|w| w.as_u64()).unwrap_or(0) as u32, Ordering::Relaxed);
                self.slot.keys_mode = slot_data.get("world_unlock").and_then(|w| w.as_str()) == Some("keys");
                if !KEYS_TEST.load(Ordering::Relaxed) {
                    KEYS_MODE.store(self.slot.keys_mode, Ordering::Relaxed);
                    crate::outfit::set_padlock(self.slot.keys_mode);
                }
                log(&self.dir, &format!("worlds are opened by {}", if self.slot.keys_mode { "keys" } else { "stars" }));
                self.slot.gates = slot_data.get("star_gates").and_then(|g| g.as_array()).map(|a| a.iter().filter_map(|v| v.as_u64().map(|n| n as u32)).collect()).unwrap_or_default();
                set_gates(&self.slot.gates);
                let locked_forms: Vec<String> = slot_data.get("unlock_transformations").and_then(|g| g.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
                self.slot.forms_locked = forms_mask(&locked_forms);
                if !FORMS_TEST.load(Ordering::Relaxed) {
                    FORMS_LOCKED.store(self.slot.forms_locked, Ordering::Relaxed);
                }
                log(&self.dir, &format!("forms that need their item: {:?}", FORM_ITEMS.iter().enumerate().filter(|(i, _)| self.slot.forms_locked >> i & 1 == 1).map(|(_, f)| *f).collect::<Vec<_>>()));
                self.slot.lumas = slot_data.get("hungry_lumas").and_then(|g| g.as_array()).map(|a| a.iter().filter_map(|v| v.as_u64().map(|n| n as u32)).collect()).unwrap_or_default();
                set_lumas(&self.slot.lumas);
                log(&self.dir, &format!("Hungry Lumas ask {:?} Star Bits", if self.slot.lumas.is_empty() { LUMAS_VANILLA.to_vec() } else { self.slot.lumas.clone() }));
                log(&self.dir, &format!("star barriers ask {:?}", if self.slot.gates.is_empty() { GATES_VANILLA.to_vec() } else { self.slot.gates.clone() }));
                log(&self.dir, &format!("outfit colours: Mario {}, Luigi {}", self.slot.colors.get("mario").map_or("default", |c| c.as_str()), self.slot.colors.get("luigi").map_or("default", |c| c.as_str())));
                log(&self.dir, &format!("music: {} pieces move, skies: {} move", self.slot.music.iter().filter(|(a, b)| a != b).count(), self.slot.skies.iter().filter(|(a, b)| a != b).count()));
                self.persist();
                self.shop_prices = slot_data.get("shop_prices").and_then(|g| g.as_array()).map(|a| a.iter().filter_map(|v| v.as_u64().map(|n| n as u32)).collect()).unwrap_or_default();
                crate::debug_ship::SHOP.store(!self.shop_prices.is_empty(), Ordering::Relaxed);
                self.shop_held.clear();
                self.shop_sig = (u32::MAX, 0, 0);
                if !self.shop_prices.is_empty() {
                    let ids: Vec<i64> = (1..=self.shop_prices.len() as i64).map(|n| SHOP_BASE + n).collect();
                    self.client.scout(&ids);
                    log(&self.dir, &format!("shop: {} shelves, prices {:?}", self.shop_prices.len(), self.shop_prices));
                }
                for id in &checked {
                    self.checked.insert(*id);
                    self.to_apply.push(*id);
                }
                sb4_look::notices::push(sb4_look::notices::Kind::Info, format!("Connected to Archipelago as {}", self.slot_name));
                log(&self.dir, &format!("connected as slot {slot} ({} players), {} locations already checked, goal star {} #{}, seed {seed}", players.len(), checked.len(), self.goal.0, self.goal.1));
            }
            Event::Items { start, items } => {
                // What the server's console gave since the last list (its items have no location): a notice, not at the first list.
                let known = self.received.len();
                if self.items_seen {
                    for (i, item) in items.iter().enumerate().filter(|(i, item)| start + i >= known && item.location == -1) {
                        let _ = i;
                        let name = shared().item_name(item.item).map(str::to_string).unwrap_or_else(|| format!("item {}", item.item));
                        log(&self.dir, &format!("[cheat console] {name}"));
                        sb4_look::notices::push_item(sb4_look::notices::Kind::Cheat, format!("Received {name}"), name);
                    }
                }
                self.items_seen = true;
                self.received.truncate(start);
                self.received.extend(items);
                let shared = shared();
                let count = |name: &str| shared.item_id(name).map_or(0, |id| self.received.iter().filter(|i| i.item == id).count() as u32);
                let (stars, green) = (count("Power Star"), count("Green Star"));
                STARS.store(stars, Ordering::Relaxed);
                GREEN.store(green, Ordering::Relaxed);
                if MEDALS_ON.load(Ordering::Relaxed) {
                    let owned: Vec<String> = shared.galaxies.iter().filter(|g| count(&format!("Comet Medal: {}", g.name)) > 0).map(|g| g.internal.clone()).collect();
                    let medals = owned.len() as u32;
                    if let Ok(mut m) = MEDAL_OWNED.lock() {
                        *m = owned;
                    }
                    MEDALS.store(medals, Ordering::Relaxed);
                    self.slot.medals = Some(medals);
                }
                self.slot.stars = stars;
                self.slot.green = green;
                let keys = KEY_ITEMS.iter().filter(|(_, name)| count(name) > 0).fold(0u32, |mask, (world, _)| mask | 1 << world);
                self.slot.keys = keys;
                if !KEYS_TEST.load(Ordering::Relaxed) {
                    WORLD_KEYS.store(keys, Ordering::Relaxed);
                }
                let forms = FORM_ITEMS.iter().enumerate().filter(|(_, name)| count(name) > 0).fold(0u32, |mask, (i, _)| mask | 1 << i);
                self.slot.forms = forms;
                if !FORMS_TEST.load(Ordering::Relaxed) {
                    FORMS_HAVE.store(forms, Ordering::Relaxed);
                }
                log(&self.dir, &format!("items: {} received, {stars} Power Stars and {green} Green Stars, keys of worlds {:?}", self.received.len(), KEY_ITEMS.iter().filter(|(w, _)| keys >> w & 1 == 1).map(|(w, _)| *w).collect::<Vec<_>>()));
                self.persist();
            }
            Event::Scouted(held) => {
                log(&self.dir, &format!("shop: the server told what {} shelves hold", held.len()));
                // (the answer to the hints holds only some of the shelves: they are put among the ones known)
                for h in held {
                    match self.shop_held.iter_mut().find(|k| k.location == h.location) {
                        Some(k) => *k = h,
                        None => self.shop_held.push(h),
                    }
                }
                self.shop_sig = (u32::MAX, 0, 0);
            }
            Event::Checked(ids) => {
                for id in ids {
                    if self.checked.insert(id) {
                        self.to_apply.push(id);
                    }
                }
            }
            Event::Feed { sent, item, other, location } => {
                let text = if other.is_empty() { item.clone() } else { format!("{item} ({other})") };
                log(&self.dir, &format!("[{}] {text} at {location}", if sent { "sent" } else { "received" }));
                // Who it goes to or comes from; what is found here for here is said too.
                if sent {
                    sb4_look::notices::push(sb4_look::notices::Kind::Sent, format!("You sent {item} to {other}"));
                } else if !other.is_empty() {
                    sb4_look::notices::push_item(sb4_look::notices::Kind::Received, format!("{other} sent you {item}"), item);
                } else {
                    sb4_look::notices::push_item(sb4_look::notices::Kind::Received, format!("You found {item}"), item);
                }
            }
            Event::Print { kind, text, mine } => {
                if mine || kind == "Chat" || kind == "ServerChat" {
                    log(&self.dir, &format!("[{}] {text}", if kind.is_empty() { "info" } else { &kind }));
                }
            }
        }
    }

    fn persist(&mut self) {
        let Some(key) = self.key.clone() else { return };
        self.saved.set(&key, &self.slot);
        if let Err(e) = self.saved.save(&self.dir.join("archipelago-state.json")) {
            eprintln!("[archipelago] archipelago-state.json cannot be written: {e}");
        }
    }
}

/// The pause menu of a galaxy has a button back to the ship, except in the first galaxy of the game (the player came from the
/// castle: there is no ship yet). A new save here starts on the ship, so the button is always there in a galaxy.
#[unsafe(no_mangle)]
pub fn hle_ap_pause_back_invalid(c: &mut Cpu) {
    orig_fn_80486bd0(c);
    if ENABLED.load(Ordering::Relaxed) && SKIP_INTRO.load(Ordering::Relaxed) && c.r[3] & 0xff != 0 {
        let answer = c.r[3];
        let saved = c.r[1];
        c.r[1] -= 128;
        let on_ship_or_map = call(c, fn_80056af0, 0, 0) & 0xff != 0;
        c.r[1] = saved;
        c.r[3] = if on_ship_or_map { answer } else { 0 };
    }
}

/// The model of the dome that stands for a galaxy on the world map, without its `Mini` (`ObjectData/Mini….arc`): the galaxies of
/// Bowser and of Bowser Jr. share two models.
fn dome_base(galaxy: &str) -> String {
    match galaxy {
        "VsKoopaJrLv1Galaxy" | "KoopaJrLv2Galaxy" | "VsKoopaJrLv3Galaxy" => "KoopaJrCastleGalaxy".to_string(),
        "VsKoopaLv1Galaxy" | "VsKoopaGravityGalaxy" => "KoopaCastleGalaxy".to_string(),
        other => other.to_string(),
    }
}

/// The dome models seen so far on the world map (galaxy of the place -> model, with its `Mini`).
static MAP_MODELS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

/// The holder of the archive `<model>.arc` if the game has it loaded, or 0.
fn archive_loaded(c: &mut Cpu, model: &str) -> u32 {
    let saved = c.r[1];
    c.r[1] -= 192;
    let manager = c.mem.r32(0x807d_0d98);
    let at = stage_name(c, &format!("{model}.arc"));
    let found = if manager != 0 { call(c, fn_804caf50, manager, at) } else { 0 };
    c.r[1] = saved;
    found
}

/// Loads the archive of a model that is not loaded (the dome of a galaxy of another world: the map only loads the ones of its world).
/// Returns the holder of the archive, or 0 if it did not work.
fn load_model_archive(c: &mut Cpu, model: &str) -> u32 {
    let saved = c.r[1];
    c.r[1] -= 256;
    // The path the game builds for an object's archive (`/ObjectData/<name>.arc`). The game's loader stops the game when a file is
    // missing, so the file is looked for first (as the game does for its own models).
    let path = c.r[1] + 128;
    let path_text = format!("/ObjectData/{model}.arc");
    c.mem.write_bytes(path, path_text.as_bytes());
    c.mem.w8(path + path_text.len() as u32, 0);
    let exists_a = call(c, fn_80025520, path, 1) & 0xff != 0;
    let exists_b = call(c, fn_80025520, path, 0) & 0xff != 0;
    let exists = exists_a && exists_b;
    if let Some(dir) = LOG_DIR.get() {
        log(dir, &format!("model {model}: archive {path_text} {} (as the game looks: {exists_a}, as the loader looks: {exists_b})", if exists { "exists" } else { "is missing, not loaded" }));
    }
    if !exists {
        c.r[1] = saved;
        return 0;
    }
    let heap_none = 0;
    call(c, fn_80025af0, path, heap_none);
    call(c, fn_80025b90, path, 0);
    let mut found = archive_loaded(c, model);
    let mut how = "mounted";
    if found == 0 {
        let with_ext = stage_name(c, &format!("{model}.arc"));
        call(c, fn_8004be40, with_ext, 0);
        found = archive_loaded(c, model);
        how = "mounted and made a holder";
    }
    c.r[1] = saved;
    if let Some(dir) = LOG_DIR.get() {
        log(dir, &format!("model {model}: {path_text} {how}, holder now {found:#x}"));
    }
    found
}

/// The world map makes a dome for each galaxy of the world (`(this, "", galaxy, model, kind, other)`): the dome of a galaxy that has
/// another one in its place gets the model of the other one. The dome keeps the model it was given at `this + 0x9c` and uses it to
/// look for its file, to start its model and its animations.
#[unsafe(no_mangle)]
pub fn hle_ap_world_map_info(c: &mut Cpu) {
    // The calls to the game below use the registers of the arguments: they are put back before the constructor goes on.
    let (args, lr) = ([c.r[3], c.r[4], c.r[5], c.r[6], c.r[7], c.r[8], c.r[9], c.r[10]], c.lr);
    let mut model_at = args[3];
    if ENABLED.load(Ordering::Relaxed) && Mem::is_ram(c.r[5], 1) && Mem::is_ram(c.r[6], 1) {
        let galaxy = c.mem.read_cstr(c.r[5], 64);
        let model = c.mem.read_cstr(c.r[6], 64);
        let other = GALAXY_SLOTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&galaxy).cloned());
        let new_model = {
            let mut models = MAP_MODELS.lock().unwrap_or_else(|e| e.into_inner());
            let models = models.get_or_insert_with(HashMap::new);
            models.insert(galaxy.clone(), model.clone());
            other.filter(|other| *other != galaxy).map(|other| models.get(&other).cloned().unwrap_or_else(|| format!("Mini{}", dome_base(&other))))
        };
        static SEEN: AtomicU32 = AtomicU32::new(0);
        let noisy = SEEN.fetch_add(1, Ordering::Relaxed) < 40;
        if noisy {
            let found = archive_loaded(c, &model);
            if let Some(dir) = LOG_DIR.get() {
                log(dir, &format!("dome of {galaxy}: {model}.arc loaded: {found:#x}"));
            }
        }
        // Only a model the game has loaded can be put on a dome: for another one the game stops.
        let new_model = new_model.filter(|m| *m != model).filter(|m| {
            let mut found = archive_loaded(c, m);
            if found == 0 {
                found = load_model_archive(c, m);
            }
            if found == 0 {
                if let Some(dir) = LOG_DIR.get() {
                    log(dir, &format!("map dome of {galaxy}: {m}.arc is not loaded, the dome keeps {model}"));
                }
            }
            found != 0
        });
        if let Some(new_model) = new_model {
            let at = guest_name(c, &new_model);
            model_at = at;
            if let Some(dir) = LOG_DIR.get() {
                log(dir, &format!("map dome of {galaxy}: {model} shown as {new_model}"));
            }
        }
    }
    for (i, value) in args.iter().enumerate() {
        c.r[3 + i] = *value;
    }
    c.r[6] = model_at;
    c.lr = lr;
    orig_fn_804e90a0(c);
}

/// The icon of a galaxy on the zoomed-out world map (`GrandGalaxyMapIcon::GrandGalaxyMapIcon(this, galaxy, model)`): the galaxy of the place
/// gets the model of the galaxy that is in it (the icon keeps its place and its name).
#[unsafe(no_mangle)]
pub fn hle_ap_map_icon(c: &mut Cpu) {
    let (args, lr) = ([c.r[3], c.r[4], c.r[5], c.r[6]], c.lr);
    let mut model_at = args[2];
    if ENABLED.load(Ordering::Relaxed) && Mem::is_ram(args[1], 1) && Mem::is_ram(args[2], 1) {
        let galaxy = c.mem.read_cstr(args[1], 64);
        let model = c.mem.read_cstr(args[2], 64);
        let other = GALAXY_SLOTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&galaxy).cloned());
        if let Some(other) = other.filter(|o| *o != galaxy) {
            let new_model = format!("Mini{}", dome_base(&other));
            if new_model != model {
                let saved = c.r[1];
                c.r[1] -= 256;
                let path = c.r[1] + 128;
                let text = format!("/ObjectData/{new_model}.arc");
                c.mem.write_bytes(path, text.as_bytes());
                c.mem.w8(path + text.len() as u32, 0);
                let exists = call(c, fn_80025520, path, 1) & 0xff != 0;
                c.r[1] = saved;
                if let Some(dir) = LOG_DIR.get() {
                    log(dir, &format!("map icon of {galaxy}: {model} -> {new_model} ({})", if exists { "shown" } else { "missing, kept" }));
                }
                if exists {
                    model_at = guest_name(c, &new_model);
                }
            }
        }
    }
    c.r[3] = args[0];
    c.r[4] = args[1];
    c.r[5] = model_at;
    c.r[6] = args[3];
    c.lr = lr;
    orig_fn_804dfeb0(c);
}

/// `MR::initActor(actor, model name, bool)`: the miniature of a world on the zoomed-out map (`MiniWorld0N`, made by
/// `MiniStarWorldPoint::init`) is the one of the world whose sky the shuffle puts in this world.
#[unsafe(no_mangle)]
pub fn hle_ap_mini_world(c: &mut Cpu) {
    let (args, lr) = ([c.r[3], c.r[4], c.r[5], c.r[6]], c.lr);
    let mut name_at = args[1];
    if ENABLED.load(Ordering::Relaxed) && lr == 0x804e_67a0 && Mem::is_ram(args[1], 1) {
        let model = c.mem.read_cstr(args[1], 32);
        if let Some(world) = model.strip_prefix("MiniWorld") {
            let other = SKY_SLOTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&format!("WorldMap{world}Sky")).cloned());
            if let Some(number) = other.as_deref().and_then(|o| o.strip_prefix("WorldMap")).and_then(|o| o.strip_suffix("Sky")).map(str::to_string) {
                let new_model = format!("MiniWorld{number}");
                if new_model != model {
                    let mut found = archive_loaded(c, &new_model);
                    if found == 0 {
                        found = load_model_archive(c, &new_model);
                    }
                    if let Some(dir) = LOG_DIR.get() {
                        log(dir, &format!("zoom-out universe {model}: {}", if found != 0 { format!("shown as {new_model}") } else { format!("{new_model} is not loaded, it stays") }));
                    }
                    if found != 0 {
                        name_at = guest_name(c, &new_model);
                    }
                }
            }
        }
    }
    c.r[3] = args[0];
    c.r[4] = name_at;
    c.r[5] = args[2];
    c.r[6] = args[3];
    c.lr = lr;
    orig_fn_8000c200(c);
}

/// The names of the galaxies on the ship and on the world map (the panel of the galaxy that is pointed at, the plate over its dome)
/// are the names of the galaxies that are in their places: the name asked for is changed to the one of the galaxy of the place.
/// In a galaxy the name is the real one (the galaxy that was started is already the one of the shuffle).
fn shown_name(c: &mut Cpu, which: &str, orig: fn(&mut Cpu)) {
    let (r3, r4, lr) = (c.r[3], c.r[4], c.lr);
    let mut name_at = r3;
    if ENABLED.load(Ordering::Relaxed) && Mem::is_ram(r3, 1) {
        let asked = c.mem.read_cstr(r3, 64);
        let on_map = {
            let saved = c.r[1];
            c.r[1] -= 128;
            let on = call(c, fn_80056af0, 0, 0) & 0xff != 0;
            c.r[1] = saved;
            on
        };
        let other = GALAXY_SLOTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&asked).cloned());
        static SEEN: AtomicU32 = AtomicU32::new(0);
        if SEEN.fetch_add(1, Ordering::Relaxed) < 8 {
            if let Some(dir) = LOG_DIR.get() {
                log(dir, &format!("name {which} of {asked} from {lr:#x}: on the ship or map {on_map}, shown as {other:?}"));
            }
        }
        // The panel is already given the galaxy of the place (`hle_ap_map_panel`): its name is not changed twice.
        if let (true, Some(other), false) = (on_map, other, lr == 0x804a_95dc) {
            c.r[1] -= 128;
            name_at = stage_name(c, &other);
            // the name stays where the game reads it: the lookup returns a text of the game, not this string
            c.r[3] = name_at;
            c.r[4] = r4;
            c.lr = lr;
            orig(c);
            c.r[1] += 128;
            return;
        }
    }
    c.r[3] = name_at;
    c.r[4] = r4;
    c.lr = lr;
    orig(c);
}

#[unsafe(no_mangle)]
pub fn hle_ap_galaxy_name(c: &mut Cpu) {
    shown_name(c, "long", orig_fn_80041480);
}

#[unsafe(no_mangle)]
pub fn hle_ap_galaxy_name_short(c: &mut Cpu) {
    shown_name(c, "short", orig_fn_800414c0);
}

/// The galaxy that is in the place of `name` on the ship (the shuffle of the galaxies), as the stars of the save are kept under it.
fn galaxy_in_place(name: &str) -> Option<String> {
    GALAXY_SLOTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(name).cloned()).filter(|other| other != name)
}

/// How many stars of a galaxy the save has, as the world map asks it to know whether a road opens or a dome shows a star: it asks it
/// for the galaxy of a place of the map, and the stars taken there are kept under the name of the galaxy that is in the place.
#[unsafe(no_mangle)]
pub fn hle_ap_stars_owned(c: &mut Cpu) {
    // Only the world map's questions (where they return to): the routes, and the point that shows a star.
    if ENABLED.load(Ordering::Relaxed) && matches!(c.lr, 0x804f_26e0 | 0x804e_97a4) && Mem::is_ram(c.r[3], 1) {
        let asked = c.mem.read_cstr(c.r[3], 64);
        if let Some(other) = galaxy_in_place(&asked) {
            c.r[3] = guest_name(c, &other);
        }
    }
    orig_fn_804d27b0(c);
}

/// A point of the world map that waits for a star of a galaxy (`this + 0x98`, and the star's number at `+ 0x9c`) is asked whether it is
/// still shut: the star it waits for was taken in the galaxy that is in the place of the one it names.
#[unsafe(no_mangle)]
pub fn hle_ap_point_waits(c: &mut Cpu) {
    let this = c.r[3];
    let lr = c.lr;
    let mut restore = None;
    if ENABLED.load(Ordering::Relaxed) && Mem::is_ram(this + 0x98, 4) {
        let at = c.mem.r32(this + 0x98);
        if Mem::is_ram(at, 1) {
            let asked = c.mem.read_cstr(at, 64);
            if let Some(other) = galaxy_in_place(&asked) {
                let new = guest_name(c, &other);
                c.mem.w32(this + 0x98, new);
                restore = Some(at);
            }
        }
    }
    c.r[3] = this;
    c.lr = lr;
    orig_fn_804eb970(c);
    if let Some(at) = restore {
        let result = c.r[3];
        c.mem.w32(this + 0x98, at);
        c.r[3] = result;
    }
}

/// The panel of the galaxy that is pointed at on the world map (`(this, galaxy, ..)`, at 0x804a9550) shows the picture, the name, the
/// stars and the crown of the galaxy it is given: the galaxy that is in the place of the dome is given instead.
#[unsafe(no_mangle)]
pub fn hle_ap_map_panel(c: &mut Cpu) {
    let (args, lr) = ([c.r[3], c.r[4], c.r[5], c.r[6], c.r[7], c.r[8], c.r[9], c.r[10]], c.lr);
    let mut name_at = args[1];
    if ENABLED.load(Ordering::Relaxed) && Mem::is_ram(args[1], 1) {
        let asked = c.mem.read_cstr(args[1], 64);
        let other = GALAXY_SLOTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&asked).cloned());
        static SEEN: AtomicU32 = AtomicU32::new(0);
        if SEEN.fetch_add(1, Ordering::Relaxed) < 8 {
            if let Some(dir) = LOG_DIR.get() {
                log(dir, &format!("map panel of {asked} from {lr:#x}: shown as {other:?}"));
            }
        }
        if let Some(other) = other {
            let at = guest_name(c, &other);
            name_at = at;
        }
    }
    for (i, value) in args.iter().enumerate() {
        c.r[3 + i] = *value;
    }
    c.r[4] = name_at;
    c.lr = lr;
    orig_fn_804a9550(c);
}

/// The id of the piece of music that plays in place of the one asked for (the same id if the music is not shuffled).
fn music_for(id: u32) -> u32 {
    let guard = MUSIC_SLOTS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(map) = guard.as_ref() else { return id };
    let Some((piece, family)) = crate::ap_music::piece_of(id) else { return id };
    map.get(&piece).map_or(id, |other| crate::ap_music::id_of(*other, family))
}

fn log_music(what: &str, asked: u32, given: u32, lr: u32) {
    static SEEN: AtomicU32 = AtomicU32::new(0);
    if SEEN.fetch_add(1, Ordering::Relaxed) < 80 {
        if let Some(dir) = LOG_DIR.get() {
            let name = crate::ap_music::piece_of(asked).map(|(p, f)| format!("{} family {f}", crate::ap_music::PIECES[p].0)).unwrap_or_else(|| "not shuffled".to_string());
            log(dir, &format!("music {what} {asked:#x} ({name}) from {lr:#x}: {}", if given != asked { format!("plays {given:#x}") } else { "as it is".to_string() }));
        }
    }
}

/// The game starts a piece of music: the one that is in its place plays (the music shuffle).
#[unsafe(no_mangle)]
pub fn hle_ap_bgm_start(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) {
        let asked = c.r[5];
        let given = music_for(asked);
        log_music("start", asked, given, c.lr);
        c.r[5] = given;
    }
    orig_fn_80082e00(c);
}

/// The game queues the piece of music that follows.
#[unsafe(no_mangle)]
pub fn hle_ap_bgm_next(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) {
        let asked = c.r[5];
        let given = music_for(asked);
        log_music("next", asked, given, c.lr);
        c.r[5] = given;
    }
    orig_fn_80082f50(c);
}

/// The game asks if a piece of music is playing: the one that plays is the one in its place.
#[unsafe(no_mangle)]
pub fn hle_ap_bgm_is_playing(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) {
        c.r[3] = music_for(c.r[3]);
    }
    orig_fn_8001b0e0(c);
}

/// Guest copies of the names of the skies that replace others (the game keeps the pointer it is given).
static SKY_NAMES: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

/// A sky asks for its model (`(this, &name, iter)`): the model of the sky that is in its place is given instead, once the game has
/// its archive loaded (it loads only the ones of the stage).
fn shown_sky(c: &mut Cpu, which: &str, orig: fn(&mut Cpu)) {
    let (args, lr) = ([c.r[3], c.r[4], c.r[5], c.r[6], c.r[7], c.r[8], c.r[9], c.r[10]], c.lr);
    orig(c);
    let result = c.r[3];
    let out = args[1];
    if ENABLED.load(Ordering::Relaxed) && Mem::is_ram(out, 4) {
        let at = c.mem.r32(out);
        if Mem::is_ram(at, 1) {
            let asked = c.mem.read_cstr(at, 64);
            let mut other = SKY_SLOTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&asked).cloned());
            if which == "world map sky" {
                if let Some(test) = WORLD_MAP_SKY_TEST.get() {
                    other = Some(test.clone());
                }
            }
            static SEEN: AtomicU32 = AtomicU32::new(0);
            let noisy = SEEN.fetch_add(1, Ordering::Relaxed) < 60;
            if let Some(other) = other {
                let mut found = archive_loaded(c, &other);
                if found == 0 {
                    found = load_model_archive(c, &other);
                }
                if found != 0 {
                    let new_at = guest_name(c, &other);
                    c.mem.w32(out, new_at);
                }
                if noisy {
                    if let Some(dir) = LOG_DIR.get() {
                        log(dir, &format!("sky {which} {asked} from {lr:#x}: {}", if found != 0 { format!("shown as {other}") } else { format!("{other} is not loaded, it stays") }));
                    }
                }
            } else if noisy {
                if let Some(dir) = LOG_DIR.get() {
                    log(dir, &format!("sky {which} {asked} from {lr:#x}: as it is"));
                }
            }
        }
    }
    c.r[3] = result;
    c.lr = lr;
}

/// Where the copies of names are put: the top of the memory the port keeps for itself (`messages.rs` stops below it). The memory
/// of the game's heaps is no place for them: a heap of a scene is freed with the scene (and holds something else when the next
/// scene reads the pointer the game kept), and the stationed heap has no room left.
const NAMES_AT: u32 = sb4_hw::boot::PORT_MEMORY.1 - NAMES_SIZE;
const NAMES_SIZE: u32 = 0x4000;
static NAMES_NEXT: AtomicU32 = AtomicU32::new(0);

/// A copy in the guest's memory of a name (the game keeps the pointers it is given), made once and kept.
pub(crate) fn guest_name(c: &mut Cpu, name: &str) -> u32 {
    let mut names = SKY_NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(a) = names.as_ref().and_then(|m| m.get(name).copied()) {
        return a;
    }
    let len = (name.len() as u32 + 4) & !3;
    let used = NAMES_NEXT.fetch_add(len, Ordering::Relaxed);
    if used + len > NAMES_SIZE {
        // no room: the last copy is overwritten rather than the game being given something that is not memory
        NAMES_NEXT.store(len, Ordering::Relaxed);
    }
    let a = NAMES_AT + if used + len > NAMES_SIZE { 0 } else { used };
    c.mem.write_bytes(a, name.as_bytes());
    c.mem.w8(a + name.len() as u32, 0);
    names.get_or_insert_with(HashMap::new).insert(name.to_string(), a);
    a
}

/// The name of every placed object: the world maps put their skies as objects named `WorldMap0<n>Sky`, and the sky that is in the
/// place of each one is given instead.
#[unsafe(no_mangle)]
pub fn hle_ap_object_name(c: &mut Cpu) {
    let (args, lr) = ([c.r[3], c.r[4], c.r[5], c.r[6], c.r[7], c.r[8], c.r[9], c.r[10]], c.lr);
    orig_fn_8002bda0(c);
    let result = c.r[3];
    let out = args[0];
    if ENABLED.load(Ordering::Relaxed) && Mem::is_ram(out, 4) {
        let at = c.mem.r32(out);
        if Mem::is_ram(at, 1) {
            let asked = c.mem.read_cstr(at, 40);
            if asked.starts_with("WorldMap") {
                // The background of a world map is its model `WorldMap0<n>Model`: it follows the sky that is in the place of `WorldMap0<n>Sky`.
                let key = if let Some(base) = asked.strip_suffix("Model") { format!("{base}Sky") } else { asked.clone() };
                let other = SKY_SLOTS
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .and_then(|m| m.get(&key).cloned())
                    .map(|o| if asked.ends_with("Model") { o.strip_suffix("Sky").map_or(o.clone(), |b| format!("{b}Model")) } else { o });
                static SEEN: AtomicU32 = AtomicU32::new(0);
                if SEEN.fetch_add(1, Ordering::Relaxed) < 40 {
                    if let Some(dir) = LOG_DIR.get() {
                        log(dir, &format!("object {asked} from {lr:#x}: {}", other.as_deref().map_or("as it is".to_string(), |o| format!("{o} in its place"))));
                    }
                }
                if let Some(other) = other.filter(|o| *o != asked) {
                    let mut found = archive_loaded(c, &other);
                    if found == 0 {
                        found = load_model_archive(c, &other);
                    }
                    if found != 0 {
                        let new_at = guest_name(c, &other);
                        c.mem.w32(out, new_at);
                    }
                }
            }
        }
    }
    c.r[3] = result;
    c.r[4] = args[1];
    c.lr = lr;
}

#[unsafe(no_mangle)]
pub fn hle_ap_sky_model(c: &mut Cpu) {
    shown_sky(c, "sky", orig_fn_80268ee0);
}

#[unsafe(no_mangle)]
pub fn hle_ap_world_map_sky_model(c: &mut Cpu) {
    shown_sky(c, "world map sky", orig_fn_80269370);
}

/// The world map starts a galaxy: the one that is in its place starts (the shuffle of the galaxies). The select of the scenarios
/// and the stage are the other galaxy's, its stars are kept under its own name, and the star taken is its own location.
#[unsafe(no_mangle)]
pub fn hle_ap_change_scenario_select(c: &mut Cpu) {
    // The warp board's request goes to the galaxy that was asked for, not to the one the shuffle puts there.
    if crate::warp::RAW.swap(false, Ordering::Relaxed) {
        orig_fn_804d68d0(c);
        return;
    }
    if ENABLED.load(Ordering::Relaxed) {
        let asked = c.mem.read_cstr(c.r[3], 64);
        let replacement = GALAXY_SLOTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&asked).cloned());
        if let Some(galaxy) = replacement {
            if let Some(dir) = LOG_DIR.get() {
                log(dir, &format!("galaxy chosen on the map: {asked}, started: {galaxy}"));
            }
            let saved = c.r[1];
            c.r[1] -= 128;
            let at = c.r[1] + 64;
            c.mem.write_bytes(at, galaxy.as_bytes());
            c.mem.w8(at + galaxy.len() as u32, 0);
            c.r[3] = at;
            orig_fn_804d68d0(c);
            c.r[1] = saved;
            return;
        }
    }
    orig_fn_804d68d0(c);
}

/// The save is chosen and the game decides where to go: a save that has not started the opening gets it marked as started, so
/// that the game goes to the ship (the opening sets the same mark when it begins).
#[unsafe(no_mangle)]
pub fn hle_ap_after_file_select(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) && SKIP_INTRO.load(Ordering::Relaxed) {
        let saved = c.r[1];
        c.r[1] -= 128;
        let at = c.r[1] + 64;
        c.mem.write_bytes(at, OPENING_FLAG);
        c.mem.w8(at + OPENING_FLAG.len() as u32, 0);
        if call(c, orig_fn_804d2d50, at, 0) & 0xff == 0 {
            call(c, fn_804d2cd0, at, 0);
            let galaxy = stage_name(c, "IslandFleetGalaxy");
            call(c, fn_804d2ac0, galaxy, 0);
            c.mem.write_bytes(at, WORLD1_FLAG);
            c.mem.w8(at + WORLD1_FLAG.len() as u32, 0);
            call(c, fn_804d2cd0, at, 0);
            // The world of the map is the one of the seed (the game starts in the first one).
            let world = START_WORLD.load(Ordering::Relaxed);
            if KEYS_MODE.load(Ordering::Relaxed) && (1..=8).contains(&world) {
                call(c, fn_804d3f10, world, 0);
                if let Some(dir) = LOG_DIR.get() {
                    log(dir, &format!("a new save: the map starts in world {world}"));
                }
            }
            if let Some(dir) = LOG_DIR.get() {
                log(dir, "a new save: the opening is marked as done (skip_intro), Sky Station Galaxy opened");
            }
        }
        c.r[1] = saved;
    }
    orig_fn_804d62c0(c);
}

/// While a cutscene runs and + is held, the game's logic runs more times in the frame (not drawn), so that the cutscene goes by faster.
/// `this` is the game system the main loop was called with.
pub fn fast_demo(c: &mut Cpu, this: u32) {
    if !ENABLED.load(Ordering::Relaxed) || !FAST_DEMOS.load(Ordering::Relaxed) {
        return;
    }
    let saved = (c.r[1], c.r[3], c.r[4]);
    c.r[1] -= 128;
    if call(c, fn_80020b80, 0, 0) & 0xff != 0 && call(c, fn_8002a080, 0, 0) & 0xff != 0 {
        for _ in 0..FAST_DEMO_STEPS {
            call(c, fn_804b6ba0, this, 0);
            if call(c, fn_80020b80, 0, 0) & 0xff == 0 {
                break;
            }
        }
    }
    (c.r[1], c.r[3], c.r[4]) = saved;
}

/// Called after each frame of the game's main loop: takes what the network thread has told, and, when the game is in a scene, puts
/// it into the game.
pub fn on_frame(c: &mut Cpu) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    // The warp board's choice (development aid): the game goes to that galaxy.
    if let Some((stage, scenario)) = sb4_look::warp::take_choice() {
        crate::warp::go(&stage, scenario);
    }
    let mut guard = lock();
    let Some(rt) = guard.as_mut() else { return };
    rt.frames += 1;
    FRAME_NOW.store(rt.frames as u32, Ordering::Relaxed);
    crate::debug_ship::frame(c, sb4_look::shop::is_open());
    for event in rt.client.poll() {
        rt.handle(event);
    }
    rt.refresh_tracker();
    // Nothing is put into the game while it is still starting (Mario's scene is being built; calls into the game then can break it).
    if rt.frames < 300 {
        return;
    }
    tick_traps(c);
    if rt.frames % 6 == 0 && !rt.shop_prices.is_empty() {
        let saved = (c.r[1], c.r[3], c.r[4]);
        c.r[1] -= 128;
        if crate::warp::mario_is_there(c) {
            rt.shop_tick(c);
        }
        (c.r[1], c.r[3], c.r[4]) = saved;
    }
    let fillers_pending = rt.received.len() > rt.slot.applied;
    if !(rt.scan_pending || !rt.to_apply.is_empty() || fillers_pending || rt.save_due) || rt.frames % 10 != 0 {
        return;
    }
    // Calls below put their arguments on the stack under the caller's frame (as `warp` does).
    let saved = (c.r[1], c.r[3], c.r[4]);
    c.r[1] -= 128;
    if crate::warp::mario_is_there(c) {
        put_into_game(c, rt);
    }
    (c.r[1], c.r[3], c.r[4]) = saved;
}

// --- the traps -----------------------------------------------------------------------------------------------------------------
/// The traps, by the name of their item.
const TRAPS: [&str; 7] = ["Fire Trap", "Shock Trap", "Freeze Trap", "Spike Trap", "Star Bit Thief", "Quake Trap", "Confusion Trap"];
/// How long the camera trap shakes (ten seconds) and the control trap inverts the stick (twenty), in frames.
const QUAKE_FRAMES_LONG: u32 = 600;
const CONFUSION_FRAMES_LONG: u32 = 1200;
static QUAKE_FRAMES: AtomicU32 = AtomicU32::new(0);
static CONFUSION_FRAMES: AtomicU32 = AtomicU32::new(0);
/// The freeze trap where there is no ice: the stick is dead for three seconds.
const HOLD_FRAMES_LONG: u32 = 180;
static HOLD_FRAMES: AtomicU32 = AtomicU32::new(0);
/// The actor the camera was shaken for (it is stopped for the same one).
static QUAKE_ACTOR: AtomicU32 = AtomicU32::new(0);

fn is_ram(p: u32) -> bool {
    p >= 0x8000_0000 && Mem::is_ram(p, 4)
}

/// Mario's actor, when he can take a trap now: alive, not in a cutscene.
fn trap_target(c: &mut Cpu) -> Option<u32> {
    let actor = call(c, fn_803b7310, 0, 0);
    if !is_ram(actor) || c.mem.r32(actor + 0x6b0) == 0 || call(c, fn_8004f040, 0, 0) & 0xff != 0 || call(c, fn_80020b80, 0, 0) & 0xff != 0 {
        return None;
    }
    Some(actor)
}

/// A trap: false when Mario cannot take it now (it stays, and is tried again).
fn apply_trap(c: &mut Cpu, name: &str) -> bool {
    let Some(actor) = trap_target(c) else { return false };
    let mario = c.mem.r32(actor + 0x584);
    if !is_ram(mario) {
        return false;
    }
    match name {
        "Fire Trap" => call(c, fn_80394940, mario, 1) & 0xff != 0,
        "Shock Trap" => call(c, fn_80395210, mario, 0) & 0xff != 0,
        "Freeze Trap" => {
            // The ice block only exists in the galaxies that load its files (isCreatePlayerResourceFreezeIce): freezing without it crashes the game.
            // Elsewhere Mario is held still for three seconds instead: the stick does nothing.
            if c.mem.r32(actor + 0xea0) == 0 {
                HOLD_FRAMES.store(HOLD_FRAMES_LONG, Ordering::Relaxed);
                return true;
            }
            call(c, fn_80395140, mario, 0) & 0xff != 0
        }
        "Spike Trap" => {
            // The spikes need a floor to be on.
            let floor = c.mem.r32(mario + 0x460);
            is_ram(floor) && call(c, fn_80394b40, mario, floor) & 0xff != 0
        }
        "Star Bit Thief" => {
            let lost = call(c, fn_80023960, 0, 0).min(50);
            if lost > 0 {
                call(c, fn_800239c0, lost.wrapping_neg(), 0);
            }
            true
        }
        "Quake Trap" => {
            if QUAKE_FRAMES.load(Ordering::Relaxed) == 0 {
                c.f[1] = Ps::s(0.6);
                c.f[2] = Ps::s(4.0);
                call(c, fn_8004e440, actor, 0);
                QUAKE_ACTOR.store(actor, Ordering::Relaxed);
            }
            QUAKE_FRAMES.store(QUAKE_FRAMES_LONG, Ordering::Relaxed);
            true
        }
        "Confusion Trap" => {
            CONFUSION_FRAMES.store(CONFUSION_FRAMES_LONG, Ordering::Relaxed);
            true
        }
        _ => true,
    }
}

/// One frame of the timed traps: the camera is let go when its time is out.
fn tick_traps(c: &mut Cpu) {
    let confusion = CONFUSION_FRAMES.load(Ordering::Relaxed);
    if confusion > 0 {
        CONFUSION_FRAMES.store(confusion - 1, Ordering::Relaxed);
    }
    let hold = HOLD_FRAMES.load(Ordering::Relaxed);
    if hold > 0 {
        HOLD_FRAMES.store(hold - 1, Ordering::Relaxed);
    }
    let quake = QUAKE_FRAMES.load(Ordering::Relaxed);
    if quake == 0 {
        return;
    }
    QUAKE_FRAMES.store(quake - 1, Ordering::Relaxed);
    if quake == 1 {
        let shaken = QUAKE_ACTOR.swap(0, Ordering::Relaxed);
        let saved = (c.r[1], c.r[3], c.r[4]);
        c.r[1] -= 128;
        // Only for the Mario it was started for: in another scene the shaking ended with it.
        if shaken != 0 && call(c, fn_803b7310, 0, 0) == shaken {
            call(c, fn_8004e4b0, shaken, 0);
        }
        (c.r[1], c.r[3], c.r[4]) = saved;
    }
}

/// The freeze trap works in every galaxy (`real_freeze`).
static REAL_FREEZE: AtomicBool = AtomicBool::new(false);

/// `MR::isCreatePlayerResourceFreezeIce()`: Mario makes his ice block in every galaxy (the game loads its files when it makes it).
#[unsafe(no_mangle)]
pub fn hle_ap_freeze_ice(c: &mut Cpu) {
    if REAL_FREEZE.load(Ordering::Relaxed) {
        c.r[3] = 1;
    } else {
        orig_fn_803ee4c0(c);
    }
}

/// `MarioActor::getStickValue(this, &x, &y)`: the stick is inverted while the control trap lasts.
#[unsafe(no_mangle)]
pub fn hle_ap_stick(c: &mut Cpu) {
    let (x, y) = (c.r[4], c.r[5]);
    orig_fn_803bdc00(c);
    if HOLD_FRAMES.load(Ordering::Relaxed) > 0 {
        for p in [x, y] {
            if is_ram(p) {
                c.mem.wf32(p, 0.0);
            }
        }
    } else if CONFUSION_FRAMES.load(Ordering::Relaxed) > 0 {
        for p in [x, y] {
            if is_ram(p) {
                let v = c.mem.rf32(p);
                c.mem.wf32(p, -v);
            }
        }
    }
}

/// Calls a game function with its arguments in r3 and r4, and returns its r3.
fn call(c: &mut Cpu, f: fn(&mut Cpu), r3: u32, r4: u32) -> u32 {
    c.r[3] = r3;
    c.r[4] = r4;
    f(c);
    c.r[3]
}

/// Writes a stage name where the game can read it (on the stack under the frame).
fn stage_name(c: &mut Cpu, stage: &str) -> u32 {
    let at = c.r[1] + 64;
    c.mem.write_bytes(at, stage.as_bytes());
    c.mem.w8(at + stage.len() as u32, 0);
    at
}

/// Mario is in a scene: the save is there to be written to and read from.
fn put_into_game(c: &mut Cpu, rt: &mut Runtime) {
    let shared = shared();
    // The stars the save has that were never reported (the first time connected to this slot, with a save made before).
    if rt.scan_pending {
        rt.scan_pending = false;
        let mut found = Vec::new();
        for (stage, count) in rt.scenarios.clone() {
            for scenario in 1..=count {
                let Some(id) = shared.location_id(&stage, scenario) else { continue };
                let name = stage_name(c, &stage);
                if call(c, fn_804d2590, name, scenario as u32) & 0xff != 0 && rt.checked.insert(id) {
                    found.push(id);
                }
            }
        }
        if !found.is_empty() {
            log(&rt.dir, &format!("{} stars of the save were not yet known to the multiworld: sent", found.len()));
            rt.client.locations(&found);
        }
    }
    // The stars others took: into the save, a few a time. The original routine is called, not the hook, so that they are not sent back.
    let take = if APPLY_STARS.load(Ordering::Relaxed) { rt.to_apply.len().min(16) } else { 0 };
    let batch: Vec<i64> = rt.to_apply.drain(..take).collect();
    for id in batch {
        let Some((stage, scenario)) = shared.location_of(id) else { continue };
        if scenario >= MEDAL_SCENARIO {
            continue; // a medal of the multiworld is not a star of the save
        }
        let (stage, scenario) = (stage.to_string(), scenario as u32);
        let name = stage_name(c, &stage);
        if call(c, fn_804d2590, name, scenario) & 0xff == 0 {
            call(c, orig_fn_804d2520, name, scenario);
            rt.save_due = true;
            log(&rt.dir, &format!("star put into the save: {stage} scenario {scenario}"));
        }
    }
    // Filler items, once each.
    let one_up = shared.item_id("1-Up Mushroom");
    let one_up_three = shared.item_id("3 1-Up Mushrooms");
    let (life_mushroom, refill) = (shared.item_id("Life Mushroom"), shared.item_id("Health Refill"));
    // The Star Bit fillers, by the number of Star Bits each one gives.
    let bit_items: Vec<(Option<i64>, u32)> =
        [10u32, 50, 100, 300, 500, 1000].iter().map(|&amount| (shared.item_id(&format!("{amount} Star Bits")), amount)).collect();
    let mut applied = rt.slot.applied;
    while applied < rt.received.len() {
        let item = rt.received[applied].item;
        if Some(item) == one_up {
            call(c, fn_804d3ae0, 1, 0);
        } else if Some(item) == one_up_three {
            call(c, fn_804d3ae0, 3, 0);
        } else if let Some(&(_, amount)) = bit_items.iter().find(|(id, _)| id.is_some() && *id == Some(item)) {
            call(c, fn_800239c0, amount, 0);
        } else if Some(item) == life_mushroom || Some(item) == refill {
            // The health items need Mario in a stage: they wait (and the items behind them) until he is.
            if trap_target(c).is_none() {
                break;
            }
            if Some(item) == life_mushroom {
                call(c, fn_800502e0, 0, 0); // the Life Mushroom's own effect: six health points
            }
            call(c, fn_8004fe60, 6, 0); // MR::incPlayerLife
        } else if let Some(name) = TRAPS.iter().find(|name| shared.item_id(name) == Some(item)) {
            // A trap Mario cannot take now (hurt, in a cutscene) waits, and so do the items behind it.
            // Marked as done before it runs: a trap that crashes the game must not be replayed at every start.
            let before = rt.slot.applied;
            rt.slot.applied = applied + 1;
            rt.persist();
            if !apply_trap(c, name) {
                rt.slot.applied = before;
                rt.persist();
                break;
            }
            log(&rt.dir, &format!("trap: {name}"));
        }
        applied += 1;
    }
    if applied != rt.slot.applied {
        rt.slot.applied = applied;
        rt.persist();
    }
    // The stars put into the save are written at once, as the game writes it after a star of one's own (unless it is writing it now).
    if rt.save_due && rt.to_apply.is_empty() && call(c, fn_804d6070, 0, 0) & 0xff == 0 {
        rt.save_due = false;
        log(&rt.dir, "autosave: the save is written");
        c.r[3] = 1;
        c.r[4] = 0;
        c.r[5] = 0;
        hle_ap_save_start(c);
    }
}

/// The game writes its save, as it does after a star: with a window to confirm (the pause menu's) it shows its own; with none, a small
/// "Saving..." is put up for a few seconds, over the picture, while the game goes on, and the game's own window that tells that the save
/// is done (it came after each of the game's saves) is not asked for; its sound tells that it is done.
#[unsafe(no_mangle)]
pub fn hle_ap_save_start(c: &mut Cpu) {
    if ENABLED.load(Ordering::Relaxed) && c.r[4] & 0xff == 0 {
        sb4_look::notices::push(sb4_look::notices::Kind::Saving, "");
        // The first argument asks for the game's small "saved" window after the write (and a wait for it to go): without it the
        // save is as quick, and the game's own sound still tells that it is done.
        c.r[3] = 0;
    }
    orig_fn_804d5da0(c);
}
