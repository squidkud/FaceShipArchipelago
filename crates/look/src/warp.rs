//! The warp board's state (development aid, `warp_menu = true` in `archipelago.toml`): the galaxies it lists, the request that F9 made
//! to open it, and the galaxy and star that were chosen, which the game then goes to.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    /// The name of its `StageData` folder.
    pub internal: String,
    pub scenarios: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct World {
    pub name: String,
    pub galaxies: Vec<Entry>,
}

static WORLDS: Mutex<Vec<World>> = Mutex::new(Vec::new());
static ENABLED: AtomicBool = AtomicBool::new(false);
static REQUEST: AtomicBool = AtomicBool::new(false);
static TAB: AtomicUsize = AtomicUsize::new(0);
static CHOICE: Mutex<Option<(String, u32)>> = Mutex::new(None);

/// Turns the board on with the galaxies it lists.
pub fn enable(worlds: Vec<World>) {
    if let Ok(mut w) = WORLDS.lock() {
        *w = worlds;
    }
    ENABLED.store(true, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn worlds() -> Vec<World> {
    WORLDS.lock().map(|w| w.clone()).unwrap_or_default()
}

/// F9 was pressed: the board is asked for (only when it is on).
pub fn request_open() {
    if enabled() {
        REQUEST.store(true, Ordering::Relaxed);
    }
}

pub fn take_request() -> bool {
    REQUEST.swap(false, Ordering::Relaxed)
}

pub fn tab() -> usize {
    TAB.load(Ordering::Relaxed)
}

pub fn set_tab(tab: usize) {
    TAB.store(tab, Ordering::Relaxed);
}

/// A star was chosen on the board: the galaxy (its folder's name) and the scenario, from 1.
pub fn choose(stage: &str, scenario: u32) {
    if let Ok(mut c) = CHOICE.lock() {
        *c = Some((stage.to_string(), scenario));
    }
}

/// Takes the choice, once.
pub fn take_choice() -> Option<(String, u32)> {
    CHOICE.lock().ok().and_then(|mut c| c.take())
}
