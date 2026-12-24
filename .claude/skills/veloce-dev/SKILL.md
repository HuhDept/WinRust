---
name: veloce-dev
description: How to change or extend the veloce bar in plugins/veloce (pills/modules, flyouts, palette and veloce.toml settings, live reload, renderer, launcher), and the working method it was built with. Use for any task in plugins/veloce, palette.toml or veloce.toml, such as "add a media pill", "new flyout", "fix the launcher", "change the bar's look", and when building a similar native Windows UI plugin in this repo from a spec.
---

# veloce: developing the bar

veloce is a floating bar for Windows: native Rust, Win32, D3D11, Direct2D, DirectWrite, DirectComposition, layout
with taffy. It runs in overlay mode next to Explorer. **It must never touch `Winlogon\Shell` or IFEO, and never
disable explorer.exe.** The story of how it was built, with the reasons for each decision, is in
`docs/veloce-how-it-was-built.md`; read it when a design choice here looks odd.

Repo rules from `AGENTS.md` that apply here, every time:
- Rust 1.85 (edition 2024): no let-chains (`if let … && …`), no APIs newer than 1.85 (`is_multiple_of` is out).
- Hand formatting, 4-space indent; never run `cargo fmt`. Match the lines around yours.
- Every visible text through `t!` / `tf!` with all 12 languages; unit tests see the Russian text.
- Look in `common/` (`winrust-common`) before writing a helper; topbar and rust-search often already solved it.
- Configurable shortcuts through `common::shortcuts`, not hardcoded keys.
- No `.unwrap()` in a window procedure or the render loop.

## 1. Work in this order

1. **Read first.** The file you will change, its neighbours, and how topbar (`plugins/topbar`) or rust-search does
   the same thing. Most veloce features were mostly reuse.
2. **Pure part first, with tests.** Decisions that need no Windows call (what text, which icon, where it goes, which
   rows, how it ranks) go in a module without `windows` imports, or a pure function in the feature's module.
3. **Windows glue last**, inside `#[cfg(windows)]` (a `mod sys` in the same file, or `popup.rs` / `renderer.rs` /
   `main.rs`'s `win` module). Keep it thin: read the system, call the pure part, draw.
4. **Check** (section 3), fix every warning, commit with a message that says why, push.
5. **Report honestly**: what changed, where it departs from the request and why, what was *not* verified on real
   Windows, what is next.

When a request is ambiguous and one reading is big or hard to undo (renaming "the project", moving settings
folders that users already have), measure both readings (grep counts, what breaks), do the safe one, and ask about
the other with the numbers.

## 2. Architecture you must fit into

```
config.rs  palette.rs  files.rs      settings: parse, defaults, find, live reload
modules.rs status.rs                 what each pill shows (pure + `sys` readers)
layout.rs  bar.rs                    where pills go (taffy) and the bar's scene
scene.rs                             Item list + hit areas; colours as Paint tokens
flyout.rs  calendar.rs  launcher.rs  flyout scenes and their pure logic
anim.rs                              Fade (120 ms) driven by a 16 ms timer
dock.rs  dockwin.rs                  the bottom dock: pure items/click/layout/scene + its window, windows, icons
shell.rs                             hiding the taskbar, appbar + work area, restore on every way out
keys.rs                              lone Win key -> launcher: pure WinKey state machine + low-level hook thread
tray.rs  traywin.rs                  tray icons: pure NOTIFYICONDATA parsing/list/click messages + our Shell_TrayWnd
notes.rs notif.rs                    notifications: pure list scene + UserNotificationListener reads (every 4 s)
quick.rs radio.rs                    quick settings (status pill opens it): pure scene/slider/network ranking/connection line + radios, WLAN list, \\.\LCD brightness
renderer.rs  popup.rs  main.rs       Windows only: drawing, flyout window, bar window and App state
```

Key ideas (details and code anchors in `reference.md`):

- **Everything drawn is a `Scene`.** Pure builders (`bar_scene`, `calendar_scene`, `system_scene`,
  `launcher_scene`) return items (`Fill`, `Stroke`, `Circle`, `Text`) in pixels plus `hits` (rect → `Action`).
  Colours are `Paint` tokens resolved by `Palette::paint`; never put literal colours in a builder. The renderer only
  draws scenes. A new visual = a new builder + tests on its scene, not new renderer code.
- **Each pill is its own window** (`PillWindow` in `main.rs`) drawing its part of the bar scene with an offset
  (`Renderer::draw_at`); all share one `Gpu`. A hidden host window owns the timers. Flyouts use
  `Renderer::standalone`.
- **Quick settings** (`quick.rs`, `radio.rs`): network/volume/battery pills open it. Radio and WLAN reads run on a
  thread into atomics; the flyout reads them each second. Sliders drag with SetCapture (`Flyout::drag`); their hit
  area is the track widened by the knob radius, so `drag_to` insets it back before `slider_value`.
- **Tray** (`traywin.rs`): veloce owns a hidden topmost "Shell_TrayWnd" so apps' Shell_NotifyIcon reaches it first, and
  hands every call on to Explorer's tray too (Explorer keeps all icons: nothing lost on a crash or a switch, balloons
  still show). Anything that looks for Explorer's taskbar must use `shell::explorer_tray()`, never FindWindow, or it
  finds ours. Never touch the app state from `tray_proc`: post `WM_APP_TRAY` instead.
