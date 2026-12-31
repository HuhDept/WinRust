//! Shared configuration, pause state and applying widget placement from the saved settings.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::*};
use std::sync::Mutex;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use winrust_common::widgets::{self, Cfg, FocusMode, Kind, PrayerMethod, State, Units, ALL};
use crate::providers::sysinfo;
use crate::window;

pub const WM_DATA: u32 = WM_APP + 1;
pub const WM_APPLY: u32 = WM_APP + 3;

static CFG: Mutex<Option<Cfg>> = Mutex::new(None);
static CTRL: AtomicIsize = AtomicIsize::new(0);
static PAUSED: AtomicBool = AtomicBool::new(false);
static LOCKED: AtomicBool = AtomicBool::new(false);
static DISPLAY_OFF: AtomicBool = AtomicBool::new(false);
static FULLSCREEN: AtomicBool = AtomicBool::new(false);

pub fn set_ctrl(hwnd: isize) {
    CTRL.store(hwnd, Release);
}

pub fn ctrl_hwnd() -> isize {
    CTRL.load(Acquire)
}

pub fn paused() -> bool {
    PAUSED.load(Relaxed)
}

fn cfg_lock() -> std::sync::MutexGuard<'static, Option<Cfg>> {
    CFG.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn cfg() -> Cfg {
    cfg_lock().clone().unwrap_or_default()
}

pub fn widget_state(kind: Kind) -> State {
    cfg_lock().as_ref().map_or_else(|| *Cfg::default().get(kind), |c| *c.get(kind))
}

pub fn weather_location() -> String {
    cfg_lock().as_ref().map_or_else(|| Cfg::default().weather_location, |c| c.weather_location.clone())
}

pub fn weather_units() -> Units {
    cfg_lock().as_ref().map_or(Units::Celsius, |c| c.weather_units)
}

pub fn focus_mode() -> FocusMode {
    cfg_lock().as_ref().map_or(FocusMode::Work, |c| c.focus_mode)
}

pub fn screen_time_enabled() -> bool {
    cfg_lock().as_ref().is_some_and(|c| c.screen_time)
}

pub fn github_config() -> (bool, String) {
    cfg_lock().as_ref().map_or((false, String::new()), |c| (c.github_enabled, c.github_user.clone()))
}

/// Prayer latitude and longitude in degrees.
pub fn prayer_coords() -> (f64, f64) {
    cfg_lock().as_ref().map_or((21.4225, 39.8262), |c| (c.prayer_lat_e4 as f64 / 10_000.0, c.prayer_lon_e4 as f64 / 10_000.0))
}

pub fn prayer_method() -> PrayerMethod {
    cfg_lock().as_ref().map_or(PrayerMethod::Mwl, |c| c.prayer_method)
}

pub fn clock_24h() -> bool {
    cfg_lock().as_ref().is_none_or(|c| c.clock_24h)
}

pub fn calendar_hijri() -> bool {
    cfg_lock().as_ref().is_some_and(|c| c.calendar_hijri)
}

pub fn calendar_week_numbers() -> bool {
    cfg_lock().as_ref().is_some_and(|c| c.calendar_week_numbers)
}

/// Smart Boost settings: threshold MB, auto-scan interval in minutes, notifications opt-in, confirm before cleaning.
pub fn boost_config() -> (u32, u32, bool, bool) {
    let d = Cfg::default();
    cfg_lock().as_ref().map_or(
        (d.boost_threshold_mb, d.boost_interval_min, d.boost_notify, d.boost_confirm),
        |c| (c.boost_threshold_mb, c.boost_interval_min, c.boost_notify, c.boost_confirm),
    )
}

pub fn show_labels() -> bool {
    cfg_lock().as_ref().is_none_or(|c| c.show_labels)
}

/// Re-reads `widgets.txt` into memory (after startup, a broadcast or a failed drag save).
pub fn reload_cfg() -> Cfg {
    let c = widgets::load();
    *cfg_lock() = Some(c.clone());
    c
}

fn visible_for(kind: Kind, st: &State) -> bool {
    st.on && (kind != Kind::Battery || sysinfo::snapshot().and_then(|s| s.battery).is_some())
}

pub fn apply_config(force: bool) {
    let cfg = cfg();
    let list = crate::monitors::all();
    let fallback = crate::monitors::primary_fallback();
    for kind in ALL {
        let st = cfg.get(kind);
        let m = crate::monitors::target(&list, cfg.monitor_key(kind)).unwrap_or(&fallback);
        window::apply(kind, st, visible_for(kind, st), force, m.work, m.dpi);
    }
}

/// Re-applies just one widget (DPI change).
pub fn widget_window_apply(kind: Kind) {
    let cfg = cfg();
    let st = cfg.get(kind);
    let list = crate::monitors::all();
    let fallback = crate::monitors::primary_fallback();
    let m = crate::monitors::target(&list, cfg.monitor_key(kind)).unwrap_or(&fallback);
    window::apply(kind, st, visible_for(kind, st), true, m.work, m.dpi);
}

/// Posts a request to re-read the saved configuration on the UI thread.
pub fn apply_soon() {
    let h = ctrl_hwnd();
    if h != 0 {
        unsafe { PostMessageW(h as HWND, WM_APPLY, 0, 0) };
    }
}

fn update_paused() {
    let now = LOCKED.load(Acquire) || DISPLAY_OFF.load(Acquire) || FULLSCREEN.load(Acquire);
    let was = PAUSED.swap(now, AcqRel);
    if was && !now {
        window::repaint_all();
    }
}

pub fn set_locked(v: bool) {
    LOCKED.store(v, Release);
    update_paused();
}

pub fn set_display_off(v: bool) {
    DISPLAY_OFF.store(v, Release);
    update_paused();
}

pub fn set_fullscreen(v: bool) {
    FULLSCREEN.store(v, Release);
    update_paused();
}
