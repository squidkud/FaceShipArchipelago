//! What the in-game tracker shows, worked out from the slot data (`tracker`, `scenarios`, `starting_world`, `world_unlock`)
//! and from what the player has: the stars, the items received and the locations checked. The rules are the APWorld's:
//! a world is open by its key or by its stars (and the galaxy that ends the world before it), a galaxy by the stars its
//! barriers ask, and a star by the forms its mission needs.

use crate::data::shared;
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StarState {
    Done,
    Doable,
    Locked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StarView {
    pub green: bool,
    /// The galaxy's Comet Medal, shown after its stars.
    pub medal: bool,
    pub state: StarState,
    /// What is missing for it, in words (empty when it is done or can be done).
    pub needs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GalaxyView {
    pub name: String,
    pub stars: Vec<StarView>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldView {
    pub name: String,
    pub open: bool,
    /// What opens it, when it is shut: "World 2 Key" or "25 Power Stars".
    pub needs: String,
    pub galaxies: Vec<GalaxyView>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub stars: u32,
    pub green: u32,
    pub done: u32,
    pub total: u32,
    /// The items that gate things (forms, keys): the name and whether it was received.
    pub items: Vec<(String, bool)>,
    pub worlds: Vec<WorldView>,
}

/// What the player has.
pub struct Have<'a> {
    pub stars: u32,
    pub green: u32,
    /// The Comet Medals received.
    pub medals: u32,
    /// The names of the items received.
    pub items: &'a HashSet<String>,
    pub checked: &'a HashSet<i64>,
}

/// The forms of the game (the APWorld's `TRANSFORMATIONS`).
const FORMS: [&str; 12] = ["Bee Mushroom", "Boo Mushroom", "Spring Mushroom", "Fire Flower", "Rock Mushroom", "Cloud Flower", "Rainbow Star", "Yoshi", "Dash Pepper", "Blimp Fruit", "Bulb Berry", "Spin Drill"];

const WORLD_NAMES: [&str; 7] = ["World 1", "World 2", "World 3", "World 4", "World 5", "World 6", "World S"];

/// The Green Stars of a galaxy of this many scenarios (the last ones).
fn greens_of(count: u32) -> u32 {
    match count {
        6 => 3,
        4 => 2,
        _ => 0,
    }
}

pub fn view(slot_data: &Value, locked_forms: &[String], have: &Have) -> View {
    let shared = shared();
    let tracker = slot_data.get("tracker");
    let keys_mode = slot_data.get("world_unlock").and_then(Value::as_str) == Some("keys");
    let first_world = slot_data.get("starting_world").and_then(Value::as_u64).unwrap_or(1);
    let scenarios = slot_data.get("scenarios");
    // With the Green Stars alone the barriers and the worlds count the Power Stars and the Green Stars together.
    let counted = have.stars + if slot_data.get("stars_with_green").and_then(Value::as_bool).unwrap_or(false) { have.green } else { 0 };
    let mut out = View { stars: have.stars, green: have.green, ..View::default() };
    // Every form, bright when it works (its item received, or it was never locked), then the keys of the worlds.
    for form in FORMS.iter() {
        let locked = locked_forms.iter().any(|f| f == "all" || f == *form);
        out.items.push((form.to_string(), !locked || have.items.contains(&form.to_string())));
    }
    for form in locked_forms.iter().filter(|f| !FORMS.contains(&f.as_str())) {
        out.items.push((form.clone(), have.items.contains(form)));
    }
    if keys_mode {
        for (i, name) in ["World 1 Key", "World 2 Key", "World 3 Key", "World 4 Key", "World 5 Key", "World 6 Key", "World S Key"].iter().enumerate() {
            if i as u64 + 1 != first_world {
                out.items.push((name.to_string(), have.items.contains(*name)));
            }
        }
    }
    let checked_of = |internal: &str, n: u32| shared.location_id(internal, n as i64).is_some_and(|id| have.checked.contains(&id));
    for w in 1..=7u64 {
        let rule = tracker.and_then(|t| t.pointer(&format!("/worlds/{w}")));
        let key = rule.and_then(|r| r.get("key")).and_then(Value::as_str);
        let need = rule.and_then(|r| r.get("stars")).and_then(Value::as_u64).unwrap_or(0) as u32;
        let boss = rule.and_then(|r| r.get("boss")).and_then(Value::as_str);
        let open = w == first_world
            || match key {
                Some(key) => have.items.contains(key),
                None => counted >= need && boss.is_none_or(|b| checked_of(b, 1)),
            };
        let needs = match key {
            Some(key) => key.to_string(),
            None if need > 0 => format!("{need} Power Stars"),
            None => String::new(),
        };
        let mut world = WorldView { name: WORLD_NAMES[w as usize - 1].to_string(), open, needs, galaxies: Vec::new() };
        // The galaxies of a world are listed in the order of the places they are in on the ship (the world map's order), not the order of
        // the file: with the galaxies shuffled, the file's order is the one of the galaxies' own places and would look random.
        let place_of = |internal: &str| -> usize {
            let slot = slot_data.pointer("/galaxy_slots").and_then(Value::as_object).and_then(|m| m.iter().find(|(_, v)| v.as_str() == Some(internal)).map(|(k, _)| k.clone()));
            let slot = slot.as_deref().unwrap_or(internal);
            shared.galaxies.iter().position(|g| g.internal == slot).unwrap_or(usize::MAX)
        };
        // What has to be done in the game itself, with the stars at hand (the multiworld counts the stars, the game wants the barrier opened
        // and the Hungry Luma fed).
        let luma_bits = slot_data.get("hungry_lumas").and_then(Value::as_array).and_then(|a| a.get(w as usize - 1)).and_then(Value::as_u64).unwrap_or(0);
        // A galaxy is cleared when a star of it is taken, or can be (one of its stars of the multiworld whose forms are in hand; a galaxy with
        // no star in the multiworld is not asked for). The roads open one galaxy after the other: the galaxies before one must be cleared.
        let cleared = |internal: &str| -> bool {
            let count = scenarios.and_then(|s| s.get(internal)).and_then(Value::as_u64).unwrap_or(0) as u32;
            let entry = tracker.and_then(|t| t.pointer(&format!("/galaxies/{internal}")));
            let list = |key: &str| -> Vec<u64> { entry.and_then(|e| e.get(key)).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default() };
            let (absent, comet) = (list("absent"), list("comet_own"));
            let stars: Vec<u32> = (1..=count).filter(|n| !absent.contains(&(*n as u64)) && !comet.contains(&(*n as u64))).collect();
            stars.is_empty()
                || stars.iter().any(|&n| {
                    checked_of(internal, n)
                        || entry
                            .and_then(|e| e.pointer(&format!("/forms/{n}")))
                            .and_then(Value::as_array)
                            .is_none_or(|f| f.iter().filter_map(Value::as_str).all(|name| have.items.contains(name)))
                })
        };
        let name_of = |internal: &str| shared.galaxies.iter().find(|g| g.internal == internal).map(|g| g.name.clone()).unwrap_or_else(|| internal.to_string());
        let mut ordered: Vec<&_> = shared.galaxies.iter().collect();
        ordered.sort_by_key(|g| place_of(&g.internal));
        for galaxy in ordered {
            let count = scenarios.and_then(|s| s.get(&galaxy.internal)).and_then(Value::as_u64).unwrap_or(0) as u32;
            let entry = tracker.and_then(|t| t.pointer(&format!("/galaxies/{}", galaxy.internal)));
            if count == 0 || entry.and_then(|e| e.get("world")).and_then(Value::as_u64) != Some(w) {
                continue;
            }
            let gate = entry.and_then(|e| e.get("gate")).and_then(Value::as_u64).unwrap_or(0) as u32;
            let comets = entry.and_then(|e| e.get("comet"));
            // The comet stars that ask for the Comet Medal of this galaxy, and the stars that are not places of this game (no Green Stars).
            let own: Vec<u64> = entry.and_then(|e| e.get("comet_own")).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
            let absent: Vec<u64> = entry.and_then(|e| e.get("absent")).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
            let own_medal = format!("Comet Medal: {}", galaxy.name);
            let green_need = entry.and_then(|e| e.get("green")).and_then(Value::as_u64).unwrap_or(0) as u32;
            let before: Vec<String> = entry.and_then(|e| e.get("before")).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
            let uncleared: Vec<String> = before.iter().filter(|b| !cleared(b)).map(|b| name_of(b)).collect();
            let galaxy_open = open && counted >= gate && have.green >= green_need && uncleared.is_empty();
            let greens = greens_of(count);
            let mut stars = Vec::new();
            for n in 1..=count {
                if absent.contains(&(n as u64)) {
                    continue;
                }
                let needs_own = own.contains(&(n as u64));
                let forms = entry.and_then(|e| e.pointer(&format!("/forms/{n}"))).and_then(Value::as_array);
                let forms_ok = forms.is_none_or(|f| f.iter().filter_map(Value::as_str).all(|name| have.items.contains(name)));
                let medals_need = comets.and_then(|c| c.get(n.to_string())).and_then(Value::as_u64).unwrap_or(0) as u32;
                let forms_ok = forms_ok && have.medals >= medals_need && (!needs_own || have.items.contains(&own_medal));
                let state = if checked_of(&galaxy.internal, n) {
                    StarState::Done
                } else if galaxy_open && forms_ok {
                    StarState::Doable
                } else {
                    StarState::Locked
                };
                let mut needs = Vec::new();
                if state == StarState::Doable {
                    // What the game wants besides the Power Stars: the barrier of the road, the Hungry Luma of the map, or either of the two.
                    let luma = entry.and_then(|e| e.get("luma")).and_then(Value::as_str).unwrap_or("");
                    let barrier = format!("open the barrier ({gate} Power Stars)");
                    let feed = format!("feed the Hungry Luma ({luma_bits} Star Bits)");
                    match (luma, gate > 0) {
                        ("must", true) => needs.push(format!("{barrier} and {feed} if not done")),
                        ("must", false) => needs.push(format!("{feed} if not done")),
                        ("either", true) => needs.push(format!("{barrier} or {feed} if not done")),
                        ("either", false) => needs.push(format!("{feed} if not done")),
                        (_, true) => needs.push(format!("{barrier} if not done")),
                        _ => {}
                    }
                }
                if state == StarState::Locked {
                    if !open {
                        needs.push(if world.needs.is_empty() { format!("{} is shut", world.name) } else { format!("{} is shut: needs {}", world.name, world.needs) });
                    }
                    if counted < gate {
                        needs.push(format!("{gate} Power Stars (you have {counted})"));
                    }
                    if have.green < green_need {
                        needs.push(format!("{green_need} Green Stars (you have {})", have.green));
                    }
                    if !uncleared.is_empty() {
                        needs.push(format!("clear {} first (the road to it opens through it)", uncleared.join(", ")));
                    }
                    if needs_own && !have.items.contains(&own_medal) {
                        needs.push(own_medal.clone());
                    }
                    if have.medals < medals_need {
                        needs.push(format!("{medals_need} Comet Medals (you have {})", have.medals));
                    }
                    for name in forms.into_iter().flatten().filter_map(Value::as_str).filter(|name| !have.items.contains(*name)) {
                        needs.push(name.to_string());
                    }
                }
                // A star only Mario, or only Luigi, can do at this difficulty (the sheet of the levels): the tracker says who.
                if state != StarState::Done {
                    if let Some(who) = entry.and_then(|e| e.pointer(&format!("/who/{n}"))).and_then(Value::as_str) {
                        needs.push(who.to_string());
                    }
                }
                stars.push(StarView { green: n > count - greens, medal: false, state, needs });
            }
            // The Comet Medal of the galaxy, when the multiworld has the medals: one more place after the stars.
            if let Some(medal_forms) = entry.and_then(|e| e.get("medal_forms")).and_then(Value::as_array) {
                let medal_forms: Vec<&str> = medal_forms.iter().filter_map(Value::as_str).collect();
                let forms_ok = medal_forms.iter().all(|name| have.items.contains(*name));
                let state = if checked_of(&galaxy.internal, 50) {
                    StarState::Done
                } else if galaxy_open && forms_ok {
                    StarState::Doable
                } else {
                    StarState::Locked
                };
                let mut needs = Vec::new();
                if state == StarState::Doable {
                    // What the game wants besides the Power Stars: the barrier of the road, the Hungry Luma of the map, or either of the two.
                    let luma = entry.and_then(|e| e.get("luma")).and_then(Value::as_str).unwrap_or("");
                    let barrier = format!("open the barrier ({gate} Power Stars)");
                    let feed = format!("feed the Hungry Luma ({luma_bits} Star Bits)");
                    match (luma, gate > 0) {
                        ("must", true) => needs.push(format!("{barrier} and {feed} if not done")),
                        ("must", false) => needs.push(format!("{feed} if not done")),
                        ("either", true) => needs.push(format!("{barrier} or {feed} if not done")),
                        ("either", false) => needs.push(format!("{feed} if not done")),
                        (_, true) => needs.push(format!("{barrier} if not done")),
                        _ => {}
                    }
                }
                if state == StarState::Locked {
                    if !open {
                        needs.push(if world.needs.is_empty() { format!("{} is shut", world.name) } else { format!("{} is shut: needs {}", world.name, world.needs) });
                    }
                    if counted < gate {
                        needs.push(format!("{gate} Power Stars (you have {counted})"));
                    }
                    if have.green < green_need {
                        needs.push(format!("{green_need} Green Stars (you have {})", have.green));
                    }
                    if !uncleared.is_empty() {
                        needs.push(format!("clear {} first (the road to it opens through it)", uncleared.join(", ")));
                    }
                    needs.extend(medal_forms.iter().filter(|name| !have.items.contains(**name)).map(|name| name.to_string()));
                }
                if state != StarState::Done {
                    if let Some(who) = entry.and_then(|e| e.get("medal_who")).and_then(Value::as_str) {
                        needs.push(who.to_string());
                    }
                }
                stars.push(StarView { green: false, medal: true, state, needs });
            }
            out.done += stars.iter().filter(|s| !s.medal && s.state == StarState::Done).count() as u32;
            out.total += count - absent.len() as u32;
            world.galaxies.push(GalaxyView { name: galaxy.name.clone(), stars });
        }
        out.worlds.push(world);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn data() -> Value {
        json!({
            "world_unlock": "keys", "starting_world": 1,
            "scenarios": {"IslandFleetGalaxy": 6, "YosshiHomeGalaxy": 6, "VsKoopaLv3Galaxy": 4},
            "tracker": {
                "worlds": {"1": {"key": null, "stars": 0, "boss": null}, "6": {"key": "World 6 Key", "stars": 0, "boss": null}},
                "galaxies": {
                    "IslandFleetGalaxy": {"world": 1, "gate": 0, "forms": {}},
                    "YosshiHomeGalaxy": {"world": 1, "gate": 3, "forms": {"1": ["Yoshi"], "6": ["Yoshi"]}},
                    "VsKoopaLv3Galaxy": {"world": 6, "gate": 0, "forms": {}}
                }
            }
        })
    }

    #[test]
    fn stars_are_done_doable_or_locked_by_what_is_had() {
        let items: HashSet<String> = HashSet::new();
        let checked: HashSet<i64> = [shared().location_id("IslandFleetGalaxy", 1).unwrap()].into();
        let have = Have { stars: 0, green: 0, medals: 0, items: &items, checked: &checked };
        let v = view(&data(), &["Yoshi".to_string()], &have);
        assert_eq!(v.worlds.len(), 7);
        assert!(v.worlds[0].open && !v.worlds[5].open);
        assert_eq!(v.worlds[5].needs, "World 6 Key");
        let sky = &v.worlds[0].galaxies[0];
        assert_eq!(sky.stars[0].state, StarState::Done);
        assert_eq!(sky.stars[1].state, StarState::Doable);
        assert!(sky.stars[3].green && !sky.stars[2].green);
        // The Yoshi Star Galaxy's barrier asks 3 stars, so none of it can be done yet.
        assert!(v.worlds[0].galaxies[1].stars.iter().all(|s| s.state == StarState::Locked));
        assert_eq!((v.done, v.total), (1, 16));
        assert_eq!(v.items.iter().filter(|(n, got)| n == "Yoshi" && !got).count(), 1);
    }

    #[test]
    fn a_galaxy_waits_for_the_galaxies_before_it_to_be_cleared() {
        let mut data = data();
        // Yoshi's galaxy is on the road after the Island Fleet, whose stars all ask for a form that is not in hand.
        data["tracker"]["galaxies"]["YosshiHomeGalaxy"]["gate"] = json!(0);
        data["tracker"]["galaxies"]["YosshiHomeGalaxy"]["before"] = json!(["IslandFleetGalaxy"]);
        data["tracker"]["galaxies"]["IslandFleetGalaxy"]["forms"] = json!({"1": ["Cloud Flower"], "2": ["Cloud Flower"], "3": ["Cloud Flower"], "4": ["Cloud Flower"], "5": ["Cloud Flower"], "6": ["Cloud Flower"]});
        let items: HashSet<String> = ["Yoshi".to_string()].into();
        let checked = HashSet::new();
        let have = Have { stars: 0, green: 0, medals: 0, items: &items, checked: &checked };
        let v = view(&data, &["Yoshi".to_string(), "Cloud Flower".to_string()], &have);
        assert!(v.worlds[0].galaxies[1].stars.iter().all(|s| s.state == StarState::Locked));
        let items: HashSet<String> = ["Yoshi".to_string(), "Cloud Flower".to_string()].into();
        let have = Have { stars: 0, green: 0, medals: 0, items: &items, checked: &checked };
        let v = view(&data, &["Yoshi".to_string(), "Cloud Flower".to_string()], &have);
        assert_eq!(v.worlds[0].galaxies[1].stars[0].state, StarState::Doable);
    }

    #[test]
    fn a_form_and_the_stars_open_the_stars_that_need_them() {
        let items: HashSet<String> = ["Yoshi".to_string(), "World 6 Key".to_string()].into();
        let checked = HashSet::new();
        let have = Have { stars: 3, green: 0, medals: 0, items: &items, checked: &checked };
        let v = view(&data(), &["Yoshi".to_string()], &have);
        assert!(v.worlds[5].open);
        assert!(v.worlds[0].galaxies[1].stars.iter().all(|s| s.state == StarState::Doable));
        let have = Have { stars: 3, green: 0, medals: 0, items: &HashSet::new(), checked: &checked };
        let v = view(&data(), &["Yoshi".to_string()], &have);
        let yoshi = &v.worlds[0].galaxies[1].stars;
        assert_eq!((yoshi[0].state, yoshi[1].state, yoshi[5].state), (StarState::Locked, StarState::Doable, StarState::Locked));
    }

    #[test]
    fn a_star_only_luigi_can_do_says_so() {
        let mut data = data();
        data["tracker"]["galaxies"]["IslandFleetGalaxy"]["who"] = json!({"2": "Luigi only"});
        data["tracker"]["galaxies"]["IslandFleetGalaxy"]["medal_who"] = json!("Luigi only");
        data["tracker"]["galaxies"]["IslandFleetGalaxy"]["medal_forms"] = json!([]);
        let items: HashSet<String> = HashSet::new();
        let checked: HashSet<i64> = [shared().location_id("IslandFleetGalaxy", 1).unwrap()].into();
        let have = Have { stars: 0, green: 0, medals: 0, items: &items, checked: &checked };
        let v = view(&data, &["Yoshi".to_string()], &have);
        let sky = &v.worlds[0].galaxies[0].stars;
        assert_eq!(sky[0].needs, Vec::<String>::new()); // done: nothing to say
        assert!(sky[1].needs.iter().any(|n| n == "Luigi only"));
        assert!(!sky[2].needs.iter().any(|n| n == "Luigi only"));
        assert!(sky.last().unwrap().medal && sky.last().unwrap().needs.iter().any(|n| n == "Luigi only"));
    }
}