- **Win key** (`keys.rs`): the hook runs on its own time-critical thread and only reads atomics; it posts
  `WM_APP_START`. Flyouts take the foreground with `winrust_common::fg::force`, not SetForegroundWindow.
- **Taking the taskbar's place** is `shell.rs`: hide the taskbar (auto-hide + `SW_HIDE`), register the host as an
  appbar, set the work area. Every way out restores it (`shell::sys::restore`: normal end, console Ctrl+C/close,
  panic hook, `WM_ENDSESSION`, `veloce --restore`). Anything new that changes system state must save the old value
  first and be undone in `restore`.
- **App state** is a `thread_local` `RefCell<Option<App>>`, reached through `with_app` (uses `try_borrow_mut`;
  a re-entered message gets default handling instead of a panic). The open flyout is reached through
  `with_flyout`; an action that ends the flyout sets `closing` instead of destroying it from inside the handler.
- **Idle must be free.** The clock timer re-arms just after the next whole second; the animation timer runs only
  while a `Fade` moves; the bar redraws only when a pill's content changes.
- **Settings are forgiving for users.** An unknown module name skips that pill with a warning; an unknown key
  rejects the whole file (`deny_unknown_fields`). While running, a broken file keeps the current settings; at
  startup it means defaults. Files are found by `files::candidates` (`.\name`, then `%ProgramData%\WinRust\name`)
  and re-read by `files::Watch` once the file has been unchanged for one tick.
- **The repo's `veloce.toml` must equal `Config::default()`** (a test checks it). Change both together.
- **Reuse shared code**: `winrust_common::{audio, apps, usage, launch, wlan_api}`, and `common/src/link.rs`
  (included by `#[path]` so it is testable on Linux). If topbar and veloce need the same *pure* rule, move it into
  `common/` and update `common/AGENTS.md`.
- **One flyout at a time**, placed by the pure `flyout::place`. It takes focus and closes on `WA_INACTIVE`, Esc, or
  a second click on its pill; a 400 ms guard stops the click that closed it from reopening it.

## 3. Checks (Linux machine, Windows program)

`.cargo/config.toml` sets `+crt-static` for all targets, so always pass `--target` (otherwise serde's derive fails
to build). `winrust-common` does not build on Linux; veloce depends on it only for `cfg(windows)`.

```bash
cargo test   -p veloce --target x86_64-unknown-linux-gnu
cargo clippy -p veloce --target x86_64-pc-windows-gnu --all-targets -- -D warnings
cargo clippy -p veloce --target x86_64-pc-windows-gnu --all-targets --release -- -D warnings
cargo build  -p veloce --target x86_64-pc-windows-gnu --release
```

- Cross-compiling needs `mingw-w64` (`apt-get install -y mingw-w64`) and `rustup target add x86_64-pc-windows-gnu`.
- If you changed `common/`, also run clippy for `-p winrust-common` (and `-p topbar` if it uses what you touched).
- The warning about the unknown lint `clippy::chunks_exact_to_as_chunks` comes from the workspace and is harmless.
- topbar's *release link* fails with the GNU toolchain (MSVC-only linker flags). That predates veloce; do not "fix" it.
- On Windows the repo's own check is `scripts\check.ps1 -p veloce`.
- A green build does not mean it works. Say what was not run on Windows, and name the risky parts (focus,
  click-through, font glyph code points, device loss).

Never start installers or replace system parts unless a person asks (see `AGENTS.md`, "Never without a person asking").

## 4. Recipes

Step-by-step recipes with the exact files and functions are in `reference.md`:

- add a module (pill)
- add a flyout, or a view inside one
- add a palette token or a setting
- read something new from Windows
- add visible text

## 5. Mistakes already made here (don't repeat)

