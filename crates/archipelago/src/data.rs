//! What the game and the APWorld share: the game's name, the galaxies in a fixed order, and how a star (a galaxy's
//! scenario) becomes a location id and an item becomes an item id. `ap/shared.json` is the one source of both sides.

use std::collections::HashMap;
use std::sync::OnceLock;

const SHARED: &str = include_str!("../../../ap/shared.json");

pub struct Galaxy {
    /// The name of its `StageData` folder.
    pub internal: String,
    pub name: String,
    pub world: u32,
}

pub struct Shared {
    pub game: String,
    pub galaxies: Vec<Galaxy>,
    items: HashMap<String, i64>,
    item_base: i64,
    location_base: i64,
    per_galaxy: i64,
    by_internal: HashMap<String, usize>,
    scenarios: HashMap<String, u32>,
    pub goal_stage: String,
    pub goal_scenario: i64,
}

/// The shared table, read once.
pub fn shared() -> &'static Shared {
    static SHARED_TABLE: OnceLock<Shared> = OnceLock::new();
    SHARED_TABLE.get_or_init(|| Shared::parse(SHARED).expect("ap/shared.json is valid"))
}

impl Shared {
    pub fn parse(text: &str) -> Option<Shared> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let galaxies: Vec<Galaxy> = v
            .get("galaxies")?
            .as_array()?
            .iter()
            .map(|g| Some(Galaxy { internal: g.get("internal")?.as_str()?.to_string(), name: g.get("name")?.as_str()?.to_string(), world: g.get("world")?.as_u64()? as u32 }))
            .collect::<Option<_>>()?;
        let items = v.get("items")?.as_object()?.iter().map(|(k, id)| Some((k.clone(), id.as_i64()?))).collect::<Option<_>>()?;
        let scenarios = v.get("scenarios").and_then(|s| s.as_object()).map(|o| o.iter().filter_map(|(k, n)| Some((k.clone(), n.as_u64()? as u32))).collect()).unwrap_or_default();
        let by_internal = galaxies.iter().enumerate().map(|(i, g)| (g.internal.clone(), i)).collect();
        Some(Shared {
            game: v.get("game")?.as_str()?.to_string(),
            galaxies,
            items,
            item_base: v.get("item_base")?.as_i64()?,
            location_base: v.get("location_base")?.as_i64()?,
            per_galaxy: v.get("locations_per_galaxy")?.as_i64()?,
            by_internal,
            scenarios,
            goal_stage: v.pointer("/goal/stage")?.as_str()?.to_string(),
            goal_scenario: v.pointer("/goal/scenario")?.as_i64()?,
        })
    }

    /// The location of the star of this galaxy's scenario (from 1), if the galaxy is one of the game's.
    pub fn location_id(&self, stage: &str, scenario: i64) -> Option<i64> {
        let galaxy = *self.by_internal.get(stage)? as i64;
        (1..self.per_galaxy).contains(&scenario).then(|| self.location_base + galaxy * self.per_galaxy + scenario)
    }

    /// The galaxy and scenario of a location id.
    pub fn location_of(&self, id: i64) -> Option<(&str, i64)> {
        let offset = id.checked_sub(self.location_base)?;
        if offset < 0 {
            return None;
        }
        let galaxy = self.galaxies.get((offset / self.per_galaxy) as usize)?;
        let scenario = offset % self.per_galaxy;
        (scenario >= 1).then_some((galaxy.internal.as_str(), scenario))
    }

    /// How many scenarios (stars) a galaxy has, 0 when it is not one of the game's.
    pub fn scenario_count(&self, stage: &str) -> u32 {
        self.scenarios.get(stage).copied().unwrap_or(0)
    }

    /// An item's id by its name.
    pub fn item_id(&self, name: &str) -> Option<i64> {
        self.items.get(name).map(|n| self.item_base + n)
    }

    pub fn item_name(&self, id: i64) -> Option<&str> {
        self.items.iter().find(|(_, n)| self.item_base + **n == id).map(|(k, _)| k.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_table_is_read_and_ids_go_both_ways() {
        let s = shared();
        assert_eq!(s.game, "Super Mario Galaxy 2");
        assert_eq!(s.galaxies.len(), 49);
        let first = s.location_id("IslandFleetGalaxy", 1).unwrap();
        assert_eq!(s.location_of(first), Some(("IslandFleetGalaxy", 1)));
        let last = s.location_id("DimensionBigCastleGalaxy", 2).unwrap();
        assert_eq!(s.location_of(last), Some(("DimensionBigCastleGalaxy", 2)));
        assert_ne!(first, last);
        assert_eq!(s.location_id("NotAGalaxy", 1), None);
        assert_eq!(s.location_id("IslandFleetGalaxy", 0), None);
        assert_eq!(s.location_id("IslandFleetGalaxy", 100), None);
        assert_eq!(s.location_of(5_199_999), None);
        assert_eq!(s.location_of(first - 1), None);
        let star = s.item_id("Power Star").unwrap();
        assert_eq!(s.item_name(star), Some("Power Star"));
        assert!(s.item_id("Green Star").unwrap() != star);
        assert!(s.location_id(&s.goal_stage, s.goal_scenario).is_some());
    }

    #[test]
    fn every_galaxy_name_is_unique() {
        let s = shared();
        let mut names: Vec<&str> = s.galaxies.iter().map(|g| g.internal.as_str()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), s.galaxies.len());
    }
}
