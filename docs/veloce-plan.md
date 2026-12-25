# Veloce: plan

What is built, what comes next, and ideas still being researched. The code is in `plugins/veloce`; how it was built is
in `docs/veloce-how-it-was-built.md`. Running veloce on Linux (RHEL as the example) is studied in `docs/veloce-linux.md`.

## Goals

1. **A shell you can run from the keyboard alone.** Every part of veloce can be reached and used without the mouse:
   the launcher and command bar first (Win, type, Enter), then the rest (see "Keyboard first" below).
2. **A shell that uses less power than Explorer** (a far goal). Veloce does as little as it can while nothing changes,
   and in the end Explorer does not run at all (the last section). See "Power" below.

## Built and tried on Windows

- Top bar of pills: launcher, clock, status (network, volume, battery in one pill), notifications, tray icons, memory.
  Modules, order and look come from `veloce.toml` and `palette.toml`, and changes apply while it runs.
- Takes the taskbar's place (Explorer keeps running); right-click menu to switch back to the Windows taskbar or quit.
- Bottom dock: pinned and open apps; a click starts, brings to the front or minimizes.
- Maximized windows stay between the bar and the dock (the reserved strips are put back if reset); the bar and
  dock hide for fullscreen apps (games, videos, F11) and stay when the desktop is in front.
- Launcher: app search with icons, Store apps with their own logos, dock pins written as an exe name (msedge.exe)
  with theirs, "Show all apps" grid. The Win key opens it.
  Before typing it lists the apps you start, then the dock's pins (WinRust's programs included, found by typing too).
- Quick settings: connection line, Wi-Fi / Bluetooth / airplane tiles, volume and brightness sliders, Wi-Fi networks.
- Notifications: count on the bar, list with dismiss and "Clear all".
- Tray icons with overflow and tooltips.
- Command bar, step 1: the launcher also finds Settings pages and veloce's actions (`commands.rs`). "wifi off",
  "bluetooth on", "vol 30", "mute", "bright 60", "lock", "restart" (Enter twice), "display", "update"; `>` lists actions
  only, `?` Settings pages only. Matched by English words and by the name in the user's language.
- Command bar, step 2: a calculator and unit conversion (`calc.rs`). "12*37", "2^10", "15% of 80", "5 km in miles",
  "100 f in c", "2 gb in mb"; the answer is the first row and Enter copies it; `=` asks for the calculator only.
- Command bar, step 3: files from WinRust's search service (`finder.rs`, rust-search's `rs.exe --serve`). Up to three
  files under the apps after two typed characters, 150 ms after the last key, on a worker thread; `/` lists files only.
  Enter opens the file. Without the service there are no files.
- Explorer's desktop icons under the bar move down when veloce takes the top of the screen (`deskicons.rs`).
- A program veloce starts comes to the front, also when veloce runs as administrator (its first new window is
  brought forward).
- Power buttons: lock, sign out, restart and shut down. Where the PC cannot sleep (a Hyper-V VM), Sleep is left out,
  as in Windows' own power menu.
