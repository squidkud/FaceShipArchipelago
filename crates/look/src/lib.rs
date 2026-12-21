//! The launcher's look, shared with the game: the game's own fonts, window frames, buttons and
//! pictures read from the player's files ([`assets`], [`gamefiles`]), drawn with egui as the
//! launcher's controls ([`ui`]), the pieces of its settings pages ([`page`]) and its settings
//! screen itself ([`settings`]), which the game's own settings menu is too, so both show the
//! same thing in the same way. Its own words are in the game's language ([`words`]).

pub use sb4_formats as formats;

pub mod assets;
pub mod file_logo_shape;
pub mod gamefiles;
pub mod hdr;
pub mod jukebox;
pub mod messages;
pub mod monitors;
pub mod notices;
pub mod page;
mod play_page;
mod archipelago_page;
pub mod prompts;
pub mod settings;
pub mod tracker_hud;
pub mod warp;
pub mod warp_hud;
pub mod shop;
pub mod shop_hud;
pub mod tracker;
pub mod ui;
pub mod util;
pub mod words;
