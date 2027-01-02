# BetterVolume

> **Not written in Rust.** This is a standalone C++ program and no part of WinRust's build or installer. It is here for its features, as the model for a Rust version.

The Windows volume mixer, rewritten to be quick and to stay put.

![BetterVolume](screenshot.png)

- **Fits your apps**: the window starts as wide as the old mixer and stretches with the number of apps that have sound open. If the screen fills up, columns get narrower, then a big scroll bar appears along the bottom (`Shift`+scroll works too).
- **Resize it your way**: drag a side to change the width, drag the top or bottom and it snaps into stacked rows, or drag a corner to scale everything. It remembers, and double-clicking an edge or corner undoes it.
- **Noisy apps first**: whatever is making sound goes to the front. Short pings don't count.
- **No shuffling**: the order is locked while the window is focused or your mouse is over it. An app that closes while you're pointing at the mixer just fades, and its gap closes when you move away.
- **Switch devices**: click the speaker at the top left for big lists of your outputs and inputs, with the same icons Windows uses. Click one and it's the default, for calls too. Devices that are turned off are listed as well; clicking one turns it on.
- **Fast**: opens in about 50 ms, against about 170 ms for `SndVol.exe` (median of 12 launches each on one PC, until the window is visible).

## Using it

| | |
| --- | --- |
| Drag or click a slider, or scroll over it | Change the volume |
| Speaker icon at the bottom | Mute |
| Click the top left, or right-click anywhere | Pick your output and input |
| `←` `→` `↑` `↓`, `M`, `Enter`, `Esc` | Pick a column, change it, mute, device menu, close |

The bright bar inside each slider is how loud that app is right now.

## Get it

[Download BetterVolume.exe](https://github.com/ed-slopper/better-windows-utilities/releases/latest/download/BetterVolume.exe) and run it. The programs aren't signed, so Windows may warn you the first time: click **More info**, then **Run anyway**.

## Build

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
.\BetterVolume.exe
```

Needs the free Visual Studio C++ Build Tools. The result is one small `.exe` with nothing to install. Pin it to the taskbar and it's one click away.

## Good to know

- App sliders are a percentage of the main volume, so they don't move when you change the main one.
- Windows has no official way for an app to change the default device, so this uses the same unofficial call other audio switchers do.
- It doesn't replace `SndVol.exe` itself, so Windows' own shortcuts still open the old one.
- The sliders are custom drawn and don't work with screen readers yet.