- **Start at sign-in**, tried (right-click menu, "Start at sign-in"; `veloce --no-autostart` removes it): the
  scheduled task `veloce`, with normal rights (the `Run` value it used before started 3 min 41 s after sign-in on a PC
  with many startup programs); the `Run` value only when the task is refused. It waits for Explorer's taskbar first;
  Explorer keeps running. veloce always runs from a copy of the newest build
  in `%LOCALAPPDATA%\Veloce\run\` (WinRust's desktop too), so `cargo build` never meets a locked `veloce.exe`;
  `VELOCE_NO_COPY=1` runs it in place. A new veloce asks a running one to end first. A small watcher process gives
  the taskbar back when veloce ends without cleaning up (a crash, or ended from Task Manager). All tried. A start at sign-in writes its messages to `%LOCALAPPDATA%\Veloce\veloce.log`.
  Signed in without admin rights, a pinned Store app (Terminal) starts by its app id, and WinRust's desktop is
  started again when the screen's size or scale changes (a VM window that signs in at 1024x768).
- WinRust's desktop keeps its icons below the bar: its icon list no longer scrolls (it scrolled a bar's height down
  and drew the icons under the bar).
- Command bar, step 4: Tab on a row lists its actions (`actions.rs`): open, open with, run as administrator, pin or
  unpin, show in folder, copy path. Arrows and Enter pick one; Esc, Backspace, Tab or typing go back to the results.
- Right-click on a dock icon lists its open windows by title (the one in front ticked) and "New window": picking a
  window brings it forward. Plain menu rows, no live thumbnails, so nothing is drawn or kept in memory for previews.
- The taskbar is given back before a restart, shut down or sign out (veloce's own or Windows').
- Power buttons in the CPU / memory flyout: lock, sleep, sign out, restart, shut down (the last three ask twice).
- "Pin to dock" / "Unpin from dock" from a dock icon's or a launcher app's right-click menu.
- The bar's, the dock's and the launcher's right-click menus are WinRust's own menu (`winrust_common::menu`, shared
  with rust-explorer): rounded, in the WinRust colours, a glyph per row.
- `[bar] desktop = "winrust"` in `veloce.toml`: veloce starts WinRust's desktop (`rust-explorer --desktop`, with
  WinRust's right-click menu and the wallpaper) and ends it when it quits or switches to the Windows taskbar. Off by
  default.

## Built, not yet tried on Windows

- **Clipboard history with multi-paste** (Win+V, in place of Windows' own while veloce runs; or the launcher's
  "Clipboard" command, for a keyboard that sends no Win+V such as a Mac's in Mac keyboard mode): the last 25 texts copied,
  newest first. Enter (or a click) pastes one into the window that was in front; Space (or the box) ticks several and
  Enter pastes them together, one per line, in the order ticked (the box shows the number). P pins, Delete removes,
  "Clear all" keeps pins. In memory only; copies a password manager marks as private are never kept. Text only for now.
- Store apps on the dock: their windows are grouped by app id, not by exe (many belong to ApplicationFrameHost.exe),
  so Calculator and Notepad get an icon each with their own logo, and a pinned Store app (Terminal) gathers its
  windows. Right-click a running Store app → Pin to dock pins its app id.
- Installer: `plugin-launcher install veloce` (command line only; not together with topbar). Program Files\veloce, a
  Start menu shortcut, default settings in `%ProgramData%\WinRust` (pins you change go to `%APPDATA%\WinRust`), the
  sign-in task. `uninstall veloce` takes it all away and gives the taskbar back.
  All tried on a real PC: install, the start at sign-in (0.4 s after signing in, before Explorer), the menu item,
  uninstall.
- Sleep on a PC that can sleep.
- Win+1 … Win+9 (and Win+0) start or bring forward the dock's apps in order, as a click would; Win+A opens quick
  settings. The keyboard hook answers them because the hidden Windows taskbar no longer does.
  Win+1…9 and Win+A tried (from a Mac, Windows App in Mac keyboard mode sends ⌘+A as Ctrl+A; PC mode sends ⌘ as
  the Windows key).
- Win+N opens veloce's notifications in place of Windows' own panel.
- The Win key and its shortcuts from a remote tool that types as a program: `remote_keys`, on by default. Tried through
  TailRemote.
- Desktop icons are looked at again 3 s and 15 s after start and whenever the work area was reset.

## Next

1. Pull request for veloce: merged on 2026-12-25 (patrickyong/Veloce #2).
2. Google Drive in rust-explorer's side panel, next to OneDrive: built (`plugins/rust-explorer/src/cloud.rs`) and seen with its
   virtual drive (G:). A Google Drive folder instead of a drive letter, and several accounts, are only unit-tested.
   The panel also shows every OneDrive (personal and work), each with its folder's name.

## Clipboard history with multi-paste

What exists: WinRust's topbar has its own Win+V clipboard panel (`plugins/topbar/src/hist.rs`): the last texts and
images copied, pin / unpin, remove one, clear all (pins stay). It is kept in memory only, and copies a password manager
marks as private are left out. Under veloce, Explorer still runs, so Win+V opens Windows' own clipboard history. Neither
one has Android-style multi-paste.

Built (`plugins/veloce/src/clips.rs`): text clips, multi-paste, pins, privacy. Still to do from the plan: images,
paste as plain text, editing a clip, a separator setting, pins that survive a restart, a pill or dock button. What
Android's keyboard clipboard offers:

- **Recent clips as chips/cards**, newest first, text and images, pinned ones kept on top.
- **Multi-paste**: tick several clips and paste them in one go, joined by a new line (or a separator chosen in the
  settings), or one after another in the order they were ticked.
- **Paste as plain text** (no formatting), and quick edit of a clip before pasting.
- **Pins survive a restart** (an option, off by default: only pinned clips would be saved, never the rest).
- **Privacy as in topbar**: private copies (password managers) are never kept; "Clear all" keeps only pins.
- **Pasting**: the clip goes on the clipboard and Ctrl+V is sent to the window that had focus before the flyout opened.

## Alt+Tab (plan: reuse WinRust's switcher)

What exists: WinRust's topbar has its own Alt+Tab switcher (#92): a grid of the open windows with live DWM previews,
most recently used first, normal windows before always-on-top overlays (`plugins/topbar/src/alt_order.rs`, pure and
tested), cards drawn in `thumbs.rs`, opened from topbar's keyboard hook. It has options of its own: big cards
(`topbar-big-alttab.txt`), no switch on hover (`topbar-no-alttab-hover.txt`), a transparent preview background.
It also takes care of fullscreen games (it does not steal the switch back to one).

Under veloce, Explorer runs, so Alt+Tab is Windows' own. Plan: **reuse topbar's switcher, not write a new one.**
topbar and veloce never run together (both take the taskbar's place), so the code has to be shared, not called:

1. Move the switcher out of topbar into `common/` (`winrust_common`): the window order (`alt_order.rs`), the list of
   windows, the DWM preview cards and the key handling. topbar then calls it from `common`, unchanged for its users.
2. veloce turns it on from its own keyboard hook (`keys.rs`, which already handles the Win key), only while veloce holds
   the taskbar's place, so the Windows taskbar mode keeps Windows' Alt+Tab.
3. **Same settings as topbar**: the switcher reads the options topbar already writes (big cards, no hover switch,
   transparent preview background), so one change in WinRust's bar settings applies to both. No copy in `veloce.toml`.
4. Drawn in veloce's palette where the colors can be passed in; otherwise it keeps topbar's look.

## The right-click menu (being researched)

Windows 11's menu is too long and hides most entries behind "Show more options". Ways to change it:

- **Classic full menu**: one per-user setting brings back the Windows 10 menu (no "Show more options"). Reversible,
  applies after Explorer restarts. Must save the old value first so that uninstall restores it (`AGENTS.md`).
- **Trim it**: rust-settings already has a **Right-click menu** page that turns off what programs add.
- **A menu of our own**: rust-explorer already shows its own short menu first, with the Windows menu behind
  "Show more options" (`plugins/rust-explorer/src/menus.rs`, `quick_menu` and `item_menu`). It applies in rust-explorer
  windows and on the WinRust desktop (`rust-explorer --desktop`), not in Windows' own Explorer. New ideas for the menu go
  there: each entry is an id, a glyph, a translated label and what it does.
- **Entries in Windows' own Explorer**: the classic menu takes simple entries from the registry
  (`HKCU\Software\Classes\*\shell\<name>\command`); the Windows 11 top level takes only a shell extension from a
  packaged app (`IExplorerCommand` with a sparse package), which is much more work.

Ideas collected for our own menu: _(to fill in)_

## A DirectX desktop (idea, being researched)

A desktop drawn with DirectX: a dashboard, later a 3D scene. **It reuses WinRust's own wallpaper settings and player, so
nothing about the desktop is set up twice:** rust-settings' Personalization page already chooses live wallpapers
(written to `%APPDATA%\WinRust\wallpaper.txt` through `winrust_common::live_wallpaper`), and `rs-wallpaper.exe` already
plays them behind the icons, one window per display in the desktop's WorkerW, pausing for fullscreen windows and games.
The DirectX desktop becomes one more choice on that page, played by that same player (or a sibling of it), with its
options next to the video ones. veloce itself does not set it.

**Only on mains power**: it is an option the user turns
on, it runs while the PC is plugged in, and it gives way to the normal desktop (the user's wallpaper) as soon as the
power is unplugged. Plugged in again, it comes back.

- **Power rule**: the power source decides, read the way the battery pill already reads it (`GetSystemPowerStatus`), and
  followed as it changes (`WM_POWERBROADCAST` / `PBT_APMPOWERSTATUSCHANGE`). A desktop PC without a battery counts
  as always plugged in. Battery saver on also turns it off.
- **Also pauses** (draws nothing, no GPU use) when a window covers the desktop, during a fullscreen game or video, while
  the screen is locked or off, and on a remote desktop session.
- **Stage 1, a dashboard behind the icons**: a full-screen layer under the desktop icons, in the same place and through
  the same player code as rust-settings' live wallpapers (the power rule is added there, so video wallpapers can use it
  too). The icons stay on top and work as before. Drawn with veloce's Direct2D code
  (`renderer.rs`, the shared GPU): big clock, calendar, CPU / memory / network graphs, notifications, now playing.
  It redraws at most once a second. The layer gets no clicks (they go to the icons), so it shows things and has no buttons.
- **Stage 2, a 3D scene** behind the same dashboard (Direct3D 11 with shaders): a scene that follows the system, such
  as particles that speed up with CPU load, a globe with the time of day, or a music visualizer. Frame rate capped.
- **Stage 3, interactive**: widgets with buttons need our own desktop, so that we draw the icons too (an extension of
  `rust-explorer --desktop`).
- **Risks**: the trick for getting behind the icons relies on how Windows arranges its desktop windows (it has changed
  between versions), and the layer has to attach again when Explorer restarts; `rs-wallpaper` already solves this.
  Each monitor gets its own layout at its own scale.
- **Settings**: on rust-settings' Personalization page, next to the live wallpapers: on/off (off by default), which
  widgets, frame rate cap. Saved with the wallpaper settings (`live_wallpaper`), not in `veloce.toml`.

## Ideas from OS UI research (picked, not started)

Four ideas taken from research on desktop interfaces. Design notes only; nothing is coded yet.

### Launcher becomes a command bar (first: the others build on it)

Research: Quicksilver, Ubiquity and Raycast (type a thing, then what to do with it); Jef Raskin's quasimodes (a mode that
lasts only while a key is held).

- **One box, many sources.** The launcher keeps its list (and "Show all apps"), and the same typing also finds:
  - files, from WinRust's search service through `winrust_common::search` (the rs pipes; nothing new to index);
  - settings pages: `ms-settings:` pages and rust-settings pages, by name in every language;
  - actions veloce already has: power (lock, sleep, restart, shut down), radios (Wi-Fi, Bluetooth, airplane), volume
    and brightness ("vol 30"), pin or unpin the app under the cursor, focus mode on or off;
  - answers: a calculator and unit conversion, shown as the first row and copied with Enter;
  - mods' `search` commands, the same ones rs-launcher runs.
- **Thing, then verb.** Tab on a row shows what can be done with it: a file can be opened, opened with, shown in its
  folder, its path copied, pinned; an app can be run as administrator, pinned, its window closed. Enter does the first.
- **Prefixes when you want one source:** `>` actions, `=` calculator, `/` files, `?` settings. Without a prefix all
  sources mix, apps ranked first by `winrust_common::usage` (the counts topbar and rs-launcher already share).
- **Quasimode (option, off by default):** holding the Win key shows the bar; letting go runs the top row.
- **Code:** each source is a small pure module (query in, ranked rows out, with tests), like `launcher.rs` today; the
  flyout only draws rows. Risky actions (restart, shut down) still ask a second time, as the power buttons do.

### "What was I doing?" timeline

Research: Lifestreams (Freeman and Gelernter, 1996), activity-based computing (Bardram), Windows Timeline (removed
from Windows 11).

- **A panel with the last hours and days**, newest first, in blocks of time ("this morning", "yesterday afternoon").
  Each block shows the apps and windows that were open, the files opened, and what was copied, so you can find a thing
  by when you used it, not where it is.
- **Sources** (all on this PC, nothing leaves it):
  - window titles and apps in front, sampled when the foreground window changes (veloce already tracks windows for the
    dock);
  - files opened: Windows' recent files list and jump lists, plus rs's index for the path and icon;
  - launches, from the launcher and the command bar;
  - clipboard history entries (only if that feature is on, and never private copies);
  - notifications, by time.
- **Sessions.** A block can be reopened as a whole: its apps started, its files opened again. A block can be named
  ("tax return") and kept; unnamed history goes after a set time (default 14 days).
- **Privacy first:** off until turned on; a list of apps never recorded (password managers and private browser windows by
  default); pause for an hour from the panel; "forget this block" and "forget everything". The file stays in the user's
  `%LOCALAPPDATA%\WinRust\` and is never sent anywhere.
- **Opened** from a bar pill, from the command bar ("what was I doing", or `@yesterday`), or with a shortcut through
  `common::shortcuts`.
- **Code:** a recorder thread writing one line per event, and a pure module that groups events into blocks (tested
  with made-up days).

### Focus mode

Research: calm technology (Weiser and Brown, Xerox PARC, 1995); ambient displays (state shown by colour, not numbers).

- **On**, from quick settings, the command bar, a shortcut, or a schedule (for example weekdays 9–12):
  - the bar fades to a thin line at the top; its colour shows state (amber for low battery, red when the CPU is busy for
    a while, a dot when something is waiting) and it opens fully when the mouse touches it;
  - the dock hides until the mouse reaches the bottom edge;
  - notifications are held, not shown, and the bell counts them; certain apps or people can still come through;
  - optional: other windows dim around the one in front.
- **Off** shows what was held, in one list.
- **Reuse:** WinRust's "do not disturb" flag (wintools' `notifications.quiet` file, read by topbar's notifications)
  becomes the same switch, so focus mode in veloce and do not disturb elsewhere are one setting. It also turns on in a
  full-screen game or presentation, as topbar's notifications already do.
- **Pairs with the DirectX desktop:** the detail moves to the dashboard behind the windows, while the bar stays quiet.

### User script modules

Research: live, programmable systems (Smalltalk, Acme); Waybar's custom modules.

- **Reuse WinRust mods, don't invent a new format.** Mods (`mods/`, Rhai scripts) already have
  `widget "Name" 5.sec { ... }` blocks. rs-launcher runs them with the user's normal rights and writes their texts to
  `%LOCALAPPDATA%\WinRust\widgets.txt`, which topbar shows as pills. Veloce reads the same file: a mod widget shows in
  veloce and in topbar, with no change to the mod.
- **In `veloce.toml`:** a module `mod:<widget name>` places a mod widget in a group, like any other pill; a plain
  `"mods"` places all of them.
- **What is new for veloce:**
  - a richer widget result: besides plain text, a mod can return an icon glyph, a colour (from the palette's names, so
    themes still work), a tooltip and a click action (open a URL, run a search, open a flyout with lines of text);
  - the same pill width rule topbar learned (#466): a widget keeps the room it was given, so the bar does not jump
    when a number changes;
  - a simple command module for people who prefer shell to Rhai: `command = "..."`, run every N seconds, its first line
    of output is the text. It runs with normal rights and a time limit, only when the user wrote it in their own
    `veloce.toml`.
- **Safety stays as it is:** the mod store's signed list of checked mods, the warning before installing an unchecked
  one, the permissions a mod asks for, and veloce never running a script itself (rs-launcher does).

## Last: veloce without Windows Explorer (possible; the final step)

The goal: Windows Explorer (`explorer.exe`) does not run at all; veloce is the taskbar, rust-explorer the desktop and
the file manager. Today Explorer runs underneath veloce (Task Manager lists it, about 170 MB), and veloce borrows its
place.

**Is it possible? Yes.** WinRust already does it with topbar:
- `rs-shell` can be the user's shell (`HKCU ... Winlogon\Shell`, this user only), or run next to Explorer
  (`--overlay`) and end Explorer once the bar and the desktop are on screen (the installer's "replace Explorer"
  switch, with `AutoRestartShell` set to 0 and saved first, so uninstall puts it back).
- It starts the Run keys and Startup folders, the wallpaper, `rust-explorer --desktop`, and Win+D / Win+E; it
  restarts the bar when it dies, and gives the session back to `explorer.exe` if the bar keeps dying.

**What veloce needs before it can be that bar** (everything Explorer does today that veloce still borrows):
- **Its own tray host.** veloce's tray window hands every icon call on to Explorer's tray, too. Without Explorer it must
  answer everything itself, the way topbar's tray does when it is the shell (the shell hook window, the
  "TaskbarCreated" broadcast at start, balloons and notification icons' versions).
- **Notifications and toasts:** Windows draws toasts itself, but the notification list veloce reads is the user's,
  and Action Center (Win+N) and the quick settings (Win+A) are Explorer's: veloce's own panels take those keys.
- **Start, search, Win+X, Alt+Tab, Win+Tab, task view and virtual desktops:** the launcher and command bar take Win
  and Win+S; Alt+Tab comes from the plan above; Win+X gets veloce's own menu; virtual desktops stay a gap to study.
- **The appbar and work area for every app** (Explorer keeps the work area and tells fullscreen apps): veloce already
  sets the work area and watches for fullscreen apps itself.
- **The desktop and folders:** rust-explorer (`desktop = "winrust"` in `veloce.toml`, and the folder handler the
  rust-explorer plugin installs).
- **Settings pages that need Explorer:** some `ms-settings:` pages and the Store app frame (`ApplicationFrameHost`) work
  without it, some do not: to be checked page by page; rust-settings covers the common ones.

**How to get there, step by step:**
1. `rs-shell` learns to start veloce instead of topbar (a setting; topbar stays the default).
2. Overlay first: rs-shell `--overlay` starts veloce and the WinRust desktop next to Explorer, as now.
3. With the "replace Explorer" switch, rs-shell ends Explorer once veloce and the desktop are up; veloce's tray then
   becomes the only one.
4. Only after that works for a while: veloce as the shell at sign-in (`rs-shell --enable`, this user only).

**Safety, as for topbar:** never during a plain `cargo run` (`claude.md`, rule 7); every change saved first and put back
by uninstall; if veloce keeps dying, rs-shell starts `explorer.exe` again; recovery from a black screen is Ctrl+Alt+Del →
Task Manager → run `explorer.exe`, then `rs-shell --disable`.

## Keyboard first (goal 1)

Already: Win opens the launcher; typing finds apps, Settings pages, actions and answers; arrows, Enter, Esc; Ctrl+
Backspace; Tab-free command prefixes (`>`, `?`, `=`).

Still to do, all through `common::shortcuts` so they can be changed:
- **Win+1 … Win+9:** start or bring forward the dock's apps in order (as the Windows taskbar does).
- **Win+A, Win+N:** quick settings and notifications, with arrows between tiles, Space to switch, Enter to open.
- **Win+Alt+arrows** (or similar) to move across the bar's pills, Enter to open a pill's flyout.
- **Arrows in every flyout:** the calendar's days and months, the tray overflow's icons (Enter = left click,
  Shift+F10 / the menu key = right click), the notification list (Delete dismisses).
- **The command bar's step 4:** Tab on a row lists what can be done with it.
- **Visible focus:** a ring on the focused element in the palette's accent colour, shown only after a key was used.

## Power (goal 2)

What the shell itself costs while it sits there, measured before and after each change:
- **Measure:** `powercfg /srumutil` (per-app energy over days), Task Manager's power usage column, and Windows
  Performance Recorder's energy profile for a short comparison: Explorer's taskbar alone against veloce alone, idle
  desktop, 10 minutes, same PC.
- **Wake up less:** veloce wakes once a second today (clock, settings files, fullscreen check, work area). Use
  coalescable timers (`SetCoalescableTimer` with a tolerance), tick once a minute when the clock shows no seconds,
  watch the settings files with change notifications instead of polling, and stop every timer while the screen is
  off, the session is locked, or the bar is hidden for a fullscreen app.
- **Draw less:** repaint only what changed (the clock's digits, one pill), never animate on battery, and keep the
  GPU idle between frames (DirectComposition already does nothing while the picture stays the same).
- **Ask Windows for efficiency:** mark veloce's process with EcoQoS (`SetProcessInformation` with power throttling),
  as WinRust's task manager already does for background programs in its "Game" profile (`common::eco`).
- **Background work only when useful:** the notification poll (every 4 s) and the radio scan only while their pill or
  flyout is shown; the app list read once and then on change.
- **The big one:** without Explorer (the last section) its own work is gone: about 170 MB of memory, its timers, its
  taskbar and Start drawing.
- **Report:** a "Power" note in the docs with the numbers from each measurement, so a change that costs power shows.
