//! `archipelago.toml`, the file the player edits to say which room to join:
//!
//! ```toml
//! server = "archipelago.gg:38281"
//! slot = "Player"
//! password = ""
//! ```
//!
//! Two more keys switch parts of the mod off, to find which one a problem comes from (both are on by default):
//! `count_stars = false` leaves the game's own star counters alone, and `apply_stars = false` stops the stars that others took
//! from being put into the save. `count_skip = "804b5ba8, 80123456"` lists addresses in the game's code (as the crash reports and
//! `archipelago.log` give them) whose star count questions are answered with the game's own number.
//!
//! Only `key = "value"` lines are read (a `#` starts a comment). Without the file, or with `enabled = false`, the game is the plain
//! game: nothing here does anything.

use crate::Config;

pub struct FileConfig {
    pub enabled: bool,
    /// The star counters count what the multiworld has given.
    pub count_stars: bool,
    /// Stars taken by others are put into the save.
    pub apply_stars: bool,
    /// Holding + during a cutscene runs it faster (off unless asked: not proven in the game).
    pub fast_demos: bool,
    /// Development aid: F9 opens a list of galaxies to be taken to.
    pub warp_menu: bool,
    /// A new save goes straight to the ship, without the opening.
    pub skip_intro: bool,
    /// One save per multiworld (the save of the one that is left is kept, a new one starts empty).
    pub swap_saves: bool,
    /// The door marked L of the ship (to play as Luigi) is open from the start.
    pub open_luigi_door: bool,
    /// The world map shows its Zoom Out button from the first world.
    pub zoom_out: bool,
    /// `barrier_count` (off by default): the star barriers of the world maps read the multiworld's stars (Power and Green) instead of the save's.
    pub barrier_count: bool,
    /// The test ground on the Starship (power-ups, Yoshi, stars around Mario's place on the deck).
    pub debug_ship: bool,
    /// The colour of the shop's Luma on the ship (the number a Luma of the placement has as its first parameter).
    pub shop_color: i32,
    /// The shop's Luma is put on the ship (off: no Luma, so no way into the shop; a test).
    pub shop_luma: bool,
    /// The freeze trap freezes Mario in every galaxy (the ice block is loaded everywhere), not only in the galaxies of ice.
    pub real_freeze: bool,
    /// Return addresses of callers that are told the game's own star count.
    pub count_skip: Vec<u32>,
    /// Return addresses of callers that are always given one number: `(address, number)`.
    pub count_set: Vec<(u32, u32)>,
    /// A test: the sky of the world maps is always this one (the name of a model of `ObjectData`).
    pub world_map_sky: Option<String>,
    /// A test: the colours of Mario's and Luigi's outfits, in place of the ones of the slot data (`mario_color`, `luigi_color`).
    pub mario_color: Option<String>,
    pub luigi_color: Option<String>,
    /// A test: the worlds are opened by keys, and these are the ones that are had (`world_keys = "1,3"`; the special world is 7).
    pub world_keys: Option<u32>,
    /// A test: these transformations (names of the items, or `all`) need their item, and none is had (`locked_forms = "Yoshi, Fire Flower"`).
    pub locked_forms: Option<Vec<String>>,
    pub config: Config,
}

fn is_off(value: &str) -> bool {
    matches!(value.to_ascii_lowercase().as_str(), "false" | "no" | "0" | "off")
}

