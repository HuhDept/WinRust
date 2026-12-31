"""ADR-0001 check: length of the Rust source files, excluding inline `#[cfg(test)]` test blocks.

Over 300 lines is a warning: look for a seam to split the file at. Over 500 lines is an error.

With --base (CI on a pull request) only the change itself is judged: a file fails when the change takes it over 500 lines
or makes a file already over 500 longer. A file that is too long on the base branch does not fail an unrelated change.
A moved file keeps its old length as the allowance; `git add` the move first, git does not see it otherwise.
Without --base every file is judged, and a file listed in GRANDFATHERED may shrink but not grow.
The generated/static data tables the ADR names are listed in TABLES.
Vendored sources under vendor/rust-glass/src/ are summarized as warnings only so their >500-line files stay visible.

Run from the repository root:  python -X utf8 scripts/check-adr-lines.py [--base origin/main] [--warn-only]
"""
from pathlib import Path
import argparse
import os
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
WARN = 300
LIMIT = 500

# ADR-0001 exception: static or generated data tables.
TABLES = {
    'common/src/tables.rs',
    'plugins/topbar/src/emoji_data.rs',
    'plugins/topbar/src/emoji_tw.rs',
}

# Files already over LIMIT when the check was added: the count they had then. They may shrink, not grow.
# Remove an entry once the file is at or below LIMIT.
GRANDFATHERED = {
    'plugins/view-bar-spotify/src/scene.rs': 708,
    'plugins/view-bar-spotify/src/widget.rs': 733,
}

MOD_OPEN = re.compile(r'\s*mod\s+\w+\s*\{')


def block_end(lines, start):
    """Index of the line closing the `{` block opened at or after `start`; None if the file ends first.
    Skips line and nested block comments, strings (with escapes and r#"..."# raw strings) and char literals."""
    depth = 0
    started = False
    comment = 0  # block comments and plain strings can span lines, so their state carries over
    in_string = False
    escaped = False
    i = start
    n = len(lines)
    while i < n:
        s = lines[i]
        j = 0
        while j < len(s):
            if comment:
                if s.startswith('/*', j):
                    comment += 1
                    j += 2
                elif s.startswith('*/', j):
                    comment -= 1
                    j += 2
                else:
                    j += 1
                continue
            if in_string:
                if escaped:
                    escaped = False
                elif s[j] == '\\':
                    escaped = True
                elif s[j] == '"':
                    in_string = False
                j += 1
                continue
            ch = s[j]
            if s.startswith('//', j):
                break
            if s.startswith('/*', j):
                comment = 1
                j += 2
                continue
            if ch == '"':
                # raw string: r"..." / r#"..."# (the r may follow b or c)
                k = j - 1
                hashes = 0
                while k >= 0 and s[k] == '#':
                    hashes += 1
                    k -= 1
                if k >= 0 and s[k] == 'r':
                    end = '"' + '#' * hashes
                    pos = s.find(end, j + 1)
                    while pos == -1:
                        i += 1
                        if i >= n:
                            return None
                        s = lines[i]
                        pos = s.find(end, 0)
                    j = pos + len(end)
                    continue
                in_string = True
                j += 1
                continue
            if ch == "'":
                # char literal '{' / '\'' / '\u{..}' is three or more chars; a lifetime like 'a is not
                if j + 2 < len(s) and s[j + 1] != '\\' and s[j + 2] == "'":
                    j += 3
                    continue
                if j + 3 < len(s) and s[j + 1] == '\\' and s[j + 3] == "'":
                    j += 4
                    continue
                j += 1
                continue
            if ch == '{':
                depth += 1
                started = True
            elif ch == '}':
                depth -= 1
                if started and depth == 0:
                    return i
            j += 1
        escaped = False  # a backslash at the end of a line continues the string; it escapes nothing on the next line
        i += 1
    return None


def code_lines(text):
    """Lines of `text` without the inline `#[cfg(test)] mod name { ... }` blocks."""
    lines = text.splitlines()
    kept = []
    i = 0
    n = len(lines)
    while i < n:
        if lines[i].strip() == '#[cfg(test)]':
            j = i + 1
            while j < n and (lines[j].strip() == '' or lines[j].strip().startswith('#[')):
                j += 1
            if j < n and MOD_OPEN.match(lines[j]):
                end = block_end(lines, j)
                if end is not None:
                    i = end + 1
                    continue
        kept.append(lines[i])
        i += 1
    return len(kept)


def is_test_file(rel):
    parts = rel.split('/')
    # integration tests (tests/*.rs) and test-only modules declared under #[cfg(test)] (foo_tests.rs, tests.rs)
    return 'tests' in parts[:-1] or parts[-1] == 'tests.rs' or parts[-1].endswith('_tests.rs')


