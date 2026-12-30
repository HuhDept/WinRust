# WinRust Locale Catalogs

See `docs/adr/0002-i18n-locale-catalogs.md`.

Each file is a flat TOML catalog (`"namespace.key" = "value"`) compiled into static Rust lookup tables by `common/build.rs`.

- `en.toml` is the canonical key set and fallback for any missing key.
- Keep `{}` and named `{foo}` placeholders identical to `en.toml`.
- Validate changes with `python -X utf8 scripts/check-locales.py`.
