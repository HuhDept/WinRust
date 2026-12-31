# Task Manager design audit

Task Manager uses the [layout tokens](../common/src/ui/tokens.rs), [theme and contrast](../common/src/ui/mod.rs)
and [window frame](../common/src/ui/chrome.rs) in the common `ui` feature.
The Settings and Shortcuts proposal [#4547](https://github.com/HuhDept/WinRust/pull/4547) adds
the edit controls, text batching, DirectWrite measurement and other roles those apps use.

## Findings and changes

| Area | What changed |
| --- | --- |
| Window and navigation | Replaced the separate title bar and selection rail with Settings caption controls, neutral selection and an accent glyph. The 84 px header reserves space for dragging above search and actions. The expanded sidebar uses 264 px, with 32 px items and 4 px gaps. The compact rail keeps the same 36 px icon slot and adds label tooltips. |
| Search | Search sits 4 px before the first toolbar action, which is Run new task on Processes. The field expands to the left and the close button replaces the search icon. The page title and action buttons stay in place. |
| Processes, App history, Startup, Users, Details, Services and Rules | The seven tables share the compact text role, 32 px rows, column spacing, focus outline and contrast correction over heat colors. Sort arrows sit to the right of their labels. Scrollbars have dedicated strips. Tables retain the pinned first column, horizontal scrolling and cached text runs. |
| Speed | Each option has an expandable card. Right-clicking the description selects its card and opens the same menu as the heading. Left-clicking the description leaves it open. |
| Performance | Rounded sample coordinates and plain GDI strokes caused stair steps and sometimes hid a flat trace at the extremes. The [plotter](../plugins/rtaskmgr-win32/src/draw/graph.rs) keeps fractional positions and reserves space for stroke width. GDI+ antialiases the area fills, kernel shading and round-joined lines in that order. It intersects the graph and viewport clips. Plain GDI remains a fallback. |
| Performance layout | Large graphs, resource thumbnails, CPU tiles, summary mode, stacked charts and GPU grids share the plotter. Stats and facts share a row when measured space permits. Charts keep distinct series colors and straight segments between actual samples. One physical pixel separates adjacent memory segments, including free memory, at every scale. |
| Settings | Six separate framed controls became one centered group with a shared edge, 52 px minimum rows, wrapped descriptions, segmented theme choice and 40 × 20 switches. Disabled rows skip keyboard focus. Arrow keys navigate, Left and Right select a theme, and Space or Enter activates a focused control. |
| What's slow | Wrapped hints use the same centered column and padding as Settings. The measured heights determine the scroll range. |
| Run, warnings and first close | The Run panel uses shared field and button dimensions. Warnings and the tray choice use owned WinRust dialogs with Cancel initially focused. Tooltips and notifications use raised surfaces. Native menus and the file picker keep their existing behavior. |

## Verification

Run `cargo test --locked -p winrust-common --features ui` and `powershell -ExecutionPolicy Bypass -File scripts\check.ps1 -p rtaskmgr-win32` on Windows.
The hardware, event log and process tests need a normal view of the host.

- [Layout checks](../plugins/rtaskmgr-win32/src/app/review.rs) cover all 11 destinations at 100%, 125%, 137.5%, 150%, 175% and 200% DPI, with both sidebar states. Additional tests cover scrolled forms, disabled controls, scrollbar hit testing and blended pixels on diagonal traces.
- [Frame tests](../plugins/rtaskmgr-win32/src/app/frame.rs) check dragging and caption hit regions. A hidden Win32 window checks its client size before and after replacing the native caption.
- [Caption tests](../common/src/ui/chrome/tests.rs) use a Win32 message queue to check cancellation and command delivery. Geometry tests cover auto-hide strips on each edge of an offset monitor.
- [Interaction tests](../plugins/rtaskmgr-win32/src/app/review/interaction.rs) cover search placement and clearing, expanded Speed cards and the plain GDI fallback for complex clips.
- Run `cargo test --locked -p rtaskmgr-win32 app::review::render_pages -- --ignored` for 22 offscreen renders in `target/taskmgr-review`. Each filename contains the width and height. Pixels are top-down BGRA with unused alpha. The fixture uses Russian test labels and example data. Native child edits, system menus and live sampling are outside these captures.

**Live check of the two-pixel reveal strip.** On Windows 11 build 26300.10253, Explorer's auto-hidden
bottom taskbar appeared on hover at both scales. The test used a single 3840 × 2160 display and an
isolated build of `434790fe` with separate startup and profile handling. The frame and DPI manifest
were unchanged. At both scales the maximized client ended at y = 2158, where the hidden taskbar began.

| Scale | Pointer at the bottom edge | Pointer moved away |
| --- | --- | --- |
| 150% | Taskbar rose to y = 2088 twice | Hid again both times |
| 100% | Taskbar rose to y = 2112 on two separate attempts | Stayed visible. This also happened with Task Manager closed. |

To repeat, restart Task Manager at each scale, maximize it and wait for Explorer to hide the taskbar.
Move the pointer to the bottom edge without clicking, move away and repeat. Close any full-screen
test overlays first. Recheck the full hide and reveal cycle at 100% in a fresh session.

Also check snap layouts, monitor transitions, native edit focus, screen reader output and high contrast on Windows. Use an isolated profile to check tray behavior and confirmation flows. The application still uses NWG's system DPI model. The scale matrix exercises layout at each scale separately.
