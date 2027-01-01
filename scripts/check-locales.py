#!/usr/bin/env python3
"""Validate locales/*.toml and locales/*/*.toml catalogs against en.toml (ADR-0002)."""
from __future__ import annotations

import argparse
import sys
import tomllib
from pathlib import Path


def extract_placeholders(text: str) -> tuple[int, set[str]]:
    """Return (positional_count, named_placeholders) or raise ValueError on bad braces."""
    positional = 0
    indexed_max = 0
    named: set[str] = set()
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if ch == "{":
            if i + 1 < n and text[i + 1] == "{":
                i += 2
                continue
            end = text.find("}", i + 1)
            if end == -1:
                raise ValueError(f"unclosed '{{' in {text!r}")
            inner = text[i + 1 : end]
            name = inner.split(":", 1)[0]
            if name == "":
                positional += 1
            elif name.isdigit():
                indexed_max = max(indexed_max, int(name) + 1)
            else:
                named.add(name)
            i = end + 1
        elif ch == "}":
            if i + 1 < n and text[i + 1] == "}":
                i += 2
                continue
            raise ValueError(f"unmatched '}}' in {text!r}")
        else:
            i += 1
    return max(positional, indexed_max), named


def load_catalog(path: Path) -> dict[str, str]:
    raw = path.read_text(encoding="utf-8-sig")
    data = tomllib.loads(raw)
    out: dict[str, str] = {}
    for k, v in data.items():
        if not isinstance(v, str):
            raise ValueError(f"{path.name}: key {k!r} must map to a string, got {type(v).__name__}")
        out[k] = v
    return out


def collect_lang_files(locales_dir: Path) -> dict[str, list[Path]]:
    """Group root locales/<lang>.toml and locales/<crate>/<lang>.toml by language stem."""
    grouped: dict[str, list[Path]] = {}
    for path in sorted(locales_dir.glob("*.toml")):
        grouped.setdefault(path.stem, []).append(path)
    for subdir in sorted(p for p in locales_dir.iterdir() if p.is_dir()):
        for path in sorted(subdir.glob("*.toml")):
            grouped.setdefault(path.stem, []).append(path)
    return grouped


def load_merged_catalog(
    locales_dir: Path, paths: list[Path]
) -> tuple[dict[str, str], list[str]]:
    merged: dict[str, str] = {}
    errors: list[str] = []
    for path in paths:
        rel = path.relative_to(locales_dir).as_posix()
        try:
            cat = load_catalog(path)
        except Exception as exc:
            errors.append(f"{rel}: {exc}")
            continue
        for k, v in cat.items():
            if k in merged:
                errors.append(f"{rel}: duplicate key {k!r} across locale files")
                continue
            merged[k] = v
    return merged, errors


def check_locales(locales_dir: Path) -> tuple[list[str], list[str]]:
    """Return (errors, coverage_lines)."""
    errors: list[str] = []
    coverage: list[str] = []

    grouped = collect_lang_files(locales_dir)
    en_paths = grouped.pop("en", [])
    if not en_paths:
        return [f"missing canonical catalog: {locales_dir / 'en.toml'}"], []

    en, en_errors = load_merged_catalog(locales_dir, en_paths)
    errors.extend(en_errors)
    if not en:
        return errors or ["en.toml: catalog is empty"], []

    en_ph: dict[str, tuple[int, set[str]]] = {}
    for k, v in en.items():
        try:
            en_ph[k] = extract_placeholders(v)
        except ValueError as exc:
            errors.append(f"en.toml[{k}]: {exc}")

    total = len(en)
    for stem in sorted(grouped):
        cat, cat_errors = load_merged_catalog(locales_dir, grouped[stem])
        errors.extend(cat_errors)

        for k, v in cat.items():
            if k not in en:
                errors.append(f"{stem}.toml: unknown key {k!r} (not in en.toml)")
                continue
            try:
                got = extract_placeholders(v)
            except ValueError as exc:
                errors.append(f"{stem}.toml[{k}]: {exc}")
                continue
            if k in en_ph and got != en_ph[k]:
                errors.append(
                    f"{stem}.toml[{k}]: placeholder mismatch (expected {en_ph[k]}, got {got})"
                )

        present = sum(1 for k in en if k in cat)
        pct = (present / total) * 100.0
        coverage.append(f"{stem}: {present}/{total} ({pct:.1f}%)")

    return errors, coverage


def main() -> int:
    parser = argparse.ArgumentParser(description="Validate WinRust locale catalogs.")
    parser.add_argument(
        "--dir",
        type=Path,
        default=Path(__file__).resolve().parent.parent / "locales",
        help="Path to the locales/ directory",
    )
    args = parser.parse_args()
    errors, coverage = check_locales(args.dir)
    for line in coverage:
        print(line)
    for err in errors:
        print(f"ERROR: {err}", file=sys.stderr)
    if errors:
        print(f"check-locales: {len(errors)} error(s)", file=sys.stderr)
        return 1
    print(f"check-locales: ok ({len(coverage)} catalogs checked, 0 errors)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
