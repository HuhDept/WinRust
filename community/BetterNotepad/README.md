# Better Notepad

> **Not written in Rust.** This is a standalone C++ program and no part of WinRust's build or installer. It is here for its features, as the model for a Rust version.

Notepad, rewritten to save everything by itself, never ask, and not show your notes to the whole room.

![Blurred until you click](blurred.png)

- **Saves everything**: every tab is saved about half a second after you stop typing, even if you never picked a place for it. New notes go in `Documents\Better Notepad`, or any folder you choose.
- **Closing just closes**: no "do you want to save?". It already did.
- **Starts blurred**: the text and tab names are hidden when you open it, until you click the text. What's behind the blur is made-up text, not yours. Minimizing or switching windows doesn't blur it again.
- **Open recent, all of it**: click **+** for a box with every file you've opened in it, newest first. Type to search it. It stays open wherever your mouse goes.
- **Search like a browser**: `Ctrl+F`, type, and it finds matches above or below the cursor. `Enter` goes to the next one, and after the last one it's back to 1.
- **Fast**: opens in about 30 ms, against about 170 ms for Windows 11's Notepad (median of 8 launches each on one PC, until the window is visible).

![Search](find.png)

## Get it

[Download BetterNotepad.exe](https://github.com/ed-slopper/better-notepad/releases/latest/download/BetterNotepad.exe) and run it. Windows 10 or 11, nothing to install. It isn't signed, so Windows may warn you the first time: click **More info**, then **Run anyway**.

## Keys

| | |
| --- | --- |
| `Ctrl+F`, `Enter`, `Shift+Enter`, `Esc` | Find, next, previous, close |
| `Ctrl+N`, `Ctrl+W`, `Ctrl+Tab` | New tab, close tab, next tab |
| `Ctrl+O`, or drop a file on the window | Open a file |
| `Ctrl+S` | Pick where a file is saved |
| Right-click a tab | Open the folder the file is in |
| Right-click the empty part of the top bar | Change the folder new notes are saved in |
| `Ctrl`+scroll, `Ctrl+0` | Zoom |

## Build

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
.\BetterNotepad.exe
```

Needs the free Visual Studio C++ Build Tools (the script tells you how to get them). The result is one small `.exe` with nothing to install. `python tests\test.py` runs the tests.

## Good to know

- Auto-save also applies to files you open: change one and the file changes. The version from before is copied to `%LOCALAPPDATA%\BetterNotepad\Backups` first. The newest 200 copies are kept, or 1 GB.
- If a file can't be written, your changes go to the notes folder instead and the status bar says so.
- Files that aren't plain text open read-only, so auto-save can't damage them.
- The recent list starts empty. It can't see what you opened in Windows' Notepad.
- The blur is for people looking at your screen. The files themselves aren't locked or encrypted.
- Really big files still take a moment: 22 MB opens in about 1.6 seconds.
