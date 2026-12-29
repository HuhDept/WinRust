//! Windows' "Animation effects" switch (Settings -> Accessibility -> Visual effects), read through
//! SPI_GETCLIENTAREAANIMATION. Every self-drawn WinRust animation follows it, as wintools always did: when it is off,
//! hover and press highlights, slides, fades and the island's spring jump straight to their end state.
//!
//! The value is cached for about a second, like the language file: painters may ask once per frame and button without
//! a system call each time, and a change in Settings shows up on the next frames.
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
