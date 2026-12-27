#!/usr/bin/env python3
"""Reads the star barriers of the world maps from the disc and writes the APWorld's `gates.json`.

    python ap/make_gates.py <folder of ObjectData> apworld/super_mario_galaxy_2/gates.json

Each world map (`ObjectData/WorldMap0<n>.arc`) is a graph of points (`PointLink.bcsv`, plus the earthen pipes of `PointParts.bcsv`)
with a galaxy on some points (`Galaxy.bcsv`) and a barrier (`StarCheckPoint`: the Power Stars it asks) on others. The file keeps:
  - `order`: the barriers, as [world, index in the world], in the order of the numbers of `vanilla`;
  - `vanilla`: what each barrier asks in the game;
  - `needs`: for each galaxy, the ways to it (sets of barriers that are enough);
  - `before`: for each galaxy, the galaxies nearer to the start of its map that its road goes by (they are to be cleared first);
  - `luma`: for a galaxy behind a Hungry Luma of the world map: `must` (every road has it) or `either` (a road without it exists too).
Only these numbers and the links between barriers and galaxies are kept, no other data of the disc.
"""
import collections
import itertools
import json
import struct
import sys
from pathlib import Path


def yaz0(d):
    if d[:4] != b"Yaz0":
        return d
    size = struct.unpack(">I", d[4:8])[0]
    out, p = bytearray(), 16
    while len(out) < size:
        code = d[p]
        p += 1
        for i in range(8):
            if len(out) >= size:
                break
            if code & (0x80 >> i):
                out.append(d[p])
                p += 1
            else:
                b1, b2 = d[p], d[p + 1]
                p += 2
                n, dist = b1 >> 4, ((b1 & 15) << 8 | b2) + 1
                if n == 0:
                    n = d[p] + 0x12
                    p += 1
                else:
                    n += 2
                for _ in range(n):
                    out.append(out[-dist])
    return bytes(out)


def rarc(path):
    d = yaz0(path.read_bytes())
    assert d[:4] == b"RARC", path
    base = 0x20
    _, _, nfiles, fofs, _, strofs = struct.unpack(">IIIIII", d[0x20:0x38])
    fdata = struct.unpack(">I", d[12:16])[0] + 0x20
    sofs, out = base + strofs, {}
    for i in range(nfiles):
        o = base + fofs + i * 0x14
        _, _, _, nameoff, dstart, size = struct.unpack(">HHHHII", d[o:o + 16])
        name = d[sofs + nameoff:d.index(b"\0", sofs + nameoff)].decode("latin1")
        if name not in (".", ".."):
            out[name] = d[fdata + dstart:fdata + dstart + size]
    return out


def name_hash(name):
    v = 0
    for c in name.encode("shift_jis"):
        v = (v * 31 + c) & 0xFFFFFFFF
    return v


def bcsv(d, names):
    n, fc, doff, esz = struct.unpack(">IIII", d[:16])
    wanted = {name_hash(x): x for x in names}
    fields = [struct.unpack(">IIHBB", d[16 + i * 12:28 + i * 12]) for i in range(fc)]
    rows = []
    for r in range(n):
        base, row = doff + r * esz, {}
        for h, mask, off, sh, typ in fields:
            if h not in wanted:
                continue
            if typ in (0, 3):
                v = (struct.unpack(">I", d[base + off:base + off + 4])[0] & mask) >> sh
            elif typ == 6:
                so = struct.unpack(">I", d[base + off:base + off + 4])[0]
                s0 = doff + n * esz
                v = d[s0 + so:d.index(b"\0", s0 + so)].decode("shift_jis", "replace")
            elif typ == 1:
                v = d[base + off:base + off + 32].split(b"\0")[0].decode("shift_jis", "replace")
            else:
                continue
            row[wanted[h]] = v
        rows.append(row)
    return rows


def galaxy_point(galaxy_table, row):
    # the point of a galaxy: the column whose name is not known to us, found by its hash (a counted index)
    return row["Point"]


