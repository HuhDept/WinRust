//! %APPDATA% option file I/O, binary clock format, and topbar reload/state helpers.

use super::*;
use std::path::{Path, PathBuf};

pub(super) const HIDE_SLIDE_FILE: &str = "topbar-hide-slide.txt";
pub(super) const HIDE_START_POWER_FILE: &str = "topbar-hide-start-power.txt";
pub(super) const START_POWER_FLAG_BASE: u8 = 90;

pub(super) fn appdata_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

pub(super) fn read_opt_in(dir: &Path, name: &str) -> Option<u32> {
    std::fs::read_to_string(dir.join(name)).ok().and_then(|s| s.trim().parse().ok())
}

pub(super) fn write_opt_in(dir: &Path, name: &str, v: u32) {
    let f = dir.join(name);
    let _ = if v == 0 { std::fs::remove_file(f) } else { std::fs::write(f, v.to_string()) };
}

pub(super) fn read_opt(name: &str) -> u32 {
    appdata_dir().and_then(|d| read_opt_in(&d, name)).unwrap_or(0)
}

pub(super) fn write_opt(name: &str, v: u32, hint: usize) {
    if let Some(d) = appdata_dir() {
        write_opt_in(&d, name, v);
    }
    reload_topbar(hint);
}

pub(crate) fn reload_topbar(hint: usize) {
    let hw = look::topbar_hwnd();
    if hw.is_null() {
        return;
    }
    unsafe {
        let msg = RegisterWindowMessageW(wide("WinRustReloadBarOpts").as_ptr());
        if msg != 0 {
            PostMessageW(hw, msg, hint, 0);
        }
    }
}

pub(super) fn resolve_island_rest(rest: Option<u32>, slim: Option<u32>, keep_open: Option<u32>) -> u32 {
    if let Some(v) = rest { return v; }
    if slim.is_some_and(|v| v != 0) { return 0; }
    if keep_open.is_some_and(|v| v != 0) { return 2; }
    0
}

pub(super) fn alerts_enabled(setting: u32, island: bool) -> bool {
    setting == 2 || (setting == 0 && island)
}

pub(super) fn island_rest() -> u32 {
    let Some(d) = appdata_dir() else { return 0 };
    resolve_island_rest(
        read_opt_in(&d, "topbar-island-rest.txt"),
        read_opt_in(&d, "topbar-island-slim.txt"),
        read_opt_in(&d, "topbar-island-keep-open.txt"),
    ).min(2)
}

pub(super) fn island_hud_on() -> bool {
    alerts_enabled(read_opt("topbar-island-quiet.txt"), read_opt("topbar-island.txt") != 0)
}

/// Binary 4-byte clock format shared with `topbar/src/settings/clock_format.rs`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ClockFormat {
    pub(super) hour: u8,
    pub(super) date: u8,
    pub(super) seconds: bool,
    pub(super) weekday: bool,
    pub(super) inline: bool,
    pub(super) date_first: bool,
    pub(super) week: bool,
}

impl ClockFormat {
    pub(super) fn decode(raw: &[u8]) -> Self {
        match raw {
            [1, hour @ (0 | 12 | 24), date @ 0..=3, flags @ 0..=31] => Self {
                hour: *hour, date: *date, seconds: flags & 1 != 0, weekday: flags & 2 != 0,
                inline: flags & 4 != 0, date_first: flags & 8 != 0, week: flags & 16 != 0,
            },
            _ => Self::default(),
        }
    }
    pub(super) fn encode(self) -> [u8; 4] {
        let flags = self.seconds as u8 | (self.weekday as u8) << 1 | (self.inline as u8) << 2
            | (self.date_first as u8) << 3 | (self.week as u8) << 4;
        [1, self.hour, self.date, flags]
    }
}

pub(super) fn clock_format() -> ClockFormat {
    appdata_dir().and_then(|d| std::fs::read(d.join("bar-clock.txt")).ok()).map_or_else(ClockFormat::default, |b| ClockFormat::decode(&b))
}

pub(super) fn set_clock_format(f: ClockFormat) {
    if let Some(d) = appdata_dir() {
        let _ = std::fs::write(d.join("bar-clock.txt"), f.encode());
    }
    reload_topbar(0);
}

pub(super) fn hide_slide_index(v: u32) -> usize {
    match v { 1 => 1, 2 => 2, _ => 0 }
}

pub(super) fn start_power_shown_in(dir: &Path, power_id: u8) -> bool {
    let mask = read_opt_in(dir, HIDE_START_POWER_FILE).unwrap_or(0);
    power_id >= 32 || (mask & (1u32 << power_id)) == 0
}

pub(super) fn toggle_start_power_in(dir: &Path, power_id: u8) -> u32 {
    let mask = read_opt_in(dir, HIDE_START_POWER_FILE).unwrap_or(0);
    let next = if power_id < 32 { mask ^ (1u32 << power_id) } else { mask };
    write_opt_in(dir, HIDE_START_POWER_FILE, next);
    next
}
