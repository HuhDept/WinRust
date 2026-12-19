# WinRust Local Customization — Change Summary

> **Modifier**: Weng Xuanbin (翁炫彬)  
> **Email**: 3511127108@qq.com  
> **Date**: 2026-12-19  
> **Applies to**: `WinRust-installer-2026-12-19.zip`

This document summarizes all changes made in this round to WinRust (taskbar `topbar`, file manager `rust-explorer`, task manager `rtaskmgr-win32`, settings window `rust-settings`, and installer `plugin-launcher`), organized by module. The content reflects the final delivered state.

---

## 1. File Manager (rust-explorer)

### 1.1 File Opening & Context Menu

- **Opening archives**: Double-clicking zip / 7z / rar archives no longer browses them as folders; they now open in 7-Zip (`7zFM.exe`) first, falling back to the Windows default program when 7-Zip is not found.
- **Full Win11 context menu**: Right-click menus now open directly as the full Windows 11–style menu (including WinRust extras) — no “Show more options” step needed. The `%APPDATA%\WinRust\compact-menu.txt` switch is kept to revert to the two-step menu.
- **Menu row height**: Reduced from 34 to 30, with separators tightened accordingly, closer to Windows 11.

### 1.2 New Menu & File Types

- New `newfile.rs`: scans registry `ShellNew` entries under `HKCR` for each extension (supports `NullFile`, `Directory`, `FileName` templates, `Data`, and also `ProgID\ShellNew` and `HKCR\<ProgID>\ShellNew`), resolves localized type names (`SHLoadIndirectString`), and loads real file-type icons via `SHGetFileInfo`.
- The “New” submenu dynamically lists every registered file type with its icon; **New Folder** also uses the system folder icon; an unregistered `.txt` still gets a fallback “New Text Document”.
- A **“New File Type…”** dialog is appended to the “New” submenu: enter an extension and an optional type name, which writes `HKCU\Software\Classes\.ext\ShellNew`, takes effect immediately, and refreshes the menu.
- Desktop and folder background menus follow the Windows 11 order: **View → Sort by → Refresh → separator → Paste → New → Terminal → Properties** (preview / hidden files / group by date / theme / single-window items moved into the “View” submenu); the desktop menu additionally ends with “Display settings / Personalize”.

### 1.3 Appearance & Theme

- The file manager has an independent light/dark theme, decoupled from the global theme: it can stay light even when Windows is in dark mode; list, navigation pane, title bar, and scrollbars all follow the theme.
- Theme state is stored in `%APPDATA%\WinRust\explorer-dark.txt` (present = dark, default light); a toggle is available in the folder background menu.
- Window corners match the Windows 11 rounded style.

### 1.4 List Interaction

- A blank gutter is reserved on the left of the file list; pressing and dragging there starts a **marquee selection** (Ctrl supported for additive selection). Column headers and list content are shifted right to avoid the gutter.
- Marquee style: 1px accent border plus a translucent blue fill, consistent with dragging from the empty area below the list. Fixed the earlier COLORREF→DIB channel-order bug that made selection appear orange.

### 1.5 Copy / Paste / Delete

- **Win11-style progress window** (`progress.rs`, 500×236 standalone top-level window): shows percentage, an 8px rounded progress bar, time remaining (ETA), transfer speed, file count / byte count, current file name, and “Pause / Resume” and “Cancel / Close” buttons.
- The progress window appears on the taskbar (`WS_EX_APPWINDOW`), is brought to the front when opened so it is not pushed behind other windows, and auto-closes about 0.9 s after showing “Completed” (or can be closed manually).
- **Pause / Resume**: wired into copy (`CopyFileExW` callback blocks, truly pausing a single file), permanent delete, Recycle Bin delete (`IFileOperationProgressSink` callback blocks), and ZIP compression/extraction; progress and ETA freeze while paused, and the status bar shows “Paused”.
- **Cancel actually works**:
  - Copy: callback returns `PROGRESS_CANCEL`, and already-copied files at the destination are rolled back (deleted);
  - Permanent / Recycle Bin delete: `DeleteSink` returns `E_ABORT` from `PreDeleteItem / PostDeleteItem / UpdateProgress` to abort the shell operation; items already sent to the Recycle Bin are still recorded for undo;
  - ZIP compression/extraction: checks the cancel flag in callbacks and traversal loops.
