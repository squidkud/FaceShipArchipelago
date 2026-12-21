#!/usr/bin/env python3
"""Builds `super_mario_galaxy_2.apworld` from `apworld/super_mario_galaxy_2/`, with the shared table copied in.

    python ap/build_apworld.py [out folder]
"""
import shutil
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "apworld" / "super_mario_galaxy_2"


def main() -> int:
    shutil.copyfile(ROOT / "ap" / "shared.json", SRC / "shared.json")
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT
    target = out / "super_mario_galaxy_2.apworld"
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as z:
        for path in sorted(SRC.rglob("*")):
            if path.is_file() and "__pycache__" not in path.parts:
                z.write(path, Path("super_mario_galaxy_2") / path.relative_to(SRC))
    print("written", target)
    return 0


if __name__ == "__main__":
    sys.exit(main())
