# How the veloce bar was built

These notes walk through how the veloce bar (`plugins/veloce`) went from a spec to seven commits: what was decided
at each step, why, what went wrong, and the habits behind it. It was written for a developer who wants to learn the
process, not just the result. It is not a user guide; that belongs in the README once veloce is installable.

| Commit | What it added |
|---|---|
| `e355c4b` | The first bar: one window, three pills, D3D11 + Direct2D + DirectComposition, palette, layout |
| `4443fbc` | Renamed `seelen-bar` to `veloce` |
| `55bb598` | Modules you choose in `veloce.toml` (launcher, clock, date, cpu, memory) |
| `418d97c` | Live reload of `palette.toml` and `veloce.toml` |
| `0b54048` | Hover fades; flyout windows (calendar, system) |
| `83eccf0` | Network, volume and battery pills; topbar's network rule moved to `common/` |
| `1515dfa` | App launcher flyout |

In total about 4,400 lines across 27 files, of which 4,269 are the 15 files in `plugins/veloce/src/`.

---

## 1. Before writing any code: read, then find the conflicts

The first request was only "look at `claude.md` and `claude_code_implementation_spec.md`". Two documents described
the goal; the repo's own `AGENTS.md` described the rules. The useful work at that point was not summarising either
one but **putting them side by side and listing where they disagree**:

- `claude.md` described folders (`crates/common`, `crates/renderer`, `crates/daemon`) that do not exist. The repo
  uses `common/` and `plugins/*`. The spec already said `plugins/`, so the spec won.
- `AGENTS.md` sets rules the spec did not mention: Rust 1.85 (no let-chains), hand formatting (never `cargo fmt`),
  every visible text through `t!`/`tf!` in 12 languages, shortcuts through `common::shortcuts`, "look in `common/`
  before writing a helper".
- The development machine was Linux; the program is Windows only.
- "Seelen UI" is someone else's product name.

**Habit:** when you are handed a spec inside an existing codebase, the codebase's conventions are part of the spec
even if nobody wrote them into it. Find the disagreements *before* you start, say which side you will follow and
why, and let the person overrule you. Ten minutes here saves a rewrite later.

## 2. The constraint that shaped everything: Windows code, Linux machine

`winrust-common` does not build on Linux, and none of the Direct2D code does either. So the question became: *how
do I get real confidence about code I cannot run?* Three answers, used together for the whole project:

1. **Cross-compile.** Install `mingw-w64` and build for `x86_64-pc-windows-gnu`. `cargo clippy -D warnings` and
   `cargo build --release` for that target catch type errors, wrong API names and lint problems in the Windows code.
   It does not prove the program works, but it proves it is the program you meant to write.
2. **Split pure logic from Windows calls.** Every decision that does not need Windows (where a pill goes, which
   icon to show, what text a clock shows, which month grid to draw, how a search ranks) lives in a module with no
   `windows` imports and has unit tests that run on Linux. The Windows part only reads the system and draws.
   `AGENTS.md` asks for this ("keep logic that needs no Windows call in small pure modules with tests"); being
   on Linux made it a necessity.
3. **Be explicit about what was not verified.** Every summary said "nobody has run it on Windows yet" and named the
   riskiest parts (focus on flyouts, click-through in the gaps, icon code points). A green build is not a working
   program, and saying so keeps trust.

