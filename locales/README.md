# WinRust Locale Catalogs

See `docs/adr/0002-i18n-locale-catalogs.md`.

Each file is a flat TOML catalog (`"namespace.key" = "value"`) compiled into static Rust lookup tables by `common/build.rs`.

- Both `locales/<lang>.toml` and per-crate `locales/<crate>/<lang>.toml` are loaded and merged per language (duplicate keys across files fail validation).
- `en.toml` (merged across root and crate subdirectories) is the canonical key set and fallback for any missing key.
- Keep `{}` and named `{foo}` placeholders identical to `en.toml`.
- Validate changes with `python -X utf8 scripts/check-locales.py`.