def main():
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    folder, out = Path(sys.argv[1]), Path(sys.argv[2])
    order, vanilla, needs, luma, before = [], [], {}, {}, {}
    for world in range(1, 8):
        files = rarc(folder / f"WorldMap0{world}.arc")
        links = bcsv(files["PointLink.bcsv"], ["PointIndexA", "PointIndexB"])
        parts = bcsv(files["PointParts.bcsv"], ["PartsTypeName", "PointIndex", "PartsIndex", "Param00"])
        # the point of a galaxy is a column that the game's code names by its hash only
        galaxies = bcsv(files["Galaxy.bcsv"], ["StageName", "PointIndexOfGalaxy"] ) if False else None
        raw = files["Galaxy.bcsv"]
        n, fc, doff, esz = struct.unpack(">IIII", raw[:16])
        fields = {struct.unpack(">IIHBB", raw[16 + i * 12:28 + i * 12])[0]: struct.unpack(">IIHBB", raw[16 + i * 12:28 + i * 12]) for i in range(fc)}
        _, _, poff, _, _ = fields[0x45FE346E]
        s0 = doff + n * esz
        galaxies = []
        for r in range(n):
            base = doff + r * esz
            so = struct.unpack(">I", raw[base + fields[name_hash("StageName")][2]:base + fields[name_hash("StageName")][2] + 4])[0]
            name = raw[s0 + so:raw.index(b"\0", s0 + so)].decode("ascii")
            galaxies.append((name, struct.unpack(">I", raw[base + poff:base + poff + 4])[0]))
        adj = collections.defaultdict(set)
        for l in links:
            adj[l["PointIndexA"]].add(l["PointIndexB"])
            adj[l["PointIndexB"]].add(l["PointIndexA"])
        for p in parts:
            if p["PartsTypeName"] == "EarthenPipe":
                adj[p["PointIndex"]].add(p["Param00"])
                adj[p["Param00"]].add(p["PointIndex"])
        gates = {p["PointIndex"]: (p["PartsIndex"], p["Param00"]) for p in parts if p["PartsTypeName"] == "StarCheckPoint"}
        warps = {p["PointIndex"]: p["Param00"] for p in parts if p["PartsTypeName"] == "WorldWarpPoint"}
        entry = ([pt for pt, to in warps.items() if to < world] or [0])[0]

        def reach(removed):
            seen, todo = {entry}, [entry]
            while todo:
                u = todo.pop()
                for v in adj[u]:
                    if v not in seen and v != removed:
                        seen.add(v)
                        todo.append(v)
            return seen

        first = len(order)
        for point, (index, need) in sorted(gates.items(), key=lambda kv: kv[1][0]):
            order.append([world, index])
            vanilla.append(need)
        ids = {point: first + i for i, (point, _) in enumerate(sorted(gates.items(), key=lambda kv: kv[1][0]))}
        # The ways to a galaxy: each is a set of barriers that is enough to go through (the roads can be passed from either side), and only
        # the sets that no smaller set of the list is part of are kept. [[]] is a galaxy with a road that has no barrier.
        points = sorted(gates)
        def reach_with(open_points):
            blocked = set(points) - set(open_points)
            seen, todo = {entry}, [entry]
            while todo:
                u = todo.pop()
                for v in adj[u]:
                    if v not in seen and v not in blocked:
                        seen.add(v)
                        todo.append(v)
            return seen
        lumas = {p["PointIndex"] for p in parts if p["PartsTypeName"] == "TicoRouteCreator"}

        def ways_to(point, luma_open):
            found = []
            for size in range(len(points) + 1):
                for combo in itertools.combinations(points, size):
                    ids_of = sorted(ids[g] for g in combo)
                    if any(set(f) <= set(ids_of) for f in found):
                        continue
                    seen, todo = {entry}, [entry]
                    blocked = (set(points) - set(combo)) | (set() if luma_open else lumas)
                    while todo:
                        u = todo.pop()
                        for v in adj[u]:
                            if v not in seen and v not in blocked:
                                seen.add(v)
                                todo.append(v)
                    if point in seen:
                        found.append(ids_of)
            return found

        for name, point in galaxies:
            if lumas:
                no, yes = ways_to(point, False), ways_to(point, True)
                kind = "must" if not no else ("either" if no != yes else "")
                if kind:
                    luma[name] = kind
            found = []
            for size in range(len(points) + 1):
                for combo in itertools.combinations(points, size):
                    ids_of = sorted(ids[g] for g in combo)
                    if any(set(f) <= set(ids_of) for f in found):
                        continue
                    if point in reach_with(combo):
                        found.append(ids_of)
            needs[name] = found
        # The galaxies before a galaxy (those nearer to the start on the map that every road to it goes by, and reached through barriers the
        # galaxy's own road passes as well): the roads open one galaxy after the other, so the one before must be cleared. A galaxy that a
        # road goes round (a branch that leads to the galaxy another way) is not one of them.
        depth, todo = {entry: 0}, [entry]
        while todo:
            u = todo.pop(0)
            for v in sorted(adj[u]):
                if v not in depth:
                    depth[v] = depth[u] + 1
                    todo.append(v)
        point_of = dict(galaxies)
        for name, point in galaxies:
            mine = [set(w) for w in needs[name]] or [set()]
            list_before = []
            for other, other_point in galaxies:
                if other == name or depth.get(other_point, 99) >= depth.get(point, 99):
                    continue
                if point in reach(other_point):
                    continue  # a road to the galaxy goes round it: it does not have to be cleared
                if any(set(w) <= m for w in (needs[other] or [[]]) for m in mine):
                    list_before.append(other)
            before[name] = list_before
    out.write_text(json.dumps({"order": order, "vanilla": vanilla, "needs": needs, "luma": luma, "before": before}, indent=1), encoding="utf-8")
    print(f"{len(order)} barriers, {len(needs)} galaxies written to {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
