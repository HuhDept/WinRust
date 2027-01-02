# Taskbar segments

Open **Bar settings → Position → Segmented taskbar** to split horizontal taskbars
on every enabled monitor into rounded groups around their controls, application buttons and system tray.
Empty space between groups shows the windows underneath and lets clicks through.
Groups merge when there is too little room for a useful gap, including with left-aligned
buttons. The setting is off by default and resets with Position.

Segmentation also works with the floating dock: groups retain the gap above the screen
edge and the dock's window behavior. Segmented floating bars use the available screen
width to leave room between groups.
The Position live preview reflects segmentation and floating mode together.

In **Position → Size & spacing**, **Segmented taskbar** follows **Shrink bar to fit icons**.
Enabling either mode turns the other off. **System tray on the left** moves the system
groups to the opposite end of horizontal bars on all monitors. Their order reverses so
the clock stays at the outer edge. Icons and text remain readable, and the live preview
follows the selected side.

The same toggle is available in **Rust Settings → Topbar → Position** and takes effect
immediately. While segmentation is enabled, Start also shows a **Bar settings** gear
in its footer. It opens Rust Settings' Topbar page when installed, or the built-in
bar settings window otherwise.

The existing theme, opacity, button sizes and alignment still apply. This setting
does not change the reserved work area. Each monitor uses its own DPI and its own
visible buttons, search, tray icons, widgets and clock to size the groups. Hiding
secondary-monitor controls removes their segments too. Vertical bars and the macOS
dock keep their existing shapes. Turning the setting off restores the full bars on all monitors.

The setting is stored through the normal option mechanism in
`%APPDATA%\topbar-segments.txt` (`1` enables it).
