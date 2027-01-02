# BetterSnip

> **Not written in Rust.** This is a standalone C# program and no part of WinRust's build or installer. It is here for its features, as the model for a Rust version.

Press a key, your screen freezes, crop the bit you want, scribble on it in red, press the key again. It's on your clipboard, ready to paste.

- **Print Screen**: grab the screen the mouse is on
- **Drag**: crop to the part you want, or just click once to keep the whole screen
- **Drag again**: draw inside it with the red marker
- **Print Screen again, or the blue ✓**: copy it and close
- **Red ✗**: close without copying
- **Gray ↶**: undo the last stroke
- **Green ↑**: copy it, open Imgur's upload page in your browser and paste it in. Anyone with the link can see what you upload.

Also: `Ctrl+Z` undoes the last stroke (or the crop, if you haven't drawn anything), `Enter` or `Ctrl+C` copies, `Esc` cancels.

## Get it

Windows 10 or 11, nothing to install. [Download BetterSnip.exe](https://github.com/ed-slopper/better-windows-utilities/releases/latest/download/BetterSnip.exe) and run it. The programs aren't signed, so Windows may warn you the first time: click **More info**, then **Run anyway**.

Or build it yourself in PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
.\BetterSnip.exe
```

It sits in the tray. Right-click it to change the key, start it with Windows, or quit.

## Good to know

- If your key is Print Screen, BetterSnip checks on launch whether Windows is set to open the Snipping Tool with it, and turns that off. It stays off after you quit. To turn it back on: Settings > Accessibility > Keyboard > "Use the Print screen key to open screen capture".
- `Win+Shift+S`, `Alt+Print Screen` and `Win+Print Screen` still work as normal.
- Nothing is saved to disk, and nothing goes online unless you click the green ↑. Otherwise the picture only goes to your clipboard.
- The green ↑ waits for the Imgur page to come to the front, then presses `Ctrl+V` for you. If the page is slow or you switch windows, press `Ctrl+V` there yourself.
- The key won't work while a program running as administrator is in front, unless BetterSnip is running as administrator too.
