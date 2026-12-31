//! Data providers: each owns its snapshot, fetches or samples off the UI thread and tells the control window when
//! something changed.

pub mod apps;
pub mod apps_view;
pub mod battery_view;
pub mod calendar;
pub mod calendar_model;
pub mod calendar_view;
pub mod cleanup;
pub mod cleanup_layout;
pub mod cleanup_text;
pub mod cleanup_view;
pub mod clock;
pub mod focus;
pub mod focus_view;
pub mod github;
pub mod github_view;
pub mod hijri;
pub mod media;
pub mod media_art;
pub mod media_paint;
pub mod media_view;
pub mod notes;
pub mod notes_view;
pub mod prayer;
pub mod prayer_art;
pub mod prayer_fmt;
pub mod prayer_solar;
pub mod prayer_view;
pub mod screentime;
pub mod screentime_view;
pub mod storage_view;
pub mod sysinfo;
pub mod sysio;
pub mod system_view;
pub mod timefmt;
pub mod weather;
pub mod weather_art;
pub mod weather_cache;
pub mod weather_fmt;
pub mod weather_http;
pub mod weather_parse;
pub mod weather_tall;
pub mod weather_view;

use std::sync::{Mutex, MutexGuard};

/// Locks a provider mutex even after a worker panicked: a snapshot is always safe to read.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Tells the control window that `kind` has fresh data (`wparam` = kind index).
pub fn notify(kind: winrust_common::widgets::Kind) {
    let h = crate::app::ctrl_hwnd();
    if h != 0 {
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(h as _, crate::app::WM_DATA, kind.index(), 0) };
    }
}

/// Blocks for `ms` in small steps, stopping early once the machine is paused (locked, display off, fullscreen).
pub fn idle_sleep(ms: u64) {
    let mut left = ms;
    while left > 0 {
        let step = left.min(250);
        std::thread::sleep(std::time::Duration::from_millis(step));
        left -= step;
        if crate::app::paused() {
            return;
        }
    }
}
