# Taskbar window previews

WinRust's topbar can show live previews of an app's open windows when the pointer rests on that app's button. The previews are native popup cards backed by Windows DWM thumbnails; they are not static screenshots and do not require a separate dock or companion app.

## Use hover previews

1. Start WinRust's topbar.
2. Move the pointer over an app button that represents one or more open windows.
3. Pause briefly. The preview cards appear above the bar. Move the pointer onto a card to keep the previews open, then select a card to activate that window.
4. Move the pointer away from both the app button and preview cards to dismiss them.

An app button with no open window has no window preview to show.

## Adjust the hover delay

Open the topbar settings and find **Clicks & mouse → Delay before previews and tips**:

| Setting | Hover delay |
| --- | ---: |
| Short | 200 ms |
| Normal (default) | 450 ms |
| Long | 900 ms |

The setting changes how long the pointer must rest on an app button before its previews (or tooltip) appear. It does not disable previews.

## If previews do not appear

- Confirm the pointer is over a running app button, not Start, Search, or a system-tray icon.
- Leave the pointer still for the configured delay.
- Check that no flyout or full-screen capture overlay is currently open.
- Update WinRust to a build that includes the native topbar hover-preview implementation. Older installed builds may not contain the current implementation or settings.
- If the issue remains, report the WinRust version, Windows version, whether the app has one or multiple open windows, and whether clicking the app button works.

## Implementation notes

The preview popup is implemented in `plugins/topbar/src/thumbs/preview_wnd.rs`; hover state and the pointer grace period are handled in `plugins/topbar/src/thumbs/preview_state.rs`. The primary bar schedules the hover action in `plugins/topbar/src/bar/input.rs` and dispatches it in `plugins/topbar/src/bar/timer.rs`. Secondary-monitor bars have their own hover path in `plugins/topbar/src/second/wnd.rs`.

This guide describes the current implementation; it does not add a second preview engine or change the taskbar UI.
