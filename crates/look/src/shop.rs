//! The Luma Shop's data, which the game puts here and the shop's board draws: the shelves (what each holds, whom it is for, what it costs,
//! whether it is sold), and the Star Bits the player has. The board asks for a purchase here and the game takes it.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shelf {
    /// What the shelf holds.
    pub item: String,
    /// Who gets it (a player's name) and in which game.
    pub owner: String,
    pub game: String,
    /// Bit 0: progression, bit 1: useful, bit 2: trap.
    pub flags: i64,
    /// The item is for this player.
    pub mine: bool,
    pub price: u32,
    pub sold: bool,
    /// The server has not told what the shelf holds yet.
    pub unknown: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Data {
    pub shelves: Vec<Shelf>,
    /// The Star Bits the player holds.
    pub wallet: u32,
    /// A line about the last purchase ("Not enough Star Bits", "Bought ...").
    pub message: String,
}

static DATA: Mutex<Option<Data>> = Mutex::new(None);

pub fn set(data: Option<Data>) {
    if let Ok(mut d) = DATA.lock() {
        *d = data;
    }
}

pub fn get() -> Option<Data> {
    DATA.lock().ok().and_then(|d| d.clone())
}

static REQUEST: AtomicBool = AtomicBool::new(false);

/// The game asks for the shop (the Luma was talked to).
pub fn request_open() {
    REQUEST.store(true, Ordering::Relaxed);
}

pub fn take_request() -> bool {
    REQUEST.swap(false, Ordering::Relaxed)
}

static BUY: AtomicI32 = AtomicI32::new(-1);

/// The board asks to buy a shelf.
pub fn request_buy(shelf: usize) {
    BUY.store(shelf as i32, Ordering::Relaxed);
}

/// The game takes the purchase asked for, if there is one.
pub fn take_purchase() -> Option<usize> {
    let n = BUY.swap(-1, Ordering::Relaxed);
    (n >= 0).then_some(n as usize)
}

static SELECTED: AtomicI32 = AtomicI32::new(0);

pub fn selected() -> usize {
    SELECTED.load(Ordering::Relaxed).max(0) as usize
}

pub fn set_selected(n: usize) {
    SELECTED.store(n as i32, Ordering::Relaxed);
}

static ASKING: AtomicI32 = AtomicI32::new(-1);
static ASKING_YES: AtomicBool = AtomicBool::new(true);

/// The shelf the confirmation window is about.
pub fn asking() -> Option<usize> {
    let n = ASKING.load(Ordering::Relaxed);
    (n >= 0).then_some(n as usize)
}

pub fn set_asking(shelf: Option<usize>) {
    ASKING.store(shelf.map_or(-1, |n| n as i32), Ordering::Relaxed);
}

/// The window's "Buy" button is the one chosen.
pub fn asking_yes() -> bool {
    ASKING_YES.load(Ordering::Relaxed)
}

pub fn set_asking_yes(yes: bool) {
    ASKING_YES.store(yes, Ordering::Relaxed);
}

static OPEN: AtomicBool = AtomicBool::new(false);

/// The board is on screen.
pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

pub fn set_open(open: bool) {
    OPEN.store(open, Ordering::Relaxed);
}

static PROMPT: AtomicBool = AtomicBool::new(false);

/// Mario is by the shop's Luma: a small box says that A opens the shop.
pub fn prompt() -> bool {
    PROMPT.load(Ordering::Relaxed)
}

pub fn set_prompt(on: bool) {
    PROMPT.store(on, Ordering::Relaxed);
}

/// A purchase is waiting for the game.
pub fn purchase_pending() -> bool {
    BUY.load(Ordering::Relaxed) >= 0
}
