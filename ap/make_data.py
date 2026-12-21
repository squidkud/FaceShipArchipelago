#!/usr/bin/env python3
"""Turns the output of `ap-dump` into the APWorld's `galaxy_data.json`.

    python ap/make_data.py ap-dump.json apworld/super_mario_galaxy_2/galaxy_data.json

One scenario of a galaxy is one star. The file says how many each of the 49 galaxies has, and keeps what the game's tables say about
the stars (their kinds, what they need) so that the logic can be written from it. Everything unknown is kept as the dump has it.
"""
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SHARED = json.loads((HERE / "shared.json").read_text(encoding="utf-8"))


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    dump = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    stages = dump["stages"]
    scenarios, rows, kinds = {}, {}, {}
    missing = []
    for galaxy in SHARED["galaxies"]:
        name = galaxy["internal"]
        if name not in stages:
            missing.append(name)
            continue
        numbers = sorted(r["ScenarioNo"] for r in stages[name])
        if numbers != list(range(1, len(numbers) + 1)):
            print(f"{name}: the scenarios are numbered {numbers}, not 1..n: send the dump so that this can be looked at")
            return 1
        scenarios[name] = len(numbers)
        # The game's own star titles are left out: only numbers and internal names are kept.
        rows[name] = [{k: v for k, v in r.items() if k not in ("ScenarioName", "AppearPowerStarObj")} for r in stages[name]]
        # What each star is, by scenario number: Normal, Hidden or Green, and the comet it needs if any.
        kinds[name] = {str(r["ScenarioNo"]): {"type": r["PowerStarType"], "comet": r["Comet"]} for r in stages[name]}
    if missing:
        print("not in the dump (is this the right disc?):", ", ".join(missing))
        return 1
    out = {"verified": True, "scenarios": scenarios, "kinds": kinds, "scenario_rows": rows, "tables": dump.get("tables", {})}
    Path(sys.argv[2]).write_text(json.dumps(out, indent=1), encoding="utf-8")
    total = sum(scenarios.values())
    print(f"{len(scenarios)} galaxies, {total} scenarios (stars) written to {sys.argv[2]}")
    if total != 242:
        print(f"note: the game is said to have 242 stars; the dump has {total}: send the dump so that the difference can be looked at")
    return 0


if __name__ == "__main__":
    sys.exit(main())
