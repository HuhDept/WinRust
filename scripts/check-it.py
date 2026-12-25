"""Check Italian strings, format arguments, key bindings and static tables without launching Windows."""
from pathlib import Path
import re
import runpy
import sys

ROOT = Path(__file__).resolve().parents[1]
# Use the same literal syntax as the other translation checks.
shared = runpy.run_path(str(ROOT / "scripts/check-zh-tw.py"))
CALL, ARM, STRING = (shared[k] for k in ("CALL", "ARM", "STRING"))


def check():
    for folder in ("src", "common/src", "plugins", "ReShell"):
        for path in (ROOT / folder).rglob("*.rs"):
            if "target" in path.relative_to(ROOT).parts:
                continue
            src = path.read_text(encoding="utf-8")
            if path == ROOT / "common/src/lib.rs":
                src = src.split("#[cfg(test)]\nmod tests")[0]
            for m in CALL.finditer(src):
                if src[src.rfind("\n", 0, m.start()) + 1:m.start()].lstrip().startswith("//"):
                    continue
                it = [value for key, value in ARM.findall(m[3]) if key == "it"]
                en = m[2]
                if len(it) != 1 or it[0] == '""':
                    yield f"{path.relative_to(ROOT)}: missing or duplicate Italian translation for {en}"
                elif shared["placeholders"](it[0]) != shared["placeholders"](en):
                    yield f"{path.relative_to(ROOT)}: format mismatch for {en}"
                elif it[0].split(r"\t")[1:] != en.split(r"\t")[1:]:
                    yield f"{path.relative_to(ROOT)}: shortcut mismatch for {en}"

    actions = (ROOT / "common/src/shortcuts/catalog.rs").read_text(encoding="utf-8")
    for line in actions.split("actions! {", 1)[1].split("\n}", 1)[0].splitlines():
        fields = re.findall(STRING, line)
        if fields and (len(fields) < 10 or fields[9] == '""'):
            yield f"Missing Italian shortcut label for {fields[0]}"

    source = (ROOT / "common/src/tables.rs").read_text(encoding="utf-8")
    entries = source.split("Lang::It => match en {", 1)[1].split("_ => return None", 1)[0]
    keys = set(re.findall(r"^\s*(" + STRING + r') => "[^"]+', entries, re.M))
    for english in set(re.findall(r"^\s*(" + STRING + r') => "', source, re.M)) - keys:
        yield f"Missing Italian table translation for {english}"

    groups = [
        ("src/main.rs", "const PLUGINS:", 1),
        ("common/src/style/glass.rs", "pub const START_LINKS:", 2),
        ("src/install/wintools_links.rs", "pub(crate) const WT_LINKS:", 1),
        ("plugins/topbar/src/main.rs", "const WINX_TOOLS:", 1),
        ("plugins/topbar/src/main.rs", "const WINX_POWER:", 1),
        ("plugins/topbar/src/emoji.rs", "const CATS:", 1),
        ("plugins/rust-search/src/run.rs", "pub const KNOWN:", 2),
        ("plugins/wintools/src/gui/mod.rs", "const TOOLS:", 2),
        ("plugins/oxid-settings/src/accent.rs", "const ACCENTS:", 1),
    ]
    for name, marker, index in groups:
        table = (ROOT / name).read_text(encoding="utf-8").split(marker, 1)[1].split("\n];", 1)[0]
        for line in table.splitlines():
            fields = re.findall(STRING, line)
            if len(fields) > index and fields[index] not in keys:
                yield f"{name}: Italian table entry missing for {fields[index]}"


if __name__ == "__main__":
    errors = list(check())
    for error in errors:
        print(error)
    print(f"{len(errors)} Italian translation errors")
    sys.exit(bool(errors))
