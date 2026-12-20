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
