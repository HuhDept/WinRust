# ADR-0002: Compile-Time Locale Catalogs for UI Localization

Status: Implemented
Date: 2026-12-31

## Context

WinRust currently supports 15 UI languages in `common/src/i18n.rs` (`En`, `Ru`, `Ja`, `Pt`, `Zh`, `Cs`, `Es`, `De`, `Fr`, `Tr`, `ZhTw`, `Ko`, `Uk`, `Ar`, `Pl`). Almost all UI strings are embedded inline in Rust source via `t!` (4,076 calls) and `tf!` (670 calls) across 15 plugins, with the largest concentration in `rust-settings` (1,207), `topbar` (1,006), `rust-explorer` (555), and `rtaskmgr-win32` (473). Static table strings live separately in `common/src/tables.rs` (1,270 lines).

This inline macro approach worked well for 2-3 languages, but at 15 languages and 4,746 call sites it causes recurring maintenance problems:

* **Massive diffs and merge conflicts**: Adding a new language or updating translations touches hundreds of `.rs` files across every plugin, causing language PRs to conflict with feature and bug-fix PRs within hours.

* **Silent coverage drift**: `t!` and `tf!` only require Russian and English arms; every other language is optional and silently falls back to English. Coverage has drifted widely (for example, `de` at 4,732 and `pl` at 4,726 vs. `ko` at 2,310 and `cs` at 1,362), with automated checks only for Chinese (`scripts/check-zh-cn.py`, `scripts/check-zh-tw.py`).

* **High barrier for translators**: Non-Rust contributors cannot translate a single file; they must edit Rust macro syntax inside source files.

* **Split sources of truth and ad-hoc pluralization**: Strings are split between `t!`/`tf!`, `common/src/tables.rs`, and plugin-local helpers (such as custom plural match blocks in `rust-search`).

## Decision

1. **One catalog file per language under `locales/`**: Store UI translations outside Rust source in flat, human-readable per-language catalog files (for example, `locales/en.toml`, `locales/ru.toml`, `locales/it.toml`), keyed by stable namespaced IDs (for example, `topbar.settings.no_lang_label`). English (`locales/en.toml`) is the canonical key set and fallback.

2. **Zero-dependency compile-time codegen in `common`**: Add a small `build.rs` in `common` (no runtime i18n crate such as `fluent-bundle`, and no external locale files shipped in the installer) that parses `locales/*.toml` at build time and emits static Rust lookup tables (`&'static str`) and typed key enums. Format strings keep compile-time argument checking, and binary size and runtime lookup cost stay comparable to the current macros.

3. **Keep existing language detection and process sync**: Retain `%ProgramData%\WinRust\lang.txt`, `GetUserDefaultUILanguage()` default detection, and the `HWND_BROADCAST` reload mechanism in `common/src/i18n.rs`.

4. **Incremental migration without breaking open PRs**: Keep `t!` and `tf!` working during the transition. Introduce the catalog lookup macros (`tr!` / `trf!`) alongside them so new strings can use catalogs immediately, and migrate existing plugins one at a time (starting with `common/src/tables.rs`, `rust-settings`, and `topbar`) via an automated extraction script once the PR queue is quiet.

5. **Single CI coverage and placeholder check**: Add a lightweight `scripts/check-locales.py` script that validates every `locales/<lang>.toml` against `locales/en.toml` for duplicate keys, unknown keys, and mismatched `{}` / named placeholders, and prints per-language completion percentages without blocking unrelated feature PRs.

6. **Centralize plural helpers**: Move repeated Slavic/Arabic/East Asian plural selection logic into a small shared helper in `common::i18n` instead of duplicating `match (n % 10, n % 100)` blocks per plugin.

## Consequences

* Adding or fixing a language becomes a single-file PR (`locales/<lang>.toml`) that never conflicts with Rust code changes.

* Feature PRs only add new keys to `locales/en.toml` (and optionally `ru.toml`); missing translations in other languages are tracked automatically by `scripts/check-locales.py` and fall back to English cleanly.

* No new third-party runtime dependencies or installer files are introduced, preserving WinRust's small native binaries and fast startup.

* Catalogs are organized per crate under `locales/<crate>/<lang>.toml` (plus `locales/tables/<lang>.toml` for static tables). All plugins and `common/src/tables.rs` are migrated, and the legacy `t!`/`tf!` macros have been removed.
