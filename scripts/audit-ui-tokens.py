"""Inventory Rust UI literals, including tests and artwork. Run from any directory."""

import argparse
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PATTERNS = {
    "scaled": re.compile(r"\b(?:p|px|dp|s|scale)\(\d+\)"),
    "corner": re.compile(r"\brd\(\d+\)"),
    "rgb": re.compile(r"\b(?:rgb|RGB)\(\d+"),
    "type": re.compile(r"\b(?:body|bold|icon)\(\d+"),
    "GDI": re.compile(r"\bCreateFontW\("),
}


def inventory(directory):
    paths = sorted(directory.rglob("*.rs"))
    counts = dict.fromkeys(PATTERNS, 0)
    for path in paths:
        source = path.read_text(encoding="utf-8")
        for key, pattern in PATTERNS.items():
            counts[key] += len(pattern.findall(source))
    return [len(paths), *counts.values()]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--details", action="store_true", help="Show file counts for both apps and their shared UI")
    args = parser.parse_args()
    roots = [ROOT / "common/src", ROOT / "src/ui", ROOT / "ReShell/src"]
    roots.extend(sorted((ROOT / "plugins").glob("*/src")))
    roots.extend(sorted((ROOT / "plugins").glob("*/*/src")))
    rows = [(p.relative_to(ROOT).as_posix(), inventory(p)) for p in roots]
    if args.details:
        for folder in ("common/src/ui", "plugins/rust-settings/src", "plugins/rust-shortcuts/src"):
            base = ROOT / folder
            for path in sorted(base.rglob("*.rs")):
                source = path.read_text(encoding="utf-8")
                scores = [len(p.findall(source)) for p in PATTERNS.values()]
                if any(scores):
                    rows.append(("  " + path.relative_to(ROOT).as_posix(), [1, *scores]))
    width = max(len(name) for name, _ in rows)
    for name, counts in [("Source", ["files", *PATTERNS]), *rows]:
        print(name.ljust(width), *(str(n).rjust(7) for n in counts))


if __name__ == "__main__":
    main()
