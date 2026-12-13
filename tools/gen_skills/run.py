"""Assemble all category modules, validate, and build the skills catalog."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import common
import cat1a, cat1b, cat2a, cat2b, cat3a, cat3b, cat4, cat5, cat6, cat7_bonus

MODULES = [cat1a, cat1b, cat2a, cat2b, cat3a, cat3b, cat4, cat5, cat6, cat7_bonus]


def main() -> int:
    skills = []
    for mod in MODULES:
        skills.extend(mod.SKILLS)

    errors = common.validate(skills)
    for e in errors:
        print("ERROR:", e)
    if errors:
        print(f"\n{len(errors)} validation errors — aborting")
        return 1

    total_subs = sum(len(s.subs) for s in skills)
    print(f"{len(skills)} skills, {total_subs} sub-skills")

    common.build(skills)
    return 0


if __name__ == "__main__":
    sys.exit(main())
