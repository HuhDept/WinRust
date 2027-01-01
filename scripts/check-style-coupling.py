"""Style-coupling guardrail: prevent new direct `Style::<Variant>` checks outside declarative presets.
New code must query `common::style::resolved()` / `resolved_bar()` capabilities instead of matching
on `Style::*` variants. Existing references are tracked in `ALLOWLIST` (non-increasing ratchet).
Test files (`tests/`, `tests.rs`, `*_tests.rs`), `#[cfg(test)]` blocks, comments, and strings are excluded.
Usage: python -X utf8 scripts/check-style-coupling.py [--self-test]
"""
from pathlib import Path
import argparse
import os
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SCAN_DIRS = ('common', 'plugins', 'src')
STYLE_VARIANT = re.compile(
    r'\bStyle::(?:Normal|Terminal|Dock|Tiling|Road|Ruby|Win98|Win7Dark|Win7'
    r'|Win11Light|Win11Dark|Mac|Sakura|Lagoon|Caelestia'
    r'|WinXpClassic|Win7Classic|Win8Classic|Win81Classic|Win10Classic|Win11Classic)\b'
)
TEST_ITEM_OPEN = re.compile(r'\s*(?:pub(?:\([^)]*\))?\s+)?(?:mod|fn)\s+\w+')

# Ratchet allowlist: path -> maximum allowed occurrences of `Style::<Variant>` in non-test code.
# Entries may only decrease (remove once 0). Never add new files here; resolve via `ThemePreset` instead.
ALLOWLIST = {
    # Declarative style system internals in winrust-common
    'common/src/style/mod.rs': 91,          # enum definition, ALL, name/title/legacy helpers
    'common/src/style/presets.rs': 21,      # declarative Style -> ThemePreset table
    'common/src/style/bar.rs': 1,           # legacy tiling_top() compatibility helper
    'common/src/style/own.rs': 2,           # OwnStyle::Fixed serialization/default
    'common/src/style/resolve.rs': 1,       # resolve fallback bridge
    'common/src/style/themes.rs': 1,        # Theme default style
    # Preset selectors, gallery previews, and isolated legacy fallbacks
    'plugins/rust-settings/src/look.rs': 1,                 # Oxid light/dark gallery swatch
    'plugins/topbar/src/fly/menus/desktop.rs': 5,           # folder-style desktop menu fallback
    'plugins/topbar/src/geometry.rs': 1,                    # legacy mac() helper
    'plugins/topbar/src/notify_ui/preview_export.rs': 1,    # offline Lagoon preview fixture
    'plugins/topbar/src/notify_ui/preview_v5_4.rs': 1,      # offline Lagoon preview fixture
    'plugins/topbar/src/settings/reset.rs': 1,              # reset theme to Style::Normal
    'plugins/view-bar-spotify/src/theme.rs': 2,             # standalone widget fallback theme
}


def strip_comments_and_strings(lines):
    """Replace `//`, nested `/* */`, and string/char literals with spaces while keeping line count."""
    out, block_depth, in_raw = [], 0, None
    for s in lines:
        buf, j, n = [], 0, len(s)
        while j < n:
            if in_raw is not None:
                pos = s.find(in_raw, j)
                if pos == -1:
                    break
                j, in_raw = pos + len(in_raw), None
                buf.append(' ')
                continue
            if block_depth > 0:
                if s.startswith('/*', j):
                    block_depth += 1; j += 2
                elif s.startswith('*/', j):
                    block_depth -= 1; j += 2; buf.append(' ')
                else:
                    j += 1
                continue
            if s.startswith('//', j):
                break
            if s.startswith('/*', j):
                block_depth = 1; j += 2
                continue
            ch = s[j]
            if ch == '"':
                k = j - 1
                while k >= 0 and s[k] == '#':
                    k -= 1
                if k >= 0 and s[k] == 'r':
                    end = '"' + '#' * (j - 1 - k)
                    pos = s.find(end, j + 1)
                    if pos == -1:
                        in_raw = end
                        break
                    j = pos + len(end); buf.append(' ')
                    continue
                j += 1
                while j < n:
                    if s[j] == '\\':
                        j += 2; continue
                    if s[j] == '"':
                        j += 1; break
                    j += 1
                buf.append(' ')
                continue
            if ch == "'" and j + 2 < n:
                if s[j + 1] != '\\' and s[j + 2] == "'":
                    j += 3; buf.append(' '); continue
                if j + 3 < n and s[j + 1] == '\\' and s[j + 3] == "'":
                    j += 4; buf.append(' '); continue
            buf.append(ch); j += 1
        out.append(''.join(buf))
    return out


