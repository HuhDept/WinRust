# Veloce: plan

What is built, what comes next, and ideas still being researched. The code is in `plugins/veloce`; how it was built is
in `docs/veloce-how-it-was-built.md`.

## Built and tried on Windows

- Top bar of pills: launcher, clock, status (network, volume, battery in one pill), notifications, tray icons, memory.
  Modules, order and look come from `veloce.toml` and `palette.toml`, and changes apply while it runs.
- Takes the taskbar's place (Explorer keeps running); right-click menu to switch back to the Windows taskbar or quit.
- Bottom dock: pinned and open apps; a click starts, brings to the front or minimizes.
- Launcher: app search with icons, Store apps with their own logos, "Show all apps" grid. The Win key opens it.
- Quick settings: connection line, Wi-Fi / Bluetooth / airplane tiles, volume and brightness sliders, Wi-Fi networks.
- Notifications: count on the bar, list with dismiss and "Clear all".
- Tray icons with overflow and tooltips.

## Built, not yet tried on Windows

- Power buttons in the CPU / memory flyout: lock, sleep, sign out, restart, shut down (the last three ask twice).
- "Pin to dock" / "Unpin from dock" from a dock icon's or a launcher app's right-click menu.

## Next

1. **Start at sign-in, next to Explorer**, giving the taskbar back if veloce crashes.
2. **Installer and pull request**: veloce as a WinRust plugin (`src/install/`, `payload.txt`, READMEs in every language).
3. **Pin a running Store app from the dock**: its windows belong to `ApplicationFrameHost.exe`, so the dock does not know
   the app's id yet.
4. **Google Drive in rust-explorer's side panel**, next to OneDrive (today it shows only as a drive under This PC).

## Clipboard history with multi-paste (idea)

What exists: WinRust's topbar has its own Win+V clipboard panel (`plugins/topbar/src/hist.rs`): the last texts and
images copied, pin / unpin, remove one, clear all (pins stay). It is kept in memory only, and copies a password manager
marks as private are left out. Under veloce, Explorer still runs, so Win+V opens Windows' own clipboard history. Neither
one has Android-style multi-paste.

Plan for veloce: a clipboard flyout (Win+V, and a pill or a dock button), built on topbar's `hist.rs` logic, with what
Android's keyboard clipboard offers:

- **Recent clips as chips/cards**, newest first, text and images, pinned ones kept on top.
- **Multi-paste**: tick several clips and paste them in one go, joined by a new line (or a separator chosen in the
  settings), or one after another in the order they were ticked.
- **Paste as plain text** (no formatting), and quick edit of a clip before pasting.
- **Pins survive a restart** (an option, off by default: only pinned clips would be saved, never the rest).
- **Privacy as in topbar**: private copies (password managers) are never kept; "Clear all" keeps only pins.
- **Pasting**: the clip goes on the clipboard and Ctrl+V is sent to the window that had focus before the flyout opened.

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

A desktop drawn with DirectX: a dashboard, later a 3D scene. **Only on mains power**: it is an option the user turns
on, it runs while the PC is plugged in, and it gives way to the normal desktop (the user's wallpaper) as soon as the
power is unplugged. Plugged in again, it comes back.

- **Power rule**: the power source decides, read the way the battery pill already reads it (`GetSystemPowerStatus`), and
  followed as it changes (`WM_POWERBROADCAST` / `PBT_APMPOWERSTATUSCHANGE`). A desktop PC without a battery counts
  as always plugged in. Battery saver on also turns it off.
- **Also pauses** (draws nothing, no GPU use) when a window covers the desktop, during a fullscreen game or video, while
  the screen is locked or off, and on a remote desktop session.
- **Stage 1, a dashboard behind the icons**: a full-screen layer under the desktop icons, where the live wallpapers of
  rust-settings already play videos. The icons stay on top and work as before. Drawn with veloce's Direct2D code
  (`renderer.rs`, the shared GPU): big clock, calendar, CPU / memory / network graphs, notifications, now playing.
  It redraws at most once a second. The layer gets no clicks (they go to the icons), so it shows things and has no buttons.
- **Stage 2, a 3D scene** behind the same dashboard (Direct3D 11 with shaders): a scene that follows the system, such
  as particles that speed up with CPU load, a globe with the time of day, or a music visualizer. Frame rate capped.
- **Stage 3, interactive**: widgets with buttons need our own desktop, so that we draw the icons too (an extension of
  `rust-explorer --desktop`).
- **Risks**: the trick for getting behind the icons relies on how Windows arranges its desktop windows (it has changed
  between versions), and the layer has to attach again when Explorer restarts; the live wallpaper code solves the same
  problem. Each monitor gets its own layout at its own scale.
- **Settings**: on/off (off by default), which widgets, frame rate cap; in `veloce.toml` like the rest.
