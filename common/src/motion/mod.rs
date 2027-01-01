//! Windows' "Animation effects" switch (Settings -> Accessibility -> Visual effects), read through
//! SPI_GETCLIENTAREAANIMATION, plus pure easing curves and kinetic policies (`curve`, `policy`).
//!
//! Every self-drawn WinRust animation follows `enabled()`, as wintools always did: when it is off,
//! hover and press highlights, slides, fades and the island's spring jump straight to their end state.
//!
//! The value is cached for about a second, like the language file: painters may ask once per frame and button without
//! a system call each time, and a change in Settings shows up on the next frames.

pub mod curve;
pub mod policy;
pub mod timeline;
pub mod connected;

pub use curve::Easing;
pub use policy::{MotionPolicy, MotionRole, MotionSpec, MotionTrack};
pub use timeline::{MotionGate, TrackId, TimelineTrack, CoalescedTimeline, effective_duration_ms};
pub use connected::{RectF, ConnectedTransition, sample_connected, era_transition_ms};

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

static ON: AtomicBool = AtomicBool::new(true);
static READ_AT: AtomicU64 = AtomicU64::new(0);

const ENH: &str = r"HKCU\Software\WinRust\Enhancements";
const ANIMATIONS_VALUE: &str = "Animations";

/// WinRust's own animation preference (`HKCU\Software\WinRust\Enhancements\Animations`, default on). Kept in the
/// registry so the bar, rust-search, rust-explorer and the tools all read the same switch.
pub fn user_enabled() -> bool {
    crate::reg::get_dword(ENH, ANIMATIONS_VALUE).unwrap_or(1) != 0
}

/// Turns WinRust animations on or off for every component; the cache expires at once so the next frame follows.
pub fn set_user_enabled(on: bool) {
    let _ = crate::reg::set_dword(ENH, ANIMATIONS_VALUE, on as u32);
    READ_AT.store(0, Relaxed);
}

/// Makes the next `enabled` call read the switches again (another process changed them and sent a reload message).
pub fn refresh() {
    READ_AT.store(0, Relaxed);
}

/// Whether animations are on: both Windows' "Animation effects" switch and WinRust's own.
pub fn enabled() -> bool {
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    let now = unsafe { GetTickCount64() };
    let at = READ_AT.load(Relaxed);
    if at == 0 || now.saturating_sub(at) >= 1000 {
        let mut on = 1i32;
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut on as *mut i32).cast(), 0) };
        ON.store(on != 0 && user_enabled(), Relaxed);
        READ_AT.store(now, Relaxed);
    }
    ON.load(Relaxed)
}

/// Cubic ease-out, clamped to 0..1. Shared by short UI transitions so they all settle the same way.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let left = 1.0 - t;
    1.0 - left * left * left
}

/// Moves `value` toward `target` at constant speed so it arrives in `duration` seconds (never passing the target).
pub fn toward(value: f32, target: f32, dt: f32, duration: f32) -> f32 {
    if duration <= 0.0 {
        return target;
    }
    let step = dt.max(0.0) / duration;
    if value < target {
        (value + step).min(target)
    } else {
        (value - step).max(target)
    }
}

/// A 0..1 reveal/collapse transition for controls and rows that appear from a switch.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reveal {
    value: f32,
    shown: bool,
}

impl Reveal {
    pub fn new(shown: bool) -> Self {
        let v = shown as u8 as f32;
        Self { value: v, shown }
    }

    pub fn set(&mut self, shown: bool) {
        self.shown = shown;
    }

    pub fn snap(&mut self, shown: bool) {
        self.shown = shown;
        self.value = shown as u8 as f32;
    }

    /// Advances toward the target and returns raw progress (0 hidden, 1 shown).
    pub fn step(&mut self, dt: f32, duration: f32, animations_on: bool) -> f32 {
        let target = self.shown as u8 as f32;
        self.value = if animations_on { toward(self.value, target, dt, duration) } else { target };
        self.value
    }

    /// Eased progress for drawing: 0 hidden .. 1 shown.
    pub fn progress(&self) -> f32 {
        ease_out(self.value)
    }

    pub fn raw(&self) -> f32 {
        self.value
    }

    pub fn shown(&self) -> bool {
        self.shown
    }

    pub fn settled(&self) -> bool {
        self.value == self.shown as u8 as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_ease_out_stays_in_range_and_is_monotonic() {
        let f = ease_out;
        let mut prev = 0.0;
        for step in 0..=100 {
            let v = f(step as f32 / 100.0);
            assert!((0.0..=1.0).contains(&v));
            assert!(v + 1e-6 >= prev);
            prev = v;
        }
        assert_eq!(f(0.0), 0.0);
        assert_eq!(f(1.0), 1.0);
        assert!(f(2.0) == 1.0 && f(-1.0) == 0.0);
    }

    #[test]
    fn reveal_snaps_when_animations_are_off_and_glides_when_on() {
        let mut r = Reveal::new(false);
        r.set(true);
        assert!(r.step(0.016, 0.18, false) == 1.0 && r.settled());
        r.set(false);
        assert_eq!(r.step(0.016, 0.18, true), 1.0 - 0.016 / 0.18);
        r.snap(false);
        assert!(r.progress() == 0.0 && r.settled());
    }
}
