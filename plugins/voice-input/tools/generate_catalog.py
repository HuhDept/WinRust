"""Regenerate pinned Vosk manifests from independently downloaded ZIPs.

Usage: python tools/generate_catalog.py --archives PATH [--check]
Archives must match models.json before any ZIP member is read.
"""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import stat
import zipfile

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "src/catalog_extra"


def digest(stream):
    h = hashlib.sha256()
    for chunk in iter(lambda: stream.read(1024 * 1024), b""):
        h.update(chunk)
    return h.hexdigest()


def literal(text):
    return json.dumps(text, ensure_ascii=False)


def generate(row, archive):
    if archive.stat().st_size != row["bytes"]:
        raise ValueError(f"Wrong archive size: {archive.name}")
    with archive.open("rb") as stream:
        if digest(stream) != row["sha256"]:
            raise ValueError(f"Wrong archive hash: {archive.name}")
    members = []
    seen = set()
    with zipfile.ZipFile(archive) as z:
        for entry in z.infolist():
            name = entry.filename
            prefix = row["archive"] + "/"
            if not name.startswith(prefix) or "\\" in name:
                raise ValueError(f"Unexpected path: {name}")
            relative = name[len(prefix):]
            if entry.is_dir():
                continue
            path = PurePosixPath(relative)
            if (not relative or path.is_absolute() or any(p in (".", "..") for p in path.parts)
                    or ":" in relative or relative in seen or stat.S_ISLNK(entry.external_attr >> 16)):
                raise ValueError(f"Unsafe member: {name}")
            seen.add(relative)
            with z.open(entry) as stream:
                members.append((relative, entry.file_size, digest(stream)))
    lines = ["use super::super::{File, Member};", "", "const MEMBERS: &[Member] = &["]
    for path, size, sha in sorted(members):
        lines.append(f"    Member {{ path: {literal(path)}, bytes: {size}, sha256: \"{sha}\" }},")
    lines += ["];",
        f"pub const FILE: File = File {{ name: {literal(row['archive'])}, sha256: {literal(row['sha256'])}, bytes: {row['bytes']}, members: MEMBERS }};", ""]
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--archives", type=Path, required=True)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    rows = json.loads((ROOT / "models.json").read_text(encoding="utf8"))
    output = {}
    modules = []
    models = ["use super::super::Model;", "", "pub const MODELS: &[Model] = &["]
    for row in rows:
        ident = row["id"]
        if not ident.isalpha() or not ident.isascii():
            raise ValueError("Invalid model ID")
        archive = args.archives / (row["archive"] + ".zip")
        source = generate(row, archive)
        if ident in ("ru", "en"):
            file = "FILE_0" if ident == "ru" else "FILE_1"
        else:
            module = "model_" + ident
            modules.append(f"pub mod {module};")
            output[module + ".rs"] = source
            file = f"extra::{module}::FILE"
        models.append(f"    Model {{ engine: Engine::Vosk, id: {literal(ident)}, file: {file}, languages: {literal(ident)}, mirror: {literal(row['mirror'])}, license: {literal(row['license'])} }},")
    models += [
        '    Model { engine: Engine::Whisper, id: "whisper-tiny", file: whisper_catalog::TINY, languages: "auto", mirror: "whisper", license: "MIT" },',
        '    Model { engine: Engine::Whisper, id: "whisper-base", file: whisper_catalog::BASE, languages: "auto", mirror: "whisper", license: "MIT" },',
    ]
    models.append("];")
    # This file is included by catalog_data, where Model is already in scope.
    output["models.rs"] = "\n".join(models[2:]) + "\n"
    output["mod.rs"] = "\n".join(modules) + "\n"
    if args.check:
        for name, content in output.items():
            if (OUT / name).read_text(encoding="utf8") != content:
                raise SystemExit(f"Generated file differs: {name}")
    else:
        OUT.mkdir(parents=True, exist_ok=True)
        for name, content in output.items():
            (OUT / name).write_text(content, encoding="utf8", newline="\n")


if __name__ == "__main__":
    main()
