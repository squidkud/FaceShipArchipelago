//! The Archipelago tracker's data, which the game puts here and the Tracker page of the menu draws: the counters, the items
//! that gate things, and for each world its galaxies with a mark per star. The page only exists while there is data.

use std::sync::Mutex;

/// A star: done, can be taken now, or cannot yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Done,
    Doable,
    Locked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Star {
    pub green: bool,
    /// The galaxy's Comet Medal (drawn as a medal, after the stars).
    pub medal: bool,
    pub mark: Mark,
    /// What is missing for it, in words.
    pub needs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Galaxy {
    pub name: String,
    pub stars: Vec<Star>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct World {
    pub name: String,
    pub open: bool,
    /// What opens it while it is shut.
    pub needs: String,
    pub galaxies: Vec<Galaxy>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Data {
    pub stars: u32,
    pub green: u32,
    pub done: u32,
    pub total: u32,
    pub items: Vec<(String, bool)>,
    pub worlds: Vec<World>,
}

static DATA: Mutex<Option<Data>> = Mutex::new(None);

/// Sets what the page shows (`None`: no Archipelago game, no page).
pub fn set(data: Option<Data>) {
    if let Ok(mut d) = DATA.lock() {
        *d = data;
    }
}

pub fn get() -> Option<Data> {
    DATA.lock().ok().and_then(|d| d.clone())
}

/// There is a tracker to show.
pub fn available() -> bool {
    DATA.lock().is_ok_and(|d| d.is_some())
}

static TAB: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The world's page the board is on.
pub fn tab() -> usize {
    TAB.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_tab(tab: usize) {
    TAB.store(tab, std::sync::atomic::Ordering::Relaxed);
}

static REQUEST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The game asks for the tracker (its pause menu's button was pressed).
pub fn request_open() {
    REQUEST.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Takes the game's request for the tracker, once there is one to show.
pub fn take_request() -> bool {
    REQUEST.swap(false, std::sync::atomic::Ordering::Relaxed)
}

static TRACE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// A note on what the menu did with the tracker, for the game's log.
pub fn trace(note: impl Into<String>) {
    if let Ok(mut t) = TRACE.lock() {
        if t.len() < 200 {
            t.push(note.into());
        }
    }
}

pub fn take_trace() -> Vec<String> {
    TRACE.lock().map(|mut t| std::mem::take(&mut *t)).unwrap_or_default()
}