- **Background execution**: copy, permanent delete (`Shift+Delete`), and Recycle Bin delete all run on background threads, so deleting large folders no longer freezes the UI.
- **Permanent delete confirmation**: `Shift+Delete` shows a confirmation dialog first (default button is No to prevent accidental deletion); background deletion starts only after confirmation.

### 1.6 Other

- Disk capacity and memory size in “This PC” and the navigation pane refresh automatically about every 6 seconds.
- Extra bottom padding is reserved in content height calculations so the lower part is not clipped when fullscreen/maximized.

---

## 2. Settings Window (rust-settings)

- Added a visible, draggable scrollbar: drag the thumb, use the mouse wheel, and the focused row is scrolled into view automatically.
- Added bottom padding (`BOTTOM_PAD = 40`) with a tighter overall layout.
- The “About” page is split into dynamic rows that refresh memory / storage / CPU info on open, and update memory and disk usage about every 4 seconds.

---

## 3. File Manager–Taskbar Integration (topbar)

- Explorer buttons on the taskbar show the **current folder name**.
- With multiple explorer windows, each window gets its **own taskbar button** (never-combine mode).
- Fixed the extra-icon bug when opening a new window from the pinned icon: in never-combine mode the first window reuses the pinned button and shows the folder title; only subsequent windows append new buttons.
- Explorer taskbar icons are slightly enlarged (base +3px, capped at 36px).
- Labeled application buttons now use text 2 points smaller (about 11px).

---

## 4. Taskbar (topbar) & Settings

- **Default configuration matched to the user's screenshots**:
  - Win11 dark theme, icon size 100%, app icon 24px, font 110%, bottom taskbar, left-aligned (Win10-style start button) with the Start button in its own corner, never combine (show titles);
  - Search, Task View, restart/shutdown buttons, wide search box, grid, show-all-tray-icons default to off; touch keyboard, mod store, consistent app list, Discord, gear, etc. default to on;
  - `reset_all` / `reset_opts` restore the same defaults.
- **Settings slider**: “Taskbar opacity” changed from chips to a 30–100% slider (live while dragging, ±5% via keyboard, percentage displayed).
- **Menu row height**: taskbar custom context menu rows 38 → 32; network context menu 34 → 30.
- **Settings scrollbar**: see Section 2.

---

## 5. Task Manager (rtaskmgr-win32)

- **Overall visual redesign**:
  - Row height 28 → 34, top bar 52 → 60, sidebar 48 → 56; nav items 48px tall with 8px radius and an accent bar on the selected item;
  - Heat colors softened (separate light/dark palettes), selection and hover states gentler;
  - Rounded cards and buttons, top-bar title no longer truncated, buttons collapse to icon-only in narrow windows to avoid overlapping the search box;
  - Table headers / cell padding / row separators unified.
- **Performance page rewritten**:
  - Right-hand details scroll (viewport offset + clip region); `perf_flow()` computes both drawing and scrollable content height, so the bottom is not clipped when fullscreen/maximized;
  - Left device list 300px wide, 78px-tall rows (auto-compressed when many devices), 10px radius + accent bar, 66px thumbnails;
  - Stat cards adapt to 1 / 2 / 3 columns by window width; facts use 1 / 2 columns on the right when wide or a 2-column grid below when narrow;
  - Memory composition bar uses rounded segments; chart grid 10×5 is lighter with 1.8px lines;
  - Left nav items and text tightened; disk totals refresh every 30 seconds.