def is_checked(rel):
    """Whether the limit applies to this path."""
    return rel.endswith('.rs') and not rel.startswith('vendor/') and rel not in TABLES and not is_test_file(rel)


def git(*args):
    """Output of a git command in the repository, None if it fails."""
    run = subprocess.run(['git', '-C', str(ROOT), *args], capture_output=True)
    return run.stdout.decode('utf-8', 'replace') if run.returncode == 0 else None


class Base:
    """The sources before the change: the commit where it branched off `ref`."""

    def __init__(self, ref):
        self.commit = (git('merge-base', ref, 'HEAD') or '').strip()
        if not self.commit:
            sys.exit(f'ADR-0001: no common commit with {ref}; fetch it first')
        # A moved file keeps the length it had under its old name, but not an exemption: a table, test or vendored file
        # moved to a path the limit applies to counts as new. So does a move with over half of the lines rewritten (git's -M).
        self.moved = {}
        for line in (git('-c', 'core.quotePath=false', 'diff', '--name-status', '-M', '--diff-filter=R', self.commit) or '').splitlines():
            _, old, new = line.split('\t')
            self.moved[new] = old

    def text(self, rel):
        """The file's text before the change, None if it is new to the check."""
        old = self.moved.get(rel, rel)
        return git('show', f'{self.commit}:{old}') if is_checked(old) else None


def report_vendor_summary():
    """Print a warnings-only summary of vendor/rust-glass/src/ files over WARN and LIMIT."""
    vendor_src = ROOT / 'vendor' / 'rust-glass' / 'src'
    if not vendor_src.is_dir():
        return
    over_warn = 0
    over_limit = []
    for path in sorted(vendor_src.rglob('*.rs')):
        rel = path.relative_to(ROOT).as_posix()
        if is_test_file(rel):
            continue
        count = code_lines(path.read_text(encoding='utf-8'))
        if count > WARN:
            over_warn += 1
        if count > LIMIT:
            over_limit.append((count, rel))
    if over_warn or over_limit:
        print(f'ADR-0001 (vendor/rust-glass/src, warnings only): {over_warn} file(s) over {WARN} lines, {len(over_limit)} over {LIMIT}')
        for count, rel in sorted(over_limit, reverse=True):
            print(f'  {rel}: {count} lines')


def warning(rel, message):
    # on GitHub the warning also shows up on the pull request's Files tab
    print(f'::warning file={rel}::{message}' if os.environ.get('GITHUB_ACTIONS') else f'warning: {message}')


def main():
    parser = argparse.ArgumentParser(description='ADR-0001: length of the Rust source files')
    parser.add_argument('--base', metavar='REF', help='judge only the change since it branched off REF')
    parser.add_argument('--warn-only', action='store_true', help='report files over the limit, but do not fail')
    args = parser.parse_args()
    base = Base(args.base) if args.base else None
    errors = 0
    long_files = 0
    over_limit = 0
    files = []
    for dirpath, dirnames, filenames in os.walk(ROOT):
        dirnames[:] = [d for d in dirnames if d not in ('target', '.git', 'node_modules') and not (d == 'vendor' and Path(dirpath) == ROOT)]
        files += [Path(dirpath) / f for f in filenames if f.endswith('.rs')]
    for path in sorted(files):
        rel = path.relative_to(ROOT).as_posix()
        if not is_checked(rel):
            continue
        text = path.read_text(encoding='utf-8')
        count = code_lines(text)
        if rel in GRANDFATHERED and count <= LIMIT:
            print(f'note: {rel} is at or below {LIMIT} lines now; remove it from GRANDFATHERED')
        if count <= WARN:
            continue
        if base:
            before = base.text(rel)
            if before is not None and before.splitlines() == text.splitlines():
                continue  # not part of this change
            allowed = code_lines(before) if before is not None else 0
        else:
            allowed = GRANDFATHERED.get(rel, 0)
        long_files += 1
        over_limit += count > LIMIT
        if count > max(LIMIT, allowed):
            grown = f', up from {allowed}' if allowed else ''
            message = f'{rel}: {count} lines{grown} (ADR-0001 limit is {LIMIT}); split it, or add the file to the ADR exceptions'
            if args.warn_only:
                warning(rel, message)
            else:
                print(message)
                errors += 1
        else:
            warning(rel, f'{rel}: {count} lines (ADR-0001 asks for {WARN} or fewer); consider splitting it at a real seam')
    result = f'{over_limit} of them over {LIMIT} (warnings only)' if args.warn_only else f'{errors} error(s)'
    scope = 'changed file(s)' if base else 'file(s)'
    print(f'ADR-0001: {long_files} {scope} over {WARN} lines, {result}')
    report_vendor_summary()
    return bool(errors)


if __name__ == '__main__':
    sys.exit(main())