| Symptom | Cause | Fix |
|---|---|---|
| serde derive fails on Linux | repo-wide `+crt-static` | pass `--target` |
| taffy alignment names don't exist | 0.17 renamed them; fields aren't `Option` | `JustifyContent::FLEX_START`, no `Some(..)` |
| `D2D_POINT_2F` not found | the windows crate uses `windows_numerics::Vector2 {X, Y}` | use that |
| `IF_TYPE_IEEE80211` not found | it lives in `NetworkManagement_IpHelper` | enable that feature |
| `WM_MOUSELEAVE` not found | not exported | `const WM_MOUSELEAVE: u32 = 0x2A3;` |
| clicks in the bar's gaps don't reach other apps | `HTTRANSPARENT` only passes to the same thread | one window per pill (`PillWindow`, shared `Gpu`) |
| bar draws without errors but nothing shows | a window region (`SetWindowRgn`) hides DirectComposition content | never use window regions on these windows |
| clicking a pill closes then reopens its flyout | deactivation runs before the click | the 400 ms `last_close` guard |
| dead-code lint on helpers used only by tests | built into the real binary | `#[cfg(test)]` |
| a scripted edit fails on text that's already there | the script assumed the file's old state | read the current file first; let edits fail loudly |

## Right-click menus

Veloce's menus (bar, dock, launcher rows) are the WinRust menu, `winrust_common::menu` (shared with rust-explorer):
build with `menu::item(m, id, glyph, label, checked)` / `menu::sep`, show with `menu::track(owner.0, m)`. The owner
window's proc must call `winrust_common::menu::message(hwnd.0, msg, lp.0)` first, before borrowing the app state (it is
borrowed while the menu is open), and return `LRESULT(1)` when it is true. `pill_proc` and the flyout's `wnd_proc` do.

## WinRust's desktop

`desk.rs`: `[bar] desktop = "winrust"` starts `rust-explorer --desktop` from `place()` (`desk::sync`) and ends it in
`desk::stop` (quit, switch to the Windows taskbar, console close, panic). It runs in a kill-on-close job object, so it
also ends when veloce is killed. A desktop veloce did not start is never touched.

## Running from a copy, sign-in, takeover

- `runcopy.rs`: veloce copies the newest `veloce.exe` of its build folder to `%LOCALAPPDATA%\Veloce\run\` and runs
  that copy (WinRust's desktop too), so Cargo can always rebuild. The build folder is `runcopy::sys::source_dir()`:
  use it, never `current_exe()`'s folder, to find WinRust programs built next to veloce. `VELOCE_NO_COPY=1` runs in
  place.
- A new veloce sends the registered message `WinRustVeloceQuit` to the running one and waits for it to end.
- "Start at sign-in" is the scheduled task `veloce` (`winrust_common::task`, no admin needed; the `Run` value only as a
  fallback), and `shell::sys::wait_for_taskbar` waits for Explorer first. A watcher process (`--watch <pid>`) restores the taskbar
  after an unclean end (exit code not 0, and no other veloce running).

## Launcher commands

`commands.rs` (pure, tested) finds Settings pages and actions for a query; `popup.rs` builds the entries
(`command_entries`, English keys plus `t!` names), mixes them into `results: Vec<Row>` (`Row::App` / `Row::Cmd`) and
runs them in `run_command`. A new action: a `Kind` and `Do` variant, an entry, and its arm in `run_command`.
- Answers (`calc.rs`): sums, percentages and unit conversions; the first row, Enter copies (`Do::Copy`).
- Files (`finder.rs`): asked from WinRust's search service on the "files" worker thread, debounced 150 ms; the answer
  comes back as `WM_APP_FILES` with the request number, and `Flyout::files_ready` adds them (`Row::File`). `/` = files
  only. `search()` asks only when the query changed; `compose()` builds the rows.
- Row actions (`actions.rs`): Tab swaps `results` for the row's actions (`Do::Act`) and keeps the row in
  `Flyout::acts`; `leave_acts()` composes the results again. Which actions a row gets is `actions::of`.

## Flyouts without a pill, posted work, Store apps

- A flyout no pill opens (clipboard history, `FlyoutKind::Clips`) is opened with pill index `usize::MAX` and an anchor
  in the middle of the bar (`App::open_clips`). Never index `layout.pills` with a flyout's `pill`.
- Code in a flyout's handlers runs inside `with_flyout`, while the flyout is taken out of the `App`: close it with
  `self.closing = true`, not `app.close_flyout`, and post anything that needs the focus back on another window to the
  host (`clips::sys::paste_later` → `WM_APP_PASTE`). `WM_APP` numbers in use: 1–5, 21, 30.
- Store apps on the dock are grouped by app id (`dock::Win::app`, read only for `dock::maybe_store` exes), never by
  exe: many share ApplicationFrameHost.exe. A Store item's `icon` is its app id, so its logo loads and Pin pins the id.
- The installer (`src/install/veloce.rs`) puts default settings in `%ProgramData%\WinRust`, read-only for the user:
  writes the user makes (pins) go to `%APPDATA%\WinRust` (`files::user_file`), which is read before ProgramData.