def block_end(clean_lines, start):
    """Closing line index for the `{ ... }` block opened at or after `start`."""
    depth, started = 0, False
    for i in range(start, len(clean_lines)):
        for ch in clean_lines[i]:
            if ch == '{':
                depth += 1; started = True
            elif ch == '}':
                depth -= 1
                if started and depth == 0:
                    return i
    return None


def prod_lines(text):
    """Return `(line_no, cleaned_line)` pairs excluding inline `#[cfg(test)]` `mod`/`fn` blocks."""
    raw = text.splitlines()
    clean = strip_comments_and_strings(raw)
    kept, i, n = [], 0, len(raw)
    while i < n:
        if raw[i].strip() == '#[cfg(test)]':
            j = i + 1
            while j < n and (raw[j].strip() == '' or raw[j].strip().startswith('#[')):
                j += 1
            if j < n and TEST_ITEM_OPEN.match(raw[j]):
                end = block_end(clean, j)
                if end is not None:
                    i = end + 1
                    continue
        kept.append((i + 1, clean[i]))
        i += 1
    return kept


def count_variants(text):
    """Return `(total_count, [(line_no, match), ...])` of `Style::<Variant>` in non-test code."""
    hits = [(ln, m.group(0)) for ln, line in prod_lines(text) for m in STYLE_VARIANT.finditer(line)]
    return len(hits), hits


def is_test_file(rel):
    parts = rel.split('/')
    return 'tests' in parts[:-1] or parts[-1] == 'tests.rs' or parts[-1].endswith('_tests.rs')


def evaluate_counts(counts, allowlist):
    """Check `{rel: count}` against `allowlist`. Returns `(errors, notes)`."""
    errors, notes = [], []
    for rel, count in sorted(counts.items()):
        limit = allowlist.get(rel, 0)
        if count > limit:
            kind = f'exceed allowlist limit {limit}' if rel in allowlist else 'in non-allowlisted file'
            errors.append(f'{rel}: {count} Style::<Variant> ref(s) {kind}; query resolved()/resolved_bar() instead')
        elif rel in allowlist and count < limit:
            notes.append(f'note: {rel} dropped from {limit} to {count}; tighten ALLOWLIST')
    for rel in sorted(allowlist):
        if rel not in counts:
            notes.append(f'note: {rel} has 0 refs now; remove from ALLOWLIST')
    return errors, notes


def self_test():
    assert count_variants('fn f(s: Style) -> bool { s == Style::Win7 }\n')[0] == 1
    assert count_variants(
        'fn ok() -> bool { true }\n#[cfg(test)]\nmod tests {\n  fn t() { let _ = Style::Win98; }\n}\n'
    )[0] == 0
    assert count_variants(
        '#[cfg(test)]\nfn helper(s: Style) -> bool { s == Style::Tiling }\n'
    )[0] == 0
    assert count_variants(
        '/// Style::Dock\n/* Style::Win7 /* Style::Caelestia */ */\nconst S: &str = "Style::Ruby";\n'
        'const R: &str = r#"Style::Lagoon"#;\n'
    )[0] == 0
    assert len(evaluate_counts({'plugins/foo/src/bar.rs': 1}, {'plugins/ok.rs': 2})[0]) == 1
    assert len(evaluate_counts({'plugins/ok.rs': 3}, {'plugins/ok.rs': 2})[0]) == 1
    errs, notes = evaluate_counts({'plugins/ok.rs': 1}, {'plugins/ok.rs': 2})
    assert not errs and len(notes) == 1
    print('style-coupling self-test: OK')
    return 0


def main():
    parser = argparse.ArgumentParser(description='Guardrail against direct Style::<Variant> coupling')
    parser.add_argument('--self-test', action='store_true', help='run built-in unit checks and exit')
    if parser.parse_args().self_test:
        return self_test()

    counts, scanned = {}, 0
    for base in SCAN_DIRS:
        base_dir = ROOT / base
        if not base_dir.is_dir():
            continue
        for dirpath, dirnames, filenames in os.walk(base_dir):
            dirnames[:] = [d for d in dirnames if d not in ('target', '.git', 'node_modules', 'vendor')]
            for fname in sorted(filenames):
                if not fname.endswith('.rs'):
                    continue
                path = Path(dirpath) / fname
                rel = path.relative_to(ROOT).as_posix()
                if is_test_file(rel):
                    continue
                scanned += 1
                total, _ = count_variants(path.read_text(encoding='utf-8', errors='replace'))
                if total:
                    counts[rel] = total

    errors, notes = evaluate_counts(counts, ALLOWLIST)
    for note in notes:
        print(note)
    for err in errors:
        print(f'ERROR: {err}')
    print(f'style-coupling: scanned {scanned} file(s), {len(counts)} allowlisted ({sum(counts.values())} ref(s)), {len(errors)} error(s)')
    return 1 if errors else 0


if __name__ == '__main__':
    sys.exit(main())
