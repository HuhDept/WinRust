//! Animated GIFs. One thread puts the frames together (`winrust_common::gif`) and sends each to the window when its turn comes, so
//! that only one of them is in memory. It works on a copy of the file: the file itself stays free to be moved or deleted.
use crate::{APP, GEN, decode::{Img, MAX_PIXELS, composite_over, turned}, title};
use std::{
    path::Path,
    ptr::null,
    sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}},
    time::{Duration, Instant},
};
use winrust_common::gif::Gif;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::InvalidateRect,
    UI::WindowsAndMessaging::*,
};

const WM_FRAME: u32 = WM_APP + 3; // lparam = Box<(u32, Img, Option<Img>)>
const MAX_FILE: u64 = 256 << 20;

/// The picture on screen is an animation: it is stretched by GDI, there is no time for WIC's filter.
pub(crate) static MOVING: AtomicBool = AtomicBool::new(false);
/// A frame is on its way to the window; the next one waits for it.
static SENT: AtomicBool = AtomicBool::new(false);

/// Plays `path` for load `g` until another picture is loaded; returns at once when it does not move.
pub(crate) fn play(hwnd: isize, g: u32, path: &Path, bg: [u8; 3]) {
    let current = || GEN.load(Relaxed) == g;
    if !current() || !std::fs::metadata(path).is_ok_and(|m| m.len() <= MAX_FILE) {
        return;
    }
    let Some(mut gif) = std::fs::read(path).ok().and_then(|f| Gif::open(f, MAX_PIXELS / 8)) else { return };
    let (w, h) = (gif.size.0 as i32, gif.size.1 as i32);
    let mut due = Instant::now();
    SENT.store(false, Relaxed);
    while current() {
        let Ok((px, stay)) = gif.step() else { return };
        let mut img = Img { w, h, bgra: px.to_vec() };
        let raw = (composite_over(&mut img.bgra, bg) > 0).then(|| Img { w, h, bgra: px.to_vec() }); // for white-paper printing
        // a window that is busy or minimized gets the frames later, not all at once
        while current() && (Instant::now() < due || SENT.load(Relaxed) || unsafe { IsIconic(hwnd as HWND) } != 0) {
            std::thread::sleep(due.saturating_duration_since(Instant::now()).clamp(Duration::from_millis(5), Duration::from_millis(50)));
        }
        SENT.store(true, Relaxed);
        due = Instant::now() + stay;
        let ptr = Box::into_raw(Box::new((g, img, raw)));
        if unsafe { PostMessageW(hwnd as HWND, WM_FRAME, 0, ptr as isize) } == 0 {
            drop(unsafe { Box::from_raw(ptr) });
            return; // the window is gone
        }
    }
}

/// The current decode replaces the previous picture and starts with no rotation.
pub(crate) fn reset() {
    MOVING.store(false, Relaxed);
    APP.with_borrow_mut(|a| (a.turns, a.anim_pbgra) = (0, None));
}

/// Sees every message before the viewer does; Some = it was a frame.
pub(crate) fn message(hwnd: HWND, msg: u32, lp: LPARAM) -> Option<LRESULT> {
    if msg != WM_FRAME {
        return None;
    }
    let (g, mut img, raw) = *unsafe { Box::from_raw(lp as *mut (u32, Img, Option<Img>)) };
    SENT.store(false, Relaxed);
    if g == GEN.load(Relaxed) {
        MOVING.store(true, Relaxed);
        APP.with_borrow_mut(|a| {
            for _ in 0..a.turns {
                img = turned(&img, true);
            }
            a.img_gen = a.img_gen.wrapping_add(1);
            a.img = Some(Arc::new(img));
            a.has_alpha = raw.is_some();
            a.anim_pbgra = raw.map(Arc::new);
        });
        unsafe { InvalidateRect(hwnd, null(), 0) };
        title(hwnd);
    }
    Some(0)
}
