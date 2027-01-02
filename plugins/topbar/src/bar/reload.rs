//! Reloads persisted `topbar-*.txt` option files when `rust-settings` broadcasts `RELOAD_OPTS_MSG`.

use crate::*;

pub(super) unsafe fn reload_bar_opts(hwnd: HWND, hint: usize) {
    let motion_before = winrust_common::motion::enabled();
    winrust_common::motion::refresh();
    let motion_after = winrust_common::motion::enabled();
    let motion_changed = motion_before != motion_after;
    let rd = |f: &str| std::fs::read_to_string(options::appdata_file(f)).ok().and_then(|s| s.trim().parse::<u32>().ok());
    let raw = OPTS.map(|(_, f)| rd(f));
    let mut next = raw.map(|v| v.unwrap_or(0));
    next[Opt::IslandRest as usize] = raw[Opt::IslandRest as usize].or_else(|| raw[Opt::IslandSlim as usize].filter(|&v| v != 0).map(|_| 0)).or_else(|| raw[Opt::IslandKeepOpen as usize].filter(|&v| v != 0).map(|_| 2)).unwrap_or(0);
    next[Opt::Attention as usize] = attention::Mode::from_opt(next[Opt::Attention as usize]) as u32;
    let vals = options::opt_vals();
    let old = std::array::from_fn::<u32, { OPTS.len() }, _>(|i| vals[i].swap(next[i], Relaxed));
    let diff = |o: Opt| old[o as usize] != next[o as usize];
    let width_changed = side_resize::reload();
    let clock_changed = settings::clock_format::reload();
    if clock_changed { clear_clock_prefs(); }
    let start_icon_changed = paint::start_icon::reload(); snap::reload_stick(); tiler::reload();
    if diff(Opt::Attention) || diff(Opt::Win10Buttons) { PostMessageW(hwnd, ATTENTION_CHANGED, 0, 0); }
    if diff(Opt::DimIdle) || diff(Opt::DimStrength) || diff(Opt::DimDelay) { PostMessageW(hwnd, DIM_CHANGED, 0, 0); }
    if diff(Opt::NoStartPins) { fly::pinned_page_option_changed(); }
    if diff(Opt::NoStartSearch) || diff(Opt::NoStartPins) || diff(Opt::HideStartPower) { fly::preview_start_settings(); }
    if diff(Opt::StartAll) { crate::shared::spawn(fly::load_apps); }
    if diff(Opt::StartRecent) && next[Opt::StartRecent as usize] == 0 { fly::clear_windows_recent(); }
    if diff(Opt::NoEmoji) && next[Opt::NoEmoji as usize] != 0 { emoji::close(); }
    if diff(Opt::NoDeviceBattery) { devbat::on_opt_change(next[Opt::NoDeviceBattery as usize] != 0); }
    if diff(Opt::CpuWidget) || diff(Opt::MemWidget) || diff(Opt::GpuWidget) || diff(Opt::VramWidget) || diff(Opt::NetWidget) || diff(Opt::CompactStats) { widgets::poll(); }
    if diff(Opt::AppIconPx) || diff(Opt::IconHover) { reload_icons(); }
    let moved = barmon::apply(); // another monitor for the main bar
    if moved {
        if !apply_main_scale(main_bar_scale()) {
            reload_icons(); // another monitor with a different resolution at the same scale
        }
        refresh_windows();
    }
    if hint == 1 { island::preview_size(next[Opt::IslandAlertSize as usize]); } else { island::update(); }
    if diff(Opt::SideNavRows) { settings::invalidate(); }
    if diff(Opt::NeverCombine) || diff(Opt::SideTitles) || diff(Opt::AppIconPx) || diff(Opt::JoinCopies) { refresh_buttons(); }
    if diff(Opt::NotifySide) || diff(Opt::NoToasts) || diff(Opt::FloatDock) { notify_ui::on_theme_changed(); }
    sync_glass_diffs(&old, &next); second::invalidate();
    if second::follow_settings() || motion_changed || clock_changed || start_icon_changed || moved || width_changed || old != next { relook(true); }
}