pub fn parse(text: &str, game: &str, uuid: &str) -> FileConfig {
    let mut out = FileConfig { enabled: true, count_stars: true, apply_stars: true, fast_demos: false, warp_menu: false, skip_intro: true, swap_saves: true, open_luigi_door: true, zoom_out: true, barrier_count: false, debug_ship: false, shop_color: 3, shop_luma: true, real_freeze: true, count_skip: Vec::new(), count_set: Vec::new(), world_map_sky: None, mario_color: None, luigi_color: None, world_keys: None, locked_forms: None, config: Config { game: game.to_string(), uuid: uuid.to_string(), ..Config::default() } };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim();
        let value = match value.strip_prefix('"') {
            Some(rest) => rest.rsplit_once('"').map(|(v, _)| v).unwrap_or(rest).replace("\\\"", "\"").replace("\\\\", "\\"),
            None => value.split('#').next().unwrap_or("").trim().to_string(),
        };
        match key.trim() {
            "server" | "room" => out.config.server = value,
            "slot" | "name" => out.config.slot = value,
            "password" => out.config.password = value,
            "enabled" => out.enabled = !is_off(&value),
            "count_stars" => out.count_stars = !is_off(&value),
            "apply_stars" => out.apply_stars = !is_off(&value),
            "fast_demos" => out.fast_demos = !is_off(&value),
            "warp_menu" => out.warp_menu = !is_off(&value),
            "skip_intro" => out.skip_intro = !is_off(&value),
            "swap_saves" => out.swap_saves = !is_off(&value),
            "open_luigi_door" => out.open_luigi_door = !is_off(&value),
            "zoom_out" => out.zoom_out = !is_off(&value),
            "barrier_count" => out.barrier_count = !is_off(&value),
            "debug_ship" => out.debug_ship = !is_off(&value),
            "real_freeze" => out.real_freeze = !is_off(&value),
            "shop_luma" => out.shop_luma = !is_off(&value),
            "shop_luma_color" => out.shop_color = value.trim().parse().unwrap_or(3),
            "world_map_sky" => out.world_map_sky = Some(value).filter(|v| !v.is_empty()),
            "mario_color" => out.mario_color = Some(value.to_ascii_lowercase()).filter(|v| !v.is_empty()),
            "luigi_color" => out.luigi_color = Some(value.to_ascii_lowercase()).filter(|v| !v.is_empty()),
            "locked_forms" => out.locked_forms = Some(value.split([',', ';']).map(|w| w.trim().to_string()).filter(|w| !w.is_empty()).collect()),
            "world_keys" => out.world_keys = Some(value.split([',', ' ', ';']).filter_map(|w| w.trim().parse::<u32>().ok()).filter(|w| (1..=7).contains(w)).fold(0, |mask, w| mask | 1 << w)),
            "count_skip" => {
                out.count_skip = value
                    .split([',', ' ', ';'])
                    .filter_map(|a| u32::from_str_radix(a.trim().trim_start_matches("0x"), 16).ok())
                    .collect()
            }
            "count_set" => {
                out.count_set = value
                    .split([',', ' ', ';'])
                    .filter_map(|pair| {
                        let (addr, number) = pair.trim().split_once(':')?;
                        Some((u32::from_str_radix(addr.trim().trim_start_matches("0x"), 16).ok()?, number.trim().parse().ok()?))
                    })
                    .collect()
            }
            _ => {}
        }
    }
    // A file with nothing to connect to is the same as no file.
    if out.config.server.is_empty() || out.config.slot.is_empty() {
        out.enabled = false;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_forms_of_the_file() {
        let f = parse("server = \"s\"\nslot = \"a\"\nlocked_forms = \"Yoshi, Fire Flower\"\n", "G", "u");
        assert_eq!(f.locked_forms, Some(vec!["Yoshi".to_string(), "Fire Flower".to_string()]));
        assert_eq!(parse("server = \"s\"\nslot = \"a\"\n", "G", "u").locked_forms, None);
    }

    #[test]
    fn world_keys_of_the_file() {
        let f = parse("server = \"s\"\nslot = \"a\"\nworld_keys = \"1, 3,7,9\"\n", "G", "u");
        assert_eq!(f.world_keys, Some(0b1000_1010));
        assert_eq!(parse("server = \"s\"\nslot = \"a\"\n", "G", "u").world_keys, None);
    }

    #[test]
    fn outfit_colours_of_the_file() {
        let f = parse("server = \"s\"\nslot = \"a\"\nmario_color = \"Blue\"\n", "G", "u");
        assert_eq!((f.mario_color.as_deref(), f.luigi_color.as_deref()), (Some("blue"), None));
    }

    #[test]
    fn switches_for_the_parts() {
        let f = parse("server = \"s\"\nslot = \"a\"\ncount_stars = false\n", "G", "u");
        assert!(f.enabled && !f.count_stars && f.apply_stars);
        let f = parse("server = \"s\"\nslot = \"a\"\napply_stars = off\n", "G", "u");
        assert!(f.enabled && f.count_stars && !f.apply_stars);
    }

    #[test]
    fn fast_demos_switch() {
        assert!(!parse("server = \"s\"\nslot = \"a\"\n", "G", "u").fast_demos);
        assert!(parse("server = \"s\"\nslot = \"a\"\nfast_demos = true\n", "G", "u").fast_demos);
        assert!(parse("server = \"s\"\nslot = \"a\"\n", "G", "u").skip_intro);
        assert!(!parse("server = \"s\"\nslot = \"a\"\nskip_intro = false\n", "G", "u").skip_intro);
        assert!(parse("server = \"s\"\nslot = \"a\"\n", "G", "u").open_luigi_door);
        assert!(!parse("server = \"s\"\nslot = \"a\"\nopen_luigi_door = false\n", "G", "u").open_luigi_door);
    }

    #[test]
    fn callers_with_a_set_number() {
        let f = parse("server = \"s\"\nslot = \"a\"\ncount_set = \"804bf33c:2, 0x80353938:1\"\n", "G", "u");
        assert_eq!(f.count_set, vec![(0x804bf33c, 2), (0x80353938, 1)]);
    }

    #[test]
    fn callers_to_skip() {
        let f = parse("server = \"s\"\nslot = \"a\"\ncount_skip = \"804b5ba8, 0x80123456\"\n", "G", "u");
        assert_eq!(f.count_skip, vec![0x804b5ba8, 0x80123456]);
    }

    #[test]
    fn a_normal_file() {
        let f = parse("# my room\nserver = \"archipelago.gg:38281\"\nslot = \"Kudo\"  \npassword = \"p#w\"\n", "G", "u");
        assert!(f.enabled);
        assert_eq!(f.config.server, "archipelago.gg:38281");
        assert_eq!(f.config.slot, "Kudo");
        assert_eq!(f.config.password, "p#w");
        assert_eq!(f.config.game, "G");
    }

    #[test]
    fn missing_pieces_or_the_switch_turn_it_off() {
        assert!(!parse("server = \"x\"", "G", "u").enabled);
        assert!(!parse("", "G", "u").enabled);
        assert!(!parse("server = \"x\"\nslot = \"y\"\nenabled = false\n", "G", "u").enabled);
        assert!(parse("server = x\nslot = y\n", "G", "u").enabled);
    }
}
