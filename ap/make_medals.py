#!/usr/bin/env python3
"""The scenarios (stars) in which the Comet Medal of a galaxy can be taken, into `medal_scenarios.json`.

    python3 ap/make_medals.py <StageData folder> apworld/super_mario_galaxy_2/medal_scenarios.json

A scenario shows some layers of each zone of the galaxy (the columns of its row in the game's scenario table, named by the hash of the
zone's name: bit 0 is `LayerA`, bit 1 `LayerB`, ...); the objects of `Common` are always there. The medal is the object `TicoCoin`,
`TicoFatCoin` or `GliderCometMedalCage` of a zone's `ObjInfo`. Only the galaxies whose medal is found by that name are written (the others
have it by some other object: the APWorld then takes it that the medal is there in every scenario).
"""
import importlib.util
import json
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("make_gates", HERE / "make_gates.py")
mg = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mg)
MEDAL_OBJECTS = ("TicoFatCoin", "TicoCoin", "GliderCometMedalCage")


def tree(path):
    """All the files of an RARC, with their folders (`mg.rarc` keeps only the names)."""
    d = mg.yaz0(Path(path).read_bytes())
    assert d[:4] == b"RARC"
    base = 0x20
    ndir, dofs, _nfile, fofs, _strsz, strofs = struct.unpack(">IIIIII", d[0x20:0x38])
    fdata = struct.unpack(">I", d[12:16])[0] + 0x20
    sofs = base + strofs

    def name(o):
        return d[sofs + o:d.index(b"\0", sofs + o)].decode("latin1")

    dirs = []
    for i in range(ndir):
        o = base + dofs + i * 16
        _t, noff, _h, nf, first = struct.unpack(">4sIHHI", d[o:o + 16])
        dirs.append((name(noff), nf, first))
    files = {}

    def walk(i, prefix):
        _n, nf, first = dirs[i]
        for j in range(first, first + nf):
            o = base + fofs + j * 0x14
            fid, _h, flags, noff, dstart, size = struct.unpack(">HHHHII", d[o:o + 16])
            n = name(noff)
            if n in (".", ".."):
                continue
            if flags & 0x0200 or fid == 0xFFFF:
                walk(dstart, prefix + n + "/")
            else:
                files[prefix + n] = d[fdata + dstart:fdata + dstart + size]

    walk(0, "")
    return files


def main():
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    stages = Path(sys.argv[1])
    data = json.loads((HERE.parent / "apworld" / "super_mario_galaxy_2" / "galaxy_data.json").read_text(encoding="utf-8"))
    rows = data["scenario_rows"]
    zone_of = {f"h{mg.name_hash(p.name):08x}": p.name for p in stages.iterdir() if p.is_dir()}
    cache = {}

    def medal_layers(zone):
        if zone not in cache:
            arc = stages / zone / f"{zone}Map.arc"
            found = {}
            if arc.exists():
                for k, v in tree(arc).items():
                    parts = k.split("/")
                    if len(parts) == 4 and parts[1] == "Placement" and parts[3] == "ObjInfo":
                        if any(r.get("name", "") in MEDAL_OBJECTS for r in mg.bcsv(v, ["name"])):
                            found[parts[2]] = True
            cache[zone] = found
        return cache[zone]

    out = {}
    for galaxy, table in rows.items():
        columns = [c for c in table[0] if c.startswith("h") and c in zone_of]
        layers = {c: medal_layers(zone_of[c]) for c in columns}
        layers = {c: v for c, v in layers.items() if v}
        if not layers:
            continue
        out[galaxy] = sorted(
            r["ScenarioNo"] for r in table
            if any(layer == "Common" or (layer.startswith("Layer") and r.get(c, 0) >> (ord(layer[5]) - 65) & 1) for c, v in layers.items() for layer in v)
        )
    # What the player found by hand (`medal_greens.json`: the Green Stars of a galaxy, counted from 1, in which the medal can be taken):
    # the galaxies that are not found by name take every star that is no Green Star, and those Green Stars. The Grandmaster Galaxy has
    # it in its first star only.
    by_hand = json.loads((HERE / "medal_greens.json").read_text(encoding="utf-8"))
    for galaxy, greens in by_hand.items():
        kinds = data["kinds"][galaxy]
        green_numbers = sorted(int(n) for n, k in kinds.items() if k["type"] == "Green")
        plain = [int(n) for n, k in kinds.items() if k["type"] != "Green"]
        if galaxy == "DimensionBigCastleGalaxy":
            out[galaxy] = [1]
        else:
            out[galaxy] = sorted(plain + [green_numbers[i - 1] for i in greens])
    Path(sys.argv[2]).write_text(json.dumps(out, indent=1, sort_keys=True) + "\n", encoding="utf-8")
    print(f"{len(out)} galaxies with a medal found by name, written to {sys.argv[2]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
