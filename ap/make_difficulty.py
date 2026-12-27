#!/usr/bin/env python3
"""Builds `apworld/super_mario_galaxy_2/difficulty.json` from the sheet of the difficulty levels.

The sheet (https://docs.google.com/spreadsheets/d/197KNKaFVw_Te--0refuHChMA2M7nwp0pLu4POuemygc/edit) has one tab for the stars
(`ap/difficulty_stars.csv`) and one for the Comet Medals (`ap/difficulty_medals.csv`); each has a column for Beginner, Intermediate,
Advanced and Expert holding the forms the star (or the medal) needs: "Yoshi, Dash Pepper", or "—" for none. A cell that says
"— (Luigi uniquement)" needs no form but only Luigi can do it.

    python ap/make_difficulty.py
"""
import csv
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LEVELS = ["beginner", "intermediate", "advanced", "expert"]
FORMS = {"Bee Mushroom", "Boo Mushroom", "Spring Mushroom", "Fire Flower", "Rock Mushroom", "Cloud Flower", "Rainbow Star", "Yoshi",
         "Dash Pepper", "Blimp Fruit", "Bulb Berry", "Spin Drill"}


def cell(text: str):
    """The forms of a cell, and who can do it ('' for anyone, 'Luigi only')."""
    text = text.strip()
    who = "Luigi only" if "luigi uniquement" in text.lower() else ""
    if text.startswith("—") or text.startswith("-"):
        return [], who
    forms = [f.strip() for f in text.split(",") if f.strip()]
    for f in forms:
        if f not in FORMS:
            raise SystemExit(f"unknown form {f!r}")
    return forms, who


def main() -> None:
    shared = json.loads((ROOT / "ap" / "shared.json").read_text(encoding="utf-8"))
    by_name = {g["name"]: g["internal"] for g in shared["galaxies"]}
    out = {level: {"stars": {}, "medals": {}, "who": {}, "medal_who": {}} for level in LEVELS}
    with open(ROOT / "ap" / "difficulty_stars.csv", encoding="utf-8", newline="") as f:
        for row in csv.DictReader(f):
            internal = by_name[row["Galaxie"]]
            n = row["Étoile"]
            for level in LEVELS:
                forms, who = cell(row[level.capitalize()])
                if forms:
                    out[level]["stars"].setdefault(internal, {})[n] = forms
                if who:
                    out[level]["who"].setdefault(internal, {})[n] = who
    with open(ROOT / "ap" / "difficulty_medals.csv", encoding="utf-8", newline="") as f:
        for row in csv.DictReader(f):
            internal = by_name[row["Galaxie"]]
            remark = row.get("Remarque") or ""
            for level in LEVELS:
                forms, who = cell(row[f"Médaille : {level.capitalize()}"])
                # a remark like "Advanced et Expert : faisable seulement avec Luigi" names the levels where only Luigi can do it
                if "seulement avec Luigi" in remark and level.capitalize() in remark.split("seulement avec Luigi")[0].split(";")[-1]:
                    who = "Luigi only"
                if forms:
                    out[level]["medals"][internal] = forms
                if who:
                    out[level]["medal_who"][internal] = who
    target = ROOT / "apworld" / "super_mario_galaxy_2" / "difficulty.json"
    target.write_text(json.dumps(out, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    print("written", target)


if __name__ == "__main__":
    main()