A repo detail bit early: `.cargo/config.toml` sets `+crt-static` for every target, which breaks proc-macros
(serde's derive) on a host build. The fix is to always pass `--target`:

```bash
cargo test   -p veloce --target x86_64-unknown-linux-gnu
cargo clippy -p veloce --target x86_64-pc-windows-gnu --all-targets -- -D warnings
cargo build  -p veloce --target x86_64-pc-windows-gnu --release
```

**Habit:** when you cannot test the real thing, change the *shape* of the code so most of it can be tested, and
narrow the untested part to thin glue. Then say out loud what remains untested.

## 3. Commit 1: the first bar

The spec asked for `palette.rs`, `layout.rs`, `renderer.rs`, `main.rs`. Order of work:

1. **Pure modules first, with tests.** `palette.rs` (hex parsing, loading, defaults) and `layout.rs` (three pills
   with taffy, a point-in-pill test). These are cheap to get right and everything else depends on them.
2. **Renderer second.** D3D11 device (hardware, then WARP as a fallback) → DXGI swap chain made *for composition*
   (premultiplied alpha, so the bar can be translucent) → Direct2D device context drawing into it → DirectComposition
   visual attached to the window. Each object that DirectComposition needs must stay alive as long as the window,
   so they are fields of `Renderer`, not locals.
3. **Window and messages last.**

Decisions worth noting, because each one departed from the spec for a reason:

- **Clicks in the gaps.** The spec said "return `HTTRANSPARENT` outside the pills". That only passes clicks to
  windows *of the same thread*, so clicks would not reach other apps. The first fix was a window region equal to
  the union of the pill rectangles. **That hid the whole bar on a real PC**: the first Windows run drew every frame
  without an error and showed nothing, and a debug trace plus a switch to turn the region off (`VELOCE_NO_REGION`)
  proved the region was the cause. A window region and DirectComposition content (`WS_EX_NOREDIRECTIONBITMAP`) do not
  mix. The fix that stuck: every pill is a window of its own, all sharing one GPU device, so the gaps belong to no
  window at all. Lessons: check what an API really promises (the documented behaviour of `HTTRANSPARENT` is narrower
  than its name); and when something fails silently on a machine you cannot reach, add tracing and a switch for the
  suspect, so one run tells you the answer.
- **Esc quits in release too.** The bar has no taskbar button and no close button; without Esc the only way out is
  Task Manager.
- **Grayscale text.** ClearType needs an opaque background; on a transparent surface Direct2D falls back anyway, so
  the code asks for grayscale explicitly instead of getting it by surprise.
- **No `.unwrap()` in the window procedure or render loop** (a `claude.md` rule). App state lives in a
  `thread_local! RefCell<Option<App>>`, reached through `with_app`, which uses `try_borrow_mut`: if a message arrives
  while the state is borrowed (Windows does re-enter window procedures), it gets default handling instead of a panic.

## 4. Commit 2: the rename, and scoping a vague request

"I want this project to be named veloce" could mean the bar or the whole repo. Before acting, a grep showed the
scale: "WinRust" appears about 2,100 times in 227 files, including settings folders on users' machines
(`%ProgramData%\WinRust\`). Renaming those would make existing installs lose their settings.

So the rename did the clearly intended, cheap, safe part (the new plugin) and then *asked* about the expensive,
risky part, with the numbers and the risk. The follow-up question ("so only the bar is different?") showed the
ambiguity was real.

**Habit:** when a request is ambiguous, measure both readings. Do the reversible one, and bring the other back with
facts, not just a question.

## 5. Choosing what to build next

When asked "what other features could we redo", the answer was a table of the reference product's features set
against **what already exists in this repo** (topbar already had media, notifications, network, tiling-ish snap…).
That turned "build everything" into "draw existing logic in the new style", and gave an order where each step makes
the next one easier:

1. configurable modules (otherwise every new pill is a code change),
2. live reload (makes styling fast),
3. flyouts (calendar, media and quick settings all need them),
4. status pills, launcher, then the bigger items.

**Habit:** order work by dependency and by what it unblocks, not by what is most fun or most visible.

## 6. Commit 3: configurable modules

- **Data model first.** `config.rs` has `ModuleKind` (an enum, with aliases like `ram` → `memory`), `Groups` (left,
  centre, right lists) and per-module settings. Serde does the parsing.
- **Two kinds of mistakes, handled differently.** An unknown *module name* (`"weather"`) is skipped with a warning
  and the rest still shows: one typo should not blank the bar. An unknown *settings key* (`[clok]`) fails the whole
  file (`deny_unknown_fields`), because silently ignoring a misspelt key is worse: the user thinks they set
  something and nothing happens.
- **Layout generalised** from exactly three pills to any number per group. The centre group stays centred on the
  screen whatever the sides hold, which taffy gives you with three equal flex slots.
- **A test that the shipped file equals the defaults.** `veloce.toml` in the repo must parse to `Config::default()`,
  so the example file and the code can never drift apart.
- **Redraw only on change.** A clock without seconds redraws once a minute; the timer re-arms itself just after the
  next whole second. An idle bar should cost nothing.

## 7. Commit 4: live reload

The obvious tools (`ReadDirectoryChangesW`, a watcher crate) mean a new thread and new failure modes. The bar
already wakes once a second for the clock, so it simply checks the modification time and size of the two files on
that tick. A few `stat` calls per second cost nothing.

Two details that matter more than the mechanism:

- **Wait for the file to settle.** Editors save in steps; reading mid-save gives a half file. A change applies only
  after the file has been unchanged for one full tick.
- **A broken edit keeps the current settings.** At startup, a broken file means defaults; while running, it means
  "keep what you have". Otherwise one typo while editing makes the bar snap to defaults and back.

The decision logic (`files::settle`, `Watch`) is pure and tested; only reading the file times touches the OS.

**Habit:** before adding a mechanism, look for one you already have. And think about the *in-between* states (half
saved, temporarily broken), not just "old file" and "new file".

## 8. Commit 5: flyouts, and the refactor that made them cheap

The first renderer drew pills directly. A calendar is a different picture, and a system panel another. Instead of
three drawing paths, the drawing was split in two:

- **`scene.rs`**: a scene is a list of items (`Fill`, `Stroke`, `Circle`, `Text`) in pixels, with colours as
  *palette names* (`Paint::Accent`), plus a list of clickable areas (`hits`, each with an `Action`).
- **Builders** (`bar_scene`, `calendar_scene`, `system_scene`, later `launcher_scene`) are pure functions that
  return a scene. They have tests: "today is circled", "the month name is clickable", "rows don't overlap".
- **The renderer** only knows how to draw a scene.

This is the single most valuable refactor in the project: every later feature (status pills, launcher) was just a
new builder. It also made the code testable on Linux, because the tests can inspect the scene instead of pixels.

Other decisions:

- **Fades** are a small `Fade` struct (from, to, start time, eased progress). A 16 ms timer runs *only while
  something is moving* and stops itself.
- **One flyout at a time**, placed under its pill and shifted to stay on the monitor (pure `flyout::place`, tested).
- **Closing on outside click** uses focus: the flyout takes focus and closes when it loses it (`WA_INACTIVE`).
- **The double-click trap.** Clicking the pill of an open flyout first deactivates the flyout (closing it) and then
  delivers the click to the pill (reopening it). A 400 ms guard after closing breaks that loop. This came from
  thinking through the message order, not from a crash; it is the kind of bug you find by tracing events on paper.
- **Calendar maths** (`calendar.rs`) is written by hand and tested (leap years, weekday of the 1st, month grid),
  while the first weekday and month names come from the user's locale.

**Habit:** when the second "kind of thing" appears, find the common shape and extract it. Do it at the second case,
not the fifth; by then every copy has drifted.

## 9. Commit 6: status pills, and reusing instead of rewriting

Topbar already read network, volume and battery, with fixes for real bugs reported over time (the code references
issues #174, #318, #340, #360, #390, #555). Rewriting that would re-introduce those bugs. So:

- Reading was copied *in approach*, and the shared pieces were used directly: Core Audio through
  `winrust_common::audio`, WLAN through `winrust_common::wlan_api()`.
- The **pure rule for which network icon to show** moved from `plugins/topbar/src/link.rs` to `common/src/link.rs`,
  with `common/AGENTS.md` updated. Topbar changed by one line. Veloce includes the file by path
  (`#[path = "../../../common/src/link.rs"]`) so its tests still run on Linux, where `winrust-common` does not build.
- `wlanapi.dll` is delay-loaded on MSVC builds (in `build.rs`) and functions that only newer Windows has are looked
  up at run time, so the program still starts on Windows Server without Wi-Fi.
- Icons come from the Windows icon font (Segoe Fluent Icons, falling back to Segoe MDL2 Assets), so no image files.

**Habit:** old code that looks clumsy often encodes bug fixes. Read the history and the issue references before
replacing it. When two programs need the same rule, move it to the shared place and test it once.

## 10. Commit 7: the launcher

Again, most of it existed: `winrust_common::apps` (the installed app list and the ranking Start and rust-search
use), `usage` (launch counts), `launch::program`. rust-search's `rs-launcher` showed the launch order that works
even when Explorer is not the shell (activate Store apps by id, else run the program the id names, else the shell).

What was new:

- `launcher.rs`, pure and tested: typing, Backspace and Ctrl+Backspace (word delete), moving the selection with
  wrap-around, "most used" ordering for an empty query.
- `launcher_scene`: search field with caret, up to 8 rows, selected and hovered row, a message for "loading" and
  "no apps found".
- One small addition to `common`: `apps::cached()`, to read the list *without waiting* for it to load. The flyout
  shows "Loading apps…" and fills in on the next tick, instead of freezing the UI thread.
- Launching runs on its own thread: starting a Store app can take a moment, and the UI must not stall.
- A `closing` flag: an action inside the flyout's handler cannot destroy the flyout while the handler still holds
  it, so it sets a flag and `with_flyout` closes it after the handler returns. This is the same re-entrancy concern
  as `with_app`, applied one level down.

## 11. The working loop, every step

1. Read the code you will touch, and the code next to it (`AGENTS.md`, `common/`, how topbar did it).
2. Write the pure part and its tests; run them.
3. Write the Windows glue.
4. `clippy -D warnings` for Windows, debug and release; release build; tests again.
5. Fix every warning (they are errors in this repo), commit with a message that says *why*, push.
6. Summarise honestly: what was done, what changed from the spec and why, what was not verified, what is next.

## 12. Mistakes made along the way, and what they teach

None of these were dramatic, but each is typical:

| What went wrong | Cause | Lesson |
|---|---|---|
| serde derive failed to build on Linux | the repo's `+crt-static` applies to host builds | read the repo's build config before blaming your code |
| taffy constants and fields did not compile | the API changed between versions (0.17 renamed alignments, fields stopped being `Option`) | read the docs of the *version you depend on*, not the one you remember |
| Windows API names were wrong (`D2D_POINT_2F`, `IF_TYPE_IEEE80211`'s module, `WM_MOUSELEAVE` missing) | the `windows` crate moves things between versions and features | let the compiler find them fast; search the crate source, do not guess repeatedly |
| `is_multiple_of` did not pass the lint for the minimum Rust version | it is newer than Rust 1.85 | know your MSRV; a newer local toolchain hides this |
| Test-only helpers triggered dead-code lints | they were compiled into the real build | mark them `#[cfg(test)]` |
| First push got 403 | the session had no GitHub access | infrastructure errors are not code errors: report, don't work around |
| An edit script stopped on an import already present | the script assumed the file's state | check the current state before a scripted edit; make edits fail loudly (they did, which is good) |
| Topbar's release build fails with the GNU toolchain | MSVC-only linker flags; existed before this work | separate "I broke it" from "it was already like that", and say which |

## 13. Habits worth copying

- **Read before you write.** Most of the time on each step went to reading `common/`, topbar and rust-search. Most
  features turned out to be 70 % reuse.
- **Pure core, thin shell.** Decisions in testable functions; OS calls at the edges.
- **Design for the in-between states:** half-saved files, re-entrant messages, a click that closes and reopens,
  a list that has not loaded yet, a device that was unplugged.
- **Fail soft for users, loud for developers.** One bad module name skips one pill; a bad key is reported; nothing
  crashes the bar. Warnings show in a debug build.
- **Make idle free.** Timers that stop themselves, redraws only on change.
- **Small commits with reasons.** Each commit is one feature and builds on its own, so any of them can be reviewed
  or reverted alone.
- **State what you did not verify.** It is the most useful sentence in a summary.
- **Ask about the expensive, irreversible things; just do the cheap, reversible ones.**

## 14. What is still open

- Nothing has run on real Windows. The checklist is in the last summary: drawing, click-through in gaps, flyout
  focus (typing into the launcher without clicking first), launching desktop and Store apps, icons, volume wheel,
  live reload, and `scripts\check.ps1 -p topbar` after the `link.rs` move.
- Not built yet: workspace and media pills, notifications, tray, quick settings, a launcher hotkey through
  `common::shortcuts`, one bar per monitor, hiding over fullscreen apps, reserving screen space, installer entries,
  README mentions.
