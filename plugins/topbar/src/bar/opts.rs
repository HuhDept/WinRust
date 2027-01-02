//! Small per-file taskbar option flags (`Opt`) and their backing filenames (`OPTS`).

use crate::*;

/// The bar's small settings: a number in a file of its own, 0 = the default. Read once, the paint code asks for them all the time.
#[derive(Clone, Copy)]
pub(crate) enum Opt { NoSearch, NoTaskView, NoGear, StartFirst, Keyboard, BigAltTab, HideDelay, SearchPill, FontPct, NoToasts, CpuWidget, MemWidget, NoStore, NoAltHover, MenuClick, OwnMonitor, PrtScRegion, NoKill, SkipEndConfirm, NeverCombine, PreviewGlass, AppIconPx, Island, IslandNotch, IslandSlim, NetWidget, NoSnip, FitContent, IslandKeepOpen, IndicatorStyle, StartGrid, StartWin7, NoDiscordCount, IslandRest, IslandQuiet, StartAll, ShotAlways, ShotNoClip, ShotNoFile, ShotFormat, ShotQuality, ShotKey, GroupClick, NoDragSnap, TrayIconPx, GpuWidget, RecycleBin, NoLang, NoStartPins, NoIconContrast, Spacing, PowerOrder, MidNew, CompactStats, IslandStats, IslandSpeed, IslandDelay, IslandFullscreen, FloatDock, StartRecent, NoMenuHints, DragCancel, NavigationIconPx, RecNoSound, SecondNoStart, SecondNoPins, SecondNoTray, SecondNoClock, SecondNoWidgets, HideTrayIcons, Attention, NoStartSearch, ShotLens, ColorRgb, ShotHint, IslandSize, IslandAlertSize, DimIdle, DimStrength, DimDelay, NoNet, NoSound, NoClock, WheelWindow, NoChargeAnim, StartProgram, PrtScWindows, PreviewDelay, DockSpace, SideTitles, SideNavRows, NoLowBattery, RecMic, IslandAllScreens, AltTabPointer, NoEmoji, FlatBar, SystemIcons, HideStartPower, NoDeviceBattery, NoVolKeys, WheelVolIcon, HideSlide, SecondNoSearch, NoPowerConfirm, StartLogo, ClassicFlyouts, CalClock, CalNoReminders, CalNoNotifs, ShotAutoCopy, NoBarHibernate, OpenHere, JoinCopies, NoWinNum, IslandOpacity, IslandNoOpen, CalJump, WheelBright, NotifySide, NoBatteryPct, WinSnap, VramWidget, NoAlwaysOnTopBorder, OpaqueMaximized, NoTrayLine, RecAutoCopy, IgnoreDoubleWin, PrtScPrimary, ClickThroughGaps, NoWheelCycle, ShotAutoUpload, SeekStyle, SeekWaveAmp, SeekWaveFreq, ShowDeskButton, NoTrayOverflowHint, IconHover, HoverSize, Win10Buttons }
pub(crate) const OPTS: [(Opt, &str); 140] = [
    (Opt::NoSearch, "topbar-no-search.txt"),
    (Opt::NoTaskView, "topbar-no-taskview.txt"),
    (Opt::NoGear, "topbar-no-gear.txt"),
    (Opt::StartFirst, "topbar-start-first.txt"),
    (Opt::Keyboard, "topbar-keyboard.txt"),
    (Opt::BigAltTab, "topbar-big-alttab.txt"),
    (Opt::HideDelay, "topbar-hide-delay.txt"),
    (Opt::SearchPill, "topbar-search-pill.txt"),
    (Opt::FontPct, "topbar-font-percent.txt"),
    (Opt::NoToasts, "topbar-no-toasts.txt"),
    (Opt::CpuWidget, "topbar-widget-cpu.txt"),
    (Opt::MemWidget, "topbar-widget-memory.txt"),
    (Opt::NoStore, "topbar-no-store.txt"),
    (Opt::NoAltHover, "topbar-no-alttab-hover.txt"),
    (Opt::MenuClick, "topbar-menu-click.txt"),
    (Opt::OwnMonitor, "topbar-own-monitor.txt"),
    (Opt::PrtScRegion, "topbar-prtsc-region.txt"),
    (Opt::NoKill, "topbar-no-kill.txt"),
    (Opt::SkipEndConfirm, i18n::barmenu::SKIP_END_CONFIRM_FILE),
    (Opt::NeverCombine, "topbar-never-combine.txt"), // the app buttons: 0 one icon-only button per app, 1 never combine with titles (the old toggle), 2 never combine, icons only
    (Opt::PreviewGlass, "topbar-preview-glass.txt"),
    (Opt::AppIconPx, "topbar-app-icon-px.txt"), // 0: Auto (bar size and screen resolution); else the app icons' size in logical px
    (Opt::Island, "topbar-island.txt"), // the Dynamic Island at the top of the screen
    (Opt::IslandNotch, "topbar-island-notch.txt"), // 1: hangs from the top edge like a notch instead of floating
    (Opt::IslandSlim, "topbar-island-slim.txt"), // 1: folds into a thin line when nothing is going on
    (Opt::NetWidget, "topbar-widget-network.txt"), // download and upload speed (#507): 0 off, 1 auto, 2 MB/s, 3 Mb/s
    (Opt::NoSnip, "topbar-no-snip.txt"), // 1: Win+Shift+S / PrtSc reach Windows and other capture tools
    (Opt::FitContent, "topbar-fit-content.txt"),
    (Opt::IslandKeepOpen, "topbar-island-keep-open.txt"),
    (Opt::IndicatorStyle, "topbar-indicator-style.txt"), // the running-app mark: 0 pill, 1 dot, 2 wide line, 3 none
    (Opt::StartGrid, "topbar-start-grid.txt"), // 1: Start shows its apps as a grid of tiles
    (Opt::StartWin7, "topbar-start-win7.txt"), // 1: Start uses the two-column Windows 7 layout in any style
    (Opt::NoDiscordCount, "topbar-no-discord-count.txt"), // 1: no unread count on Discord's button
    (Opt::IslandRest, "topbar-island-rest.txt"), // what is left of the island at rest: 0 a tiny line, 1 nothing, 2 a pill with the clock
    (Opt::IslandQuiet, "topbar-island-quiet.txt"), // 0 follows the island as before, 1 off, 2 on even without the resting pill
    (Opt::StartAll, "topbar-start-all-shortcuts.txt"), // 1: Start lists every shortcut, not only what Windows' own Start lists
    (Opt::ShotAlways, "topbar-shot-always.txt"),
    (Opt::ShotNoClip, "topbar-shot-no-clipboard.txt"),
    (Opt::ShotNoFile, "topbar-shot-no-file.txt"),
    (Opt::ShotFormat, "topbar-shot-format.txt"),
    (Opt::ShotQuality, "topbar-shot-quality.txt"),
    (Opt::ShotKey, "topbar-shot-key.txt"),
    (Opt::GroupClick, "topbar-group-click.txt"), // grouped button left-click: 0 default, 1 last active (minimize), 2 last active (cycle)
    (Opt::NoDragSnap, "topbar-no-drag-snap.txt"), // 1: dropping a window on a screen edge leaves it as it is (#936)
    (Opt::TrayIconPx, "topbar-tray-icon-px.txt"), // tray icon size, 0 = Auto (by monitor resolution), else fixed px (#615)
    (Opt::GpuWidget, "topbar-widget-gpu.txt"), // (#853)
    (Opt::RecycleBin, "topbar-recycle-bin.txt"), // 1: a Recycle Bin button by Task View (#956)
    (Opt::NoLang, "topbar-no-lang.txt"), // 1: no input-language label (DEU, ENG...) in the system group; the layouts and their hotkeys stay
    (Opt::NoStartPins, "topbar-no-start-pins.txt"), // 1: hide the classic Start pinned section
    (Opt::NoIconContrast, "topbar-no-icon-contrast.txt"), // 1: draw icons with their own colours, no contrast correction (#533)
    (Opt::Spacing, "topbar-spacing.txt"), // room around the app icons: an index into SPACING_AIR
    (Opt::PowerOrder, "topbar-power-order.txt"), // the pill's power buttons, left to right: 0 Restart, Hibernate, Shut down; 1 Restart, Shut down, Hibernate; 2 Hibernate, Restart, Shut down; 3 Hibernate, Shut down, Restart; 4 Shut down, Hibernate, Restart; 5 Shut down, Restart, Hibernate
    (Opt::MidNew, "topbar-mid-click.txt"), // middle click on a button: 0 close the window (default), 1 open a new instance, 2 do nothing
    (Opt::CompactStats, "topbar-compact-stats.txt"), // 1: the CPU and RAM pills share one pill, CPU over RAM, so the row keeps its air
    (Opt::IslandStats, "topbar-island-stats.txt"), // 1: the clock pill also shows the processor, the memory and the network
    (Opt::IslandSpeed, "topbar-island-speed.txt"), // how fast it opens and closes: 0 normal, 1 fast, 2 slow
    (Opt::IslandDelay, "topbar-island-delay.txt"), // how long the pointer rests on the edge first: 0 normal, 1 short, 2 long
    (Opt::IslandFullscreen, "topbar-island-fullscreen.txt"), // 1: it stays over full-screen apps too
    (Opt::FloatDock, "topbar-float-dock.txt"), // 1: the bar floats over full-screen windows; the option needs no auto-hide
    (Opt::StartRecent, "topbar-start-recent.txt"),
    (Opt::NoMenuHints, "topbar-no-menu-hints.txt"), // 1: the bar's right-click menu keeps its shortcut hints (Win+D and friends) to itself
    (Opt::DragCancel, "topbar-drag-cancel.txt"), // a drag over the bar is cancelled by: 0 the right button (the default), 1 the middle button, 2 never
    (Opt::NavigationIconPx, "topbar-navigation-icon-px.txt"), // taskbar buttons; 0 follows Icons
    (Opt::RecNoSound, "topbar-record-no-sound.txt"), // 1: screen recordings are silent
    (Opt::SecondNoStart, "topbar-second-no-start.txt"), // 1: the second screens' bars have no Start button
    (Opt::SecondNoPins, "topbar-second-no-pins.txt"), // 1: the second screens' bars show no pinned apps that are not running
    (Opt::SecondNoTray, "topbar-second-no-tray.txt"), // 1: the second screens' bars have no tray icons or overflow button
    (Opt::SecondNoClock, "topbar-second-no-clock.txt"), // 1: the second screens' bars have no clock
    (Opt::SecondNoWidgets, "topbar-second-no-widgets.txt"), // 1: the second screens' bars have no widgets (processor, memory, the mods')
    (Opt::HideTrayIcons, "topbar-hide-tray-icons.txt"), // the tray icons to hide, one exe name or GUID per line (not a number like the others)
    (Opt::Attention, "topbar-attention.txt"),
    (Opt::NoStartSearch, "topbar-no-start-search.txt"),
    (Opt::ShotLens, "topbar-shot-lens.txt"),
    (Opt::ColorRgb, "topbar-shot-color-rgb.txt"),
    (Opt::ShotHint, "topbar-shot-hint.txt"),
    (Opt::IslandSize, "topbar-island-size.txt"), (Opt::IslandAlertSize, "topbar-island-alert-size.txt"),
    (Opt::DimIdle, "topbar-dim-idle.txt"), (Opt::DimStrength, "topbar-dim-strength.txt"), (Opt::DimDelay, "topbar-dim-delay.txt"),
    (Opt::NoNet, "topbar-no-network.txt"), // 1: no network icon in the system group; the volume icon opens the same panel
    (Opt::NoSound, "topbar-no-sound.txt"), // 1: no sound/volume icon in the system group
    (Opt::NoClock, "topbar-no-clock.txt"), // 1: no clock on the primary bar
    (Opt::WheelWindow, "topbar-wheel-window.txt"), // wheel over an app's button (#1927): 0 off, 1 max/restore/min, 2 minimize/original state
    (Opt::NoChargeAnim, "topbar-no-charge-animation.txt"), // 1: the battery stands still while charging, its level with a bolt (#1508)
    (Opt::StartProgram, "topbar-start-program.txt"), // the program Start opens instead of ours, a command line (not a number like the others)
    (Opt::PrtScWindows, "topbar-prtsc-windows.txt"), // 1: PrtSc opens Windows' Snipping Tool instead of our own capture (#1054)
    (Opt::PreviewDelay, "topbar-preview-delay.txt"), // how long the pointer rests on a button before its previews or tip: 0 normal, 1 short, 2 long (#1644)
    (Opt::DockSpace, "topbar-dock-space.txt"), // 1: windows stop above the floating dock instead of reaching under it (#1604)
    (Opt::SideTitles, "topbar-side-titles.txt"), // 1: a bar on the left or right is wide, one row with the title per window (#1500)
    (Opt::SideNavRows, "topbar-side-nav-rows.txt"), // vertical bar nav buttons: 0 row on wide bars, 1 always in rows, 2 one per row
    (Opt::NoLowBattery, "topbar-no-low-battery.txt"),
    (Opt::RecMic, "topbar-record-mic.txt"), // 1: screen recordings have the microphone too
    (Opt::IslandAllScreens, "topbar-island-all-screens.txt"),
    (Opt::AltTabPointer, "topbar-alttab-pointer.txt"), // 1: per-monitor Alt+Tab takes the mouse pointer's monitor, not the active window's
    (Opt::NoEmoji, "topbar-no-emoji.txt"), // 1: Win+. / Win+; reach Windows' own emoji picker instead of ours (#2775)
    (Opt::FlatBar, "topbar-flat.txt"), // 1: a plain bar, no edge line or glow (the frosted look off)
    (Opt::SystemIcons, "topbar-system-icons.txt"),
    (Opt::HideStartPower, "topbar-hide-start-power.txt"), // bitmask (1 << id) of hidden Start menu power/session buttons
    (Opt::NoDeviceBattery, "topbar-no-device-battery.txt"), // 1: hide Bluetooth and wireless device battery icons from the taskbar
    (Opt::NoVolKeys, "topbar-no-volume-keys.txt"), // 1: the volume keys reach Volume2 and the like first (#3235)
    (Opt::WheelVolIcon, "topbar-wheel-volume-icon.txt"), // 1: the wheel changes the volume only over the sound icon (#3244)
    (Opt::HideSlide, "topbar-hide-slide.txt"), (Opt::SecondNoSearch, "topbar-second-no-search.txt"), // auto-hide slide animation: 0 normal, 1 fast, 2 off; 1: no Search on the second screens' bars
    (Opt::NoPowerConfirm, "topbar-no-power-confirm.txt"), // 1: skip confirmation before power actions (#2905)
    (Opt::StartLogo, "topbar-start-icon.txt"),
    (Opt::ClassicFlyouts, "topbar-classic-flyouts.txt"), // 1: separate Windows 10-style volume and network flyouts (#2709)
    (Opt::CalClock, "topbar-cal-clock.txt"), // 1: large live digital clock with seconds in Calendar flyout (#2709)
    (Opt::CalNoReminders, "topbar-cal-no-reminders.txt"), // 1: hide Reminders section in Calendar flyout (#2709)
    (Opt::CalNoNotifs, "topbar-cal-no-notifs.txt"), // 1: hide Notifications section in Calendar flyout (#2709)
    (Opt::ShotAutoCopy, "topbar-shot-autocopy.txt"), // 1: auto-copy captures and show an edit notice
    (Opt::NoBarHibernate, "topbar-no-bar-hibernate.txt"), // 1: hide Hibernate from the taskbar power pill (#3276)
    (Opt::OpenHere, "topbar-open-here.txt"), // an app clicked on a bar comes to that bar's monitor: 0 never, 1 when it is opened, 2 also when it runs already
    (Opt::JoinCopies, "topbar-join-copies.txt"), // 1: another copy of a pinned program joins its pin
    (Opt::NoWinNum, "topbar-no-win-num.txt"), // 1: Win(+Shift)+1..9,0 go to other programs, e.g. komorebi (#3322)
    (Opt::IslandOpacity, "topbar-island-opacity.txt"), // 0: follow taskbar; 1..=101: explicit 0..=100%
    (Opt::IslandNoOpen, "topbar-island-no-open.txt"), // 1: a click on the track in the island does not open its player
    (Opt::CalJump, "topbar-cal-jump.txt"), (Opt::WheelBright, "topbar-wheel-brightness.txt"), // 1: calendar months jump; 1: wheel on left/top half adjusts brightness (#3271)
    (Opt::NotifySide, "topbar-notify-side.txt"), // notification position (standard & floating): 0 right (default), 1 left
    (Opt::NoBatteryPct, "topbar-no-battery-pct.txt"), // 1: hide the PC battery percentage text beside the icon
    (Opt::WinSnap, "topbar-win-snap.txt"), // 1: suspend topbar's own drag snapping (direct Explorer AppBar reservation is always on, #5052)
    (Opt::VramWidget, "topbar-widget-vram.txt"), // (#3858)
    (Opt::NoAlwaysOnTopBorder, "topbar-no-aot-border.txt"), // 1: no accent border on always-on-top windows (#3943)
    (Opt::OpaqueMaximized, "topbar-opaque-maximized.txt"), // 1: bar turns 100% opaque while a window is maximized on its monitor (#4153)
    (Opt::NoTrayLine, "topbar-no-tray-line.txt"), // 1: no hairline between the app buttons and the tray side
    (Opt::RecAutoCopy, "topbar-record-autocopy.txt"), // 1: a finished screen recording is copied as a file (#3976)
    (Opt::IgnoreDoubleWin, i18n::startmenu::IGNORE_DOUBLE_WIN_FILE),
    (Opt::PrtScPrimary, "topbar-prtsc-primary.txt"), // 1: PrtSc captures the primary display only, not every monitor (#3813)
    (Opt::ClickThroughGaps, "topbar-click-through-gaps.txt"),
    (Opt::NoWheelCycle, "topbar-no-wheel-cycle.txt"), // 1: wheel over a grouped taskbar button does not cycle windows
    (Opt::ShotAutoUpload, "topbar-shot-autoupload.txt"), // 0 off, 1..=4 auto-upload expiry (1h/12h/24h/72h)
    (Opt::SeekStyle, "topbar-seek-style.txt"), (Opt::SeekWaveAmp, "topbar-seek-wave-amp.txt"), (Opt::SeekWaveFreq, "topbar-seek-wave-freq.txt"), (Opt::ShowDeskButton, "topbar-show-desktop-button.txt"), // timeline 0 line 1 dots 2 zigzag; show-desktop strip; zigzag height 0..2 and density 0..2
    (Opt::NoTrayOverflowHint, "topbar-no-tray-overflow-hint.txt"), // 1: hide the instructions below hidden tray icons
    (Opt::IconHover, "topbar-icon-hover.txt"), (Opt::HoverSize, "topbar-icon-hover-size.txt"), // 1: center icons grow on hover; peak 110, 120 or 130 %
    (Opt::Win10Buttons, "topbar-win10-buttons.txt"),
];
