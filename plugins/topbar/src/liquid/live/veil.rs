//! Our glass is left out of every copy of the screen while it is live: else it would see itself. For a screenshot it is put
//! back into the picture and stands still until that is over.

use super::super::capture::ASIDE;
use super::*;

static VEILED: Mutex<Vec<isize>> = Mutex::new(Vec::new());
static ON: AtomicBool = AtomicBool::new(false);
static STILL_UNTIL: AtomicU64 = AtomicU64::new(0);
const SHOT_MS: u64 = 1200; // how long a program that takes a picture after its key may need for it

fn list() -> std::sync::MutexGuard<'static, Vec<isize>> {
    VEILED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Our windows are left out of copies of the screen now.
pub(crate) fn veiled() -> bool {
    ON.load(Relaxed)
}

/// Leaves `hwnd` out too.
pub(crate) fn veil(hwnd: HWND) {
    let mut all = list();
    if ON.load(Relaxed) && !hwnd.is_null() && !all.contains(&(hwnd as isize)) {
        unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
        all.push(hwnd as isize);
    }
}

/// A window that closed.
pub(crate) fn unveil(hwnd: HWND) {
    let mut all = list();
    if let Some(i) = all.iter().position(|&h| h == hwnd as isize) {
        all.swap_remove(i);
        unsafe { SetWindowDisplayAffinity(hwnd, WDA_NONE) };
    }
}

/// Everything of ours goes out of the copies (`on`) or comes back into them.
pub(super) fn set(on: bool, surfaces: &[isize]) {
    if on {
        let aside = ASIDE.lock().unwrap_or_else(|e| e.into_inner()).for_capture(0);
        {
            let _all = list();
            if ON.swap(true, Relaxed) { return; }
        }
        surfaces.iter().chain(&aside).for_each(|&h| veil(h as HWND));
    } else {
        let mut all = list();
        if ON.swap(false, Relaxed) || !all.is_empty() {
            all.drain(..).for_each(|h| unsafe { _ = SetWindowDisplayAffinity(h as HWND, WDA_NONE) });
        }
    }
}

/// A picture of the screen is about to be taken: the glass stands still and is in it. Quick enough for the keyboard hook.
pub(crate) fn pause() {
    STILL_UNTIL.store(unsafe { crate::now_ms() } + SHOT_MS, Relaxed);
    if veiled() {
        set(false, &[]);
        unsafe { windows_sys::Win32::Graphics::Dwm::DwmFlush() };
    }
}

/// The glass stands still: a picture or a film of the screen is being taken.
pub(super) fn still() -> bool {
    (unsafe { crate::now_ms() }) < STILL_UNTIL.load(Relaxed) || crate::clip::running() || crate::rec::running() || snipping()
}

/// Windows' own capture is in front.
fn snipping() -> bool {
    unsafe {
        let w = GetForegroundWindow();
        let mut class = [0u16; 64];
        let n = GetClassNameW(w, class.as_mut_ptr(), 64).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        // the dimmed screen of the Snipping Tool, of Windows 10's clipping host
        class.contains("ScreenClipping") || class.contains("SnipOverlay") || class.contains("SnippingTool")
    }
}

/// A key that has Windows or another program take a picture of the screen.
pub(crate) fn shot_key(vk: u32, mods: u32) -> bool {
    use crate::i18n::shortcuts::{MOD_SHIFT, MOD_WIN};
    vk == 0x2C || mods & MOD_WIN != 0 && mods & MOD_SHIFT != 0 && (vk == b'S' as u32 || vk == b'R' as u32)
}

#[cfg(test)]
pub(super) fn end_pause() { STILL_UNTIL.store(0, Relaxed); }

#[cfg(test)]
pub(super) fn count() -> usize { list().len() }