- **Settings & Insights pages**: card padding, spacing, and heights adjusted, with `content_height` updated accordingly.

---

## 6. Native Desktop

- Registry written with `HKCU\Software\rs-shell\NativeDesktop = 1`, keeping `ReplaceExplorer = 1`: the desktop is handled natively by Windows Explorer, with icons, wallpaper, and resolution kept exactly as Windows has them. Opening Windows Settings etc. no longer launches `rust-explorer --desktop`.
- Desktop right-click menu is back to the **native Windows Explorer menu** (View / Sort by / Refresh / Paste / New / Terminal / Display settings / Personalize).
  - A custom WinRust-styled desktop context menu (mouse hook + Win11-style flyout + New types + View / Sort / Paste, etc.) was implemented during this round, but due to submenu collapse and menus not closing on outside clicks during debugging, it was **fully removed** at the user's request (deleted `desktop_menu.rs`, `pmenu.rs`, `shellnew.rs`, along with the message forwarding and Cargo features).
- Folders still open through the file manager (rust-explorer), verified with `ShellExecute` / `SHOpenFolderAndSelectItems`.
- Note: the native desktop setting takes full effect after signing out and back in.

---

## 7. Installer & Packaging

- **Default configuration forced on install** (`write_default_config()`):
  - `ProgramData\WinRust`: writes defaults for `style / icon-size / align-left / start-left / side / bar-size / tray-all / autohide / floating / alttab-monitor / bar-opacity`, and deletes `colors.txt` and `windows-looks.txt` so the Win11 dark theme takes effect;
  - Session user's `%APPDATA%`: deletes all old `topbar-*.txt` files first (old user config is not inherited), then writes defaults for `no-search / no-taskview / never-combine / keyboard / app-icon-px / font-percent / stick`; supports locating the session user across UAC elevation;
  - Failures are logged as WARN only and do not block installation.
- **Startup update check removed**: the startup thread and `update::look_for_update()` were deleted (`update check` CLI command kept).
- **Modifier information**:
  - The installer footer on every page displays “Modifier: Weng Xuanbin · 3511127108@qq.com” (localized);
  - `修改者.txt` is included at the root of the installer package;
  - Modifier info added to the first row of `CONTRIBUTORS.md`.
- **Artifacts**: `target/release/topbar.exe`, `plugin-launcher.exe`, `payload/*` (15 plugin executables), and `dist/WinRust-installer-2026-12-19.zip` (~26.1 MB, including `修改者.txt` and the new topbar).

---

## 8. Documentation & Build Verification

- 7 localized `README*.md` files and 3 localized `ROADMAP*.md` files updated with a note on the file manager's default behavior.
- Lint: `cargo clippy --workspace --exclude plugin-launcher --all-targets -- -D warnings` passes; `topbar` / `plugin-launcher` clippy passes.
- Unit tests: topbar settings / file-manager tests 6, rust-explorer jobs 10, rust-settings 41, full topbar suite 204 passed (`switcher_close` occasionally hangs under parallel runs due to focus contention; passes when run alone).
- All 15 plugin executables and `plugin-launcher.exe` rebuilt and packed into `WinRust-installer-2026-12-19.zip`.

---

## 9. Known Limitations & Notes

- 7z extraction does not support pause/cancel internally (only checked before starting).
- Other Windows 11 features such as taskbar progress bars, sharing, and pasting shortcuts are not implemented.
- The custom desktop context menu was reverted; desktop right-click uses the native Windows menu.
- Packaging order: **always refresh `payload\*.exe` first, then build `plugin-launcher`** (the installer embeds the payload via `include_bytes!`; reversing the order embeds stale binaries).
- An older topbar already installed under `Program Files` must be updated by running `dist\plugin-launcher.exe` manually (automated elevation is blocked by the environment policy).

---

*Modifier: Weng Xuanbin (翁炫彬) · 3511127108@qq.com*
