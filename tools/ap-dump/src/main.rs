//! `ap-dump <folder with files/> <out.json>`: reads the player's own disc (as `sb4 extract` leaves it) and writes what the
//! Archipelago world needs to know about the game: each galaxy's scenarios (one per star) and the game's system tables
//! (what opens which galaxy, the order of the worlds, the Grand Stars).
//!
//! Nothing of the game's own content is kept beyond numbers and internal names; the file is meant to be sent along when
//! something does not match, and is read by `ap/make_data.py`.

use sb4_formats::archive::Archive;
use sb4_formats::bcsv::{self, Table, Value};
use serde_json::{Map, Value as Json, json};
use std::path::Path;
use std::process::ExitCode;

/// The columns whose names are known (from the community's documentation of the format, or from the game's own text); the
/// others are written as `h<hash>` and can be named later without asking for the disc again.
const KNOWN_COLUMNS: &[&str] = &[
    // ScenarioData
    "ScenarioName", "PowerStarId", "AppearPowerStarObj", "Comet", "LuigiModeTimer", "PowerStarType", "CometLimitTimer", "ScenarioNo",
    "ZoneName", "ZoneId", "Layer", "StarName", "ScenarioType",
    // GalaxyDataTable, GalaxyWorldOrderList, MarioFaceShipEventDataTable
    "GalaxyName", "CometAppearMedalNum", "GrandStarNo", "WorldNo", "EnName", "EventType", "FlagType", "StageName", "PowerStarNum",
    "WatchedEventNo", "ObjName",
    // GameEventValueTable
    "EventFlag", "Type", "SaveFlag", "Condition1", "Condition2", "Condition3", "Condition4", "GameEventFlagName", "EventValue", "Value",
    "GalaxyName", "ScenarioNo", "StarNum", "PowerStarNum", "FlagName", "Name",
];

fn column_name(hash: u32) -> String {
    KNOWN_COLUMNS.iter().find(|n| bcsv::name_hash(n) == hash).map(|n| n.to_string()).unwrap_or_else(|| format!("h{hash:08x}"))
}

fn dump_table(bytes: &[u8]) -> Option<Json> {
    let table = Table::decode(bytes)?;
    let hashes = table.column_hashes();
    let rows: Vec<Json> = (0..table.len())
        .map(|r| {
            let cells = table.row(r).unwrap_or(&[]);
            let mut row = Map::new();
            for (hash, cell) in hashes.iter().zip(cells) {
                let value = match cell {
                    Value::Int(v) => json!(v),
                    Value::Float(v) => json!(v),
                    Value::Text(s) => json!(s),
                };
                row.insert(column_name(*hash), value);
            }
            Json::Object(row)
        })
        .collect();
    Some(Json::Array(rows))
}

/// The paths (below `root`, with `/`) of the files in a folder, all levels.
fn list_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for entry in read.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.is_dir() {
            list_files(root, &path, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

fn run(folder: &Path, out: &Path) -> Result<(), String> {
    let stage_data = folder.join("files").join("StageData");
    let mut names: Vec<String> = std::fs::read_dir(&stage_data)
        .map_err(|e| format!("cannot read {}: {e} (give the folder that holds `files/`, as `sb4 extract` makes it)", stage_data.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    let mut stages = Map::new();
    for name in names {
        let path = stage_data.join(&name).join(format!("{name}Scenario.arc"));
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Some(archive) = Archive::open(bytes) else {
            eprintln!("{name}: the scenario archive cannot be read");
            continue;
        };
        let Some(file) = archive.find_suffix("ScenarioData.bcsv") else {
            eprintln!("{name}: no ScenarioData.bcsv");
            continue;
        };
        match dump_table(archive.bytes(file)) {
            Some(rows) => {
                stages.insert(name, rows);
            }
            None => eprintln!("{name}: ScenarioData.bcsv cannot be read"),
        }
    }
    // The system tables: every table of SystemDataTable.arc (and the other places the star counts are likely kept).
    let mut tables = Map::new();
    for rel in ["files/ObjectData/SystemDataTable.arc", "files/ObjectData/GameEventValueTable.arc"] {
        let Ok(bytes) = std::fs::read(folder.join(rel)) else { continue };
        let Some(archive) = Archive::open(bytes) else {
            eprintln!("{rel}: cannot be read");
            continue;
        };
        for file in archive.with_extension("bcsv") {
            if let Some(rows) = dump_table(archive.bytes(file)) {
                tables.insert(file.name().to_string(), rows);
            }
        }
    }
    // Everything about the game's events and flags (their names are what the save is told), wherever the archives are.
    let mut listing = Vec::new();
    list_files(&folder.join("files"), &folder.join("files"), &mut listing);
    listing.sort();
    for rel in &listing {
        let lower = rel.to_lowercase();
        let name = lower.rsplit('/').next().unwrap_or("");
        if !lower.ends_with(".arc") || !(name.contains("event") || name.contains("flag") || name.contains("faceship")) {
            continue;
        }
        let Ok(bytes) = std::fs::read(folder.join("files").join(rel)) else { continue };
        let Some(archive) = Archive::open(bytes) else { continue };
        for file in archive.with_extension("bcsv") {
            if let Some(rows) = dump_table(archive.bytes(file)) {
                tables.insert(format!("{rel}:{}", file.name()), rows);
            }
        }
    }
    if stages.is_empty() {
        return Err("no galaxy was found".into());
    }
    let galaxies = stages.keys().filter(|k| k.ends_with("Galaxy")).count();
    let json = json!({"format": 2, "stages": stages, "tables": tables, "files": listing});
    std::fs::write(out, serde_json::to_string_pretty(&json).unwrap()).map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    println!("{} stages ({galaxies} galaxies) and {} system tables written to {}", stages.len(), tables.len(), out.display());
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("usage: ap-dump <folder with files/> <out.json>");
        return ExitCode::from(2);
    }
    match run(Path::new(&args[0]), Path::new(&args[1])) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ap-dump: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_dumped_with_the_names_it_knows_and_hashes_for_the_rest() {
        let bytes = sb4_formats::bcsv::tests::build(
            &["GalaxyName", "GrandStarNo", "SomethingUnnamed"],
            &[vec![Value::Text("IslandFleetGalaxy".into()), Value::Int(-1), Value::Int(7)], vec![Value::Text("VsKoopaJrLv1Galaxy".into()), Value::Int(1), Value::Int(8)]],
        );
        let json = dump_table(&bytes).expect("a table");
        let rows = json.as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["GalaxyName"], "IslandFleetGalaxy");
        assert_eq!(rows[1]["GrandStarNo"], 1);
        let hash = format!("h{:08x}", bcsv::name_hash("SomethingUnnamed"));
        assert_eq!(rows[1][hash.as_str()], 8);
    }
}
