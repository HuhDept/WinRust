# Better Paint

> **Not written in Rust.** This is a standalone C++ program and no part of WinRust's build or installer. It is here for its features, as the model for a Rust version.

Paint with an endless dark canvas and only the tools worth having.

![Better Paint](screenshot.png)

- **Endless canvas**: draw as far as you like in every direction. It's #333, not white.
- **Two ways to draw**: a smooth pen, and a pencil that sets exactly one pixel at a time. The triangle beside the tools sets the size of whichever tool you're using.
- **Zoom to the pixel**: from 2% up to 6400%, with a grid once pixels are big enough to see.
- **Select and crop**: drag a box, move it around, or press crop right under it to keep only that.
- **Undo without a limit**: `Ctrl+Z` goes all the way back to the start, `Ctrl+Y` all the way forward. Every drawing keeps its own history, even after you close it.
- **Tabs that never ask to save**: every drawing saves itself as a PNG. Press **+** for a new one or to search every drawing you've ever opened.
- **Blurred when it opens**: nobody sees your drawings or their names until you click the canvas.

![Zoomed in to single pixels](pixels.png)

![Blurred until you click](blurred.png)

## Download

[Download BetterPaint.exe](https://github.com/ed-slopper/better-paint/releases/latest/download/BetterPaint.exe) and run it. Windows 10 or 11, nothing to install. It isn't signed, so Windows may warn you the first time: click **More info**, then **Run anyway**.

## Using it

| | |
| --- | --- |
| Left / right button | Draw with the first / second color |
| Scroll, `Shift`+scroll | Move up and down, left and right |
| Middle button, or `Space` and drag | Move anywhere |
| `Ctrl`+scroll, `Ctrl+0` | Zoom, back to 100% |
| Triangle slider, or `[` and `]` | Size of the pen, pencil, eraser, text and shape lines |
| Right-click a tab | Open the folder its file is in |
| Right-click the empty tab bar | Change the default folder |
| **^** at the bottom right of the tools | Hide the tools; **v** brings them back |
| Middle-click a tab, or `Ctrl+W` | Close it |
| `Shift` while drawing a shape | Squares, circles and straight lines |
| `Ctrl+C`, `Ctrl+X`, `Ctrl+V`, `Delete`, `Ctrl+A` | The usual, for the selection |
| `Ctrl+S` | Save the selection, or everything, as a PNG |
| `Ctrl+O`, or drop a picture on the window | Open it in a new tab |
| `Ctrl+N` | New drawing |

The curve is a line, then up to two drags that bend it. The polygon is one line, then a click for each corner; click the first corner to close it.

## Build

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
.\BetterPaint.exe
```

Needs the free Visual Studio C++ Build Tools (the script tells you how to get them). The result is one small `.exe` with nothing to install. `python tests\test.py` runs the tests and needs Pillow.

## Good to know

- Drawings are saved in `Pictures\Better Paint` unless you pick another folder. They're normal PNG files, with the endless canvas stored inside.
- Editing one of those files in another program drops the canvas inside, so it then opens as a plain picture.
- Opening any other picture makes a copy to draw on. The original is never changed.
- Undo history and the list of recent drawings live in `%LOCALAPPDATA%\BetterPaint`.
- Saved pictures have the #333 background, so they look the way they did on screen.
- Filling an area that isn't closed off fills only what's on screen, because the canvas never ends.
