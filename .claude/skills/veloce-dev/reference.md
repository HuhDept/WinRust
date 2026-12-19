# veloce recipes

Paths are under `plugins/veloce/src/` unless they start elsewhere. Function names are as of the launcher commit;
if one moved, search for it rather than guessing.

## Add a module (a new pill)

1. **`config.rs`**
   - Add a variant to `ModuleKind` with a doc comment, add it to `ModuleKind::ALL` and to `name()`.
   - Extra spellings go in the `match` at the top of `from_name` (as `"ram"` → `Memory`).
   - Settings for it: a struct with `#[serde(default, deny_unknown_fields)]` and a `Default`, a field in both
     `RawConfig` and `Config`, copied over in `Config::parse`.
   - Tests: the name parses, aliases parse, an unknown key in its table is an error.
2. **What it shows, pure:** a function that turns readings into text, icon and dot (see `clock_text`,
   `cpu_percent`, `load_paint` in `modules.rs`; `network_icon`, `volume_icon`, `battery_icon` in `status.rs`).
   Tests for each case, including "no reading" (`None`).
3. **Reading Windows:** in the `sys` part of `modules.rs` or `status.rs`.
   - Read only when the module is on the bar (`read_status` gets the module list; see `has(...)`).
   - Called once a second from `Sampler::tick`.
   - Fail soft: return `None` and let the pill hide or dim, never panic.
4. **The pill:** an arm in `Sampler::pill(kind, cfg)` returning `PillContent`.
   - Set `width_template` when the text changes width (numbers, clock), so the pill does not jitter.
   - Return `None` to hide the pill (battery on a desktop PC).
   - Icons are `Some((char, Paint))` from the icon font (Segoe Fluent Icons / MDL2 Assets): check the code point
     in Microsoft's published list and say in your report that it needs a look on Windows.
5. **Clicks and wheel:** `click_pill` and `wheel_pill` in `main.rs`.
   - Changing system state (as volume mute does) is followed by `status_changed()`, which reads again and redraws.
   - To open a flyout instead, map it in `flyout::for_module`.
6. **Defaults and docs:**
   - If it belongs on the default bar, change `Groups::default()` *and* the repo's `veloce.toml` (a test requires
     them equal).
   - Add it to the `# Modules:` comment in `veloce.toml`.
7. **Check** (SKILL.md section 3).

## Add a flyout, or a view inside one

1. `flyout.rs`
   - Add a `FlyoutKind` variant and map modules to it in `for_module`.
   - Write the view as plain data (`struct XView { … }`: strings and numbers already formatted), then a builder
     `x_scene(&XView, &Metrics, …) -> Scene` using `frame()` for the background and `Metrics` for sizes.
   - Everything clickable gets a `hits` entry with an `Action` (new variant in `scene.rs`).
   - Tests on the scene: texts present (`scene.texts()`), rows don't overlap, hits where expected, sizes stable.
2. Pure logic the view needs goes in its own module with tests (see `calendar.rs`, `launcher.rs`).
3. `popup.rs`
   - `Flyout::build` matches on `kind` and makes the view (texts through `t!`; widths through `app.measure_ui`).
   - State the view needs is a field on `Flyout`.
   - Actions go in `act`. An action that should close the flyout sets `self.closing = true`; never destroy the
     window from inside a handler.
   - Keys go in `WM_KEYDOWN` / `WM_CHAR`, and only for the kinds that use them (`if f.kind == FlyoutKind::…`).
   - Anything that changes once a second goes in `refresh`.
4. Slow work (starting apps, network calls) goes on a thread. Show a "loading" state and fill in on the next
   `refresh`, as the launcher does with `apps::cached()`.

## Add a palette token or a setting

- **Colour:**
  - Add a field to `SurfaceTokens` or `TextTokens` and its default.
  - Add a `Paint` variant in `scene.rs`, and its arm in `Palette::paint`.
  - Add the key to the repo's `palette.toml`.
  - Builders use the `Paint`, never the colour.
- **Size:** goes in `LayoutTokens`. Add a fallback in `Palette::sanitize` so zero, negative or NaN can't break
  the layout.
- **Live reload:** `App::reload` rebuilds fonts, layout and renderer, so a new token needs nothing more, unless
  it changes something cached at startup. Check `reload` in `main.rs`.

## Read something new from Windows

- Check first:
  - `common/src` (`audio`, `apps`, `usage`, `launch`, `wlan_api`, `link`, `power`);
  - topbar's version (`plugins/topbar/src/status.rs`, `notif.rs`, media code), whose comments name the bugs it
    fixes;
  - rust-search (`plugins/rust-search/src/bin/rs-launcher.rs`) for starting apps.
- Add only the `windows` crate features you need to `plugins/veloce/Cargo.toml`.
- A DLL that some Windows editions lack is delay-loaded on MSVC builds (see `build.rs`, `/DELAYLOAD`). A function
  that only newer Windows has is looked up at run time (`GetProcAddress`), as `GetNetworkConnectivityHint` is.
- COM: the UI thread is an STA set up in `main`. A new thread that calls COM calls `CoInitializeEx` itself (see
  `launch_row` in `popup.rs`).

## Add visible text

```rust
t!("Поиск приложений", "Search apps", ja: "アプリを検索", pt: "Pesquisar apps", zh: "搜索应用", tw: "搜尋應用程式",
    ko: "앱 검색", cs: "Hledat aplikace", es: "Buscar aplicaciones", de: "Apps suchen",
    fr: "Rechercher des applications", tr: "Uygulama ara")
```

Russian first, then English, then all ten others. `tf!` takes format arguments (`common/AGENTS.md`). Tests
compare against the Russian text.

## Commit and report

- **One feature per commit**, and it must build on its own. Message: `veloce: <what>`, then a paragraph on why
  and anything non-obvious. End with the attribution lines the session gives.
- **Report:**
  - what the user can now do;
  - settings with an example;
  - where it departs from the request and why;
  - what was not run on Windows, and what most needs a look there;
  - the natural next step.
