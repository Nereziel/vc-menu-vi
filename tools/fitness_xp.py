#!/usr/bin/env python3
"""Experimental offline Story Mode fitness-point test; never edits a live process.

Uses a separate checkout of Save Garage's engine to read/rebuild a decrypted JSAV.
Run without --xp to inspect; use --xp and --output to create a new save copy.
No automatic level, capacity, body shape, or stat-counter changes are made.
"""
import argparse
import json
from pathlib import Path
import re
import sys

SECTION = 0x46F14889
ROOT = ("$0x24d043f2", "$0x46f14889", "$0x45a134ec")
CHARACTER = {"lucia": "$0x149f1b42", "jason": "$0x6e3c5198"}
FIELDS = {
    "strength": ("$0x2c4379f2", "$0x6d5fdcac"),
    "cardio": ("$0x381bd0ae", "$0xbbacaf36"),
    "focus": ("$0xd3de8c6b", "$0x168792d9"),
    "strength-quarter": ("$0x2c4379f2", "$0x98a91935"),
}
MAX_LEVEL = {"strength": 4, "cardio": 3, "focus": 3, "strength-quarter": 4}
INT = re.compile(rb"(?:0|[1-9][0-9]*)")


def max_level(character, attribute):
    if character == "jason" and attribute.startswith("strength"):
        return 3
    return MAX_LEVEL[attribute]


def next_points(character, attribute, level, before, xp):
    """Bound the experiment without guessing the game's XP thresholds."""
    if not 1 <= xp <= 100:
        raise ValueError("XP per test must be 1..100 (tool limit, not a game threshold)")
    if not 0 <= level < max_level(character, attribute):
        raise ValueError("Level is out of range or already at the supported maximum")
    if not 0 <= before <= 2**31 - 1 - xp:
        raise ValueError("Point value is outside the safe integer range")
    after = before + xp
    if attribute == "strength-quarter" and (before // 4 != level or after // 4 != level):
        raise ValueError("Quarter-level test would cross a level boundary or the record is inconsistent")
    return after


def read_int(engine, section, character, key):
    start, end = engine.walk(section, *ROOT, CHARACTER[character], key)
    token = section[start:end]
    if not INT.fullmatch(token):
        raise ValueError(f"Expected a nonnegative integer for {character} {key}")
    value = int(token)
    if value > 2**31 - 1:
        raise ValueError("Integer outside signed 32-bit range")
    return start, end, value


def sample(engine, section, character, attribute):
    level_key, points_key = FIELDS[attribute]
    level = read_int(engine, section, character, level_key)[2]
    start, end, points = read_int(engine, section, character, points_key)
    return level, points, start, end


def patch(engine, original, character, attribute, xp):
    save = engine.Save(original)
    section = save.text(SECTION)
    level, before, start, end = sample(engine, section, character, attribute)
    after = next_points(character, attribute, level, before, xp)
    edited = section[:start] + str(after).encode("ascii") + section[end:]
    json.loads(edited)
    old_sections = list(save.secs)
    target_index = save.index(SECTION)
    old_sections[target_index] = edited
    save.set_text(SECTION, edited)
    output = save.build()
    verified = engine.Save(output)
    if list(verified.secs) != old_sections:
        raise ValueError("Rebuilt save changed an unexpected section")
    actual_level, actual_points, _, _ = sample(engine, verified.text(SECTION), character, attribute)
    if (actual_level, actual_points) != (level, after):
        raise ValueError("Point readback failed")
    return output, level, before, after


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine", required=True, type=Path, help="Save Garage checkout's engine directory")
    parser.add_argument("--input", required=True, type=Path, help="decrypted JSAV (keep the game closed)")
    parser.add_argument("--output", type=Path, help="new, nonexistent output save path")
    parser.add_argument("--character", choices=CHARACTER)
    parser.add_argument("--attribute", choices=FIELDS)
    parser.add_argument("--xp", type=int, help="positive point increment; omitted for inspection")
    args = parser.parse_args()
    if args.xp is None:
        if args.output is not None:
            parser.error("--output requires --xp")
    elif args.output is None or args.character is None or args.attribute is None:
        parser.error("--xp requires --output, --character and --attribute")
    if args.output is not None and (args.output.resolve() == args.input.resolve() or args.output.exists()):
        parser.error("Output must be a new file, never the input save")
    engine_path = args.engine.resolve()
    if not (engine_path / "featurelib.py").is_file():
        parser.error("--engine must point to a Save Garage engine checkout")
    sys.path.insert(0, str(engine_path))
    try:
        import featurelib as engine
        original = args.input.read_bytes()
        if args.xp is None:
            section = engine.Save(original).text(SECTION)
            for who in ([args.character] if args.character else CHARACTER):
                for attr in ([args.attribute] if args.attribute else FIELDS):
                    level, points, _, _ = sample(engine, section, who, attr)
                    print(f"{who} {attr}: stored level={level}, points={points}")
            return 0
        output, level, before, after = patch(engine, original, args.character, args.attribute, args.xp)
        # Exclusive create, including after the earlier existence check.
        with args.output.open("xb") as stream:
            stream.write(output)
        print(f"{args.character} {args.attribute}: {before} -> {after} points; stored level {level} unchanged")
        print(f"Verified save copy: {args.output}. Game progression/appearance NOT verified.")
        if args.attribute == "strength":
            print("Raw strength points are normally zero in the research saves; their gameplay effect is unknown.")
        return 0
    except Exception as exc:
        print(f"Fitness XP test failed: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
