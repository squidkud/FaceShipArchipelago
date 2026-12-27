//! What the game keeps between runs, per multiworld and slot (`archipelago-state.json`): how many of the received items have
//! been put into effect, and how many stars the multiworld has given. The star counters are shown before the connection is made
//! again, so that the game does not close galaxies for the time it takes.

use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slot {
    /// Items (from the start of the received list) already put into effect: 1-Ups and Star Bits are given once.
    pub applied: usize,
    pub stars: u32,
    pub green: u32,
    /// The galaxy that is in the place of each galaxy of the ship (the slot data's `galaxy_slots`), kept so that the shuffle holds
    /// before the connection is made.
    pub galaxies: BTreeMap<String, String>,
    /// The piece of music that plays in place of each piece (the slot data's `music`), and the sky that is shown in place of each
    /// sky (`skies`): the title screen needs them before the connection is made.
    pub music: BTreeMap<String, String>,
    pub skies: BTreeMap<String, String>,
    /// The colours of the outfits (the slot data's `mario_color` and `luigi_color`), under the keys `mario` and `luigi`.
    pub colors: BTreeMap<String, String>,
    /// With `world_unlock: keys`: the worlds are opened by their keys, and `keys` has a bit per world (bit 1 is world 1, bit 7 is
    /// the special world) for the keys received.
    pub keys_mode: bool,
    pub keys: u32,
    /// The Power Stars each star barrier of the world maps asks (the slot data's `star_gates`, in the order of the game's 14
    /// barriers), empty for the game's own numbers.
    pub gates: Vec<u32>,
    /// The Star Bits each Hungry Luma of the world maps asks (the slot data's `hungry_lumas`, worlds 1 to 7), empty for the game's.
    pub lumas: Vec<u32>,
    /// The transformations that need their item (the slot data's `unlock_transformations`), a bit per form in the order of the
    /// game's table, and the ones whose item was received.
    pub forms_locked: u32,
    pub forms: u32,
    /// With `comet_medals` in the slot data: the Comet Medals received (the game counts these and not the save's); `None` for the game's own count.
    pub medals: Option<u32>,
    /// The items of the shop that are for other slots were made hints the first time the shop was opened (done once).
    pub shop_hinted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// The slot used last (its key), whose counters are in effect from the start.
    pub last: Option<String>,
    slots: Map<String, Value>,
}

/// The key of a slot: the seed of the multiworld and the slot's name.
pub fn key(seed: &str, slot: &str) -> String {
    format!("{seed}|{slot}")
}

fn string_map(s: &Value, name: &str) -> BTreeMap<String, String> {
    s.get(name).and_then(Value::as_object).map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()).unwrap_or_default()
}

impl State {
    pub fn load(path: &Path) -> State {
        let Some(v) = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return State::default() };
        State { last: v.get("last").and_then(Value::as_str).map(str::to_string), slots: v.get("slots").and_then(Value::as_object).cloned().unwrap_or_default() }
    }

    pub fn slot(&self, key: &str) -> Slot {
        let Some(s) = self.slots.get(key) else { return Slot::default() };
        Slot {
            applied: s.get("applied").and_then(Value::as_u64).unwrap_or(0) as usize,
            stars: s.get("stars").and_then(Value::as_u64).unwrap_or(0) as u32,
            green: s.get("green").and_then(Value::as_u64).unwrap_or(0) as u32,
            galaxies: string_map(s, "galaxies"),
            music: string_map(s, "music"),
            skies: string_map(s, "skies"),
            colors: string_map(s, "colors"),
            keys_mode: s.get("keys_mode").and_then(Value::as_bool).unwrap_or(false),
            keys: s.get("keys").and_then(Value::as_u64).unwrap_or(0) as u32,
            gates: s.get("gates").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_u64().map(|n| n as u32)).collect()).unwrap_or_default(),
            lumas: s.get("lumas").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_u64().map(|n| n as u32)).collect()).unwrap_or_default(),
            forms_locked: s.get("forms_locked").and_then(Value::as_u64).unwrap_or(0) as u32,
            forms: s.get("forms").and_then(Value::as_u64).unwrap_or(0) as u32,
            medals: s.get("medals").and_then(Value::as_u64).map(|n| n as u32),
            shop_hinted: s.get("shop_hinted").and_then(Value::as_bool).unwrap_or(false),
        }
    }

    pub fn set(&mut self, key: &str, slot: &Slot) {
        self.slots.insert(key.to_string(), json!({"applied": slot.applied, "stars": slot.stars, "green": slot.green, "galaxies": slot.galaxies, "music": slot.music, "skies": slot.skies, "colors": slot.colors, "keys_mode": slot.keys_mode, "keys": slot.keys, "gates": slot.gates, "lumas": slot.lumas, "forms_locked": slot.forms_locked, "forms": slot.forms, "medals": slot.medals, "shop_hinted": slot.shop_hinted}));
        self.last = Some(key.to_string());
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(&json!({"last": self.last, "slots": self.slots})).unwrap();
        // Written beside and renamed, so that a crash never leaves half a file.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_kept_apart_and_survive_a_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("archipelago-state.json");
        assert_eq!(State::load(&path).last, None);
        let mut state = State::default();
        state.set(&key("seedA", "Kudo"), &Slot { applied: 5, stars: 12, green: 1, galaxies: BTreeMap::from([("A".to_string(), "B".to_string())]), music: BTreeMap::from([("M".to_string(), "N".to_string())]), skies: BTreeMap::from([("S".to_string(), "T".to_string())]), colors: BTreeMap::from([("mario".to_string(), "blue".to_string())]), keys_mode: true, keys: 0b1010, gates: vec![1, 2, 3], lumas: vec![400, 800], forms_locked: 0b101, forms: 0b1, medals: Some(3), shop_hinted: true });
        state.set(&key("seedB", "Kudo"), &Slot { applied: 1, stars: 2, green: 0, ..Slot::default() });
        state.save(&path).unwrap();
        let again = State::load(&path);
        assert_eq!(again.last.as_deref(), Some("seedB|Kudo"));
        assert_eq!(again.slot("seedA|Kudo"), Slot { applied: 5, stars: 12, green: 1, galaxies: BTreeMap::from([("A".to_string(), "B".to_string())]), music: BTreeMap::from([("M".to_string(), "N".to_string())]), skies: BTreeMap::from([("S".to_string(), "T".to_string())]), colors: BTreeMap::from([("mario".to_string(), "blue".to_string())]), keys_mode: true, keys: 0b1010, gates: vec![1, 2, 3], lumas: vec![400, 800], forms_locked: 0b101, forms: 0b1, medals: Some(3), shop_hinted: true });
        assert_eq!(again.slot("seedB|Kudo").stars, 2);
        assert_eq!(again.slot("nobody"), Slot::default());
    }

    #[test]
    fn a_damaged_file_is_an_empty_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(State::load(&path).last, None);
    }
}
