//! A press on glass: the button under the pointer gives way and springs back. Only its glass does; the text stays sharp.

use super::pop::shape::{Spring, spring};
use super::*;
use std::cell::Cell;
use std::time::Instant;

const TIMER: usize = 0x5052;
const DEEP: f32 = 3.0; // px at 100 %, at each side
const IN: (f32, f32) = (42.0, 0.9); // how fast (1/s) and how damped
const BACK: (f32, f32) = (24.0, 0.42); // it swings a little past its size

#[derive(Clone, Copy)]
struct Press {
    hwnd: isize,
    at: (f32, f32),
    s: Spring,
    held: bool,
    hit: bool, // some glass is under the pointer
    last: Instant,
}

thread_local! {
    static PRESS: Cell<Option<Press>> = const { Cell::new(None) };
    static NOW: Cell<isize> = const { Cell::new(0) }; // the window being painted
}

/// The paint of `hwnd` begins.
pub(super) fn begin(hwnd: HWND) { NOW.set(hwnd as isize); }

/// Looks at a message on its way to its window. True: it was the next frame of a press.
pub(crate) unsafe fn note(msg: &MSG) -> bool {
    match msg.message {
        WM_LBUTTONDOWN if crate::mac() && winrust_common::motion::enabled() => {
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(msg.hwnd, &mut r);
            if r.bottom < crate::sc(40) { return false; } // the top bar keeps still
            let at = ((msg.lParam as i16) as f32, ((msg.lParam >> 16) as i16) as f32);
            PRESS.set(Some(Press { hwnd: msg.hwnd as isize, at, s: (0.0, 0.0), held: true, hit: false, last: Instant::now() }));
            InvalidateRect(msg.hwnd, std::ptr::null(), 0);
        }
        WM_LBUTTONUP => if let Some(p) = PRESS.get() { PRESS.set(Some(Press { held: false, ..p })); },
        WM_TIMER if msg.wParam == TIMER => {
            KillTimer(msg.hwnd, TIMER);
            if let Some(p) = PRESS.get().filter(|p| p.hwnd == msg.hwnd as isize) {
                let next = step(p, p.last.elapsed().as_secs_f32().min(0.05));
                PRESS.set(next);
                InvalidateRect(msg.hwnd, std::ptr::null(), 0);
                if next.is_some_and(|n| n.s != p.s || !n.held) { winrust_common::frames::next(msg.hwnd, TIMER); }
            }
            return true;
        }
        _ => {}
    }
    // let go after it stood still: it moves again
    if msg.message == WM_LBUTTONUP && let Some(p) = PRESS.get() { winrust_common::frames::next(p.hwnd as HWND, TIMER); }
    false
}

/// `dt` seconds later. None: it is over, or nothing was hit.
fn step(p: Press, dt: f32) -> Option<Press> {
    let now = Instant::now();
    if !p.hit { return p.held.then_some(Press { last: now, ..p }); }
    let s = if p.held { spring(p.s, 1.0, IN, dt) } else { spring(p.s, 0.0, BACK, dt) };
    let to = p.held as i32 as f32;
    let rests = (s.0 - to).abs() < 0.02 && s.1.abs() < 0.4;
    if rests && !p.held { return None; }
    Some(Press { s: if rests { (1.0, 0.0) } else { s }, last: now, ..p })
}

/// The glass at `r` in a frame of `size`, as it is pressed now.
pub(super) fn squeeze(r: [f32; 4], size: (i32, i32), px: f32) -> [f32; 4] {
    let [x, y, w, h] = r;
    let Some(p) = PRESS.get().filter(|p| p.hwnd == NOW.get()) else { return r };
    let inside = (x..x + w).contains(&p.at.0) && (y..y + h).contains(&p.at.1);
    if !inside || w * h > 0.4 * (size.0 * size.1) as f32 { return r; } // a card that holds others stays
    if !p.hit {
        PRESS.set(Some(Press { hit: true, last: Instant::now(), ..p }));
        unsafe { winrust_common::frames::next(p.hwnd as HWND, TIMER) };
    }
    let d = (p.s.0 * DEEP * px).min(w.min(h) * 0.12);
    [x + d, y + d, w - 2.0 * d, h - 2.0 * d]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_gives_way_springs_back_and_ends() {
        let start = Press { hwnd: 5, at: (20.0, 20.0), s: (0.0, 0.0), held: true, hit: false, last: Instant::now() };
        PRESS.set(Some(start));
        NOW.set(6);
        let (r, size) = ([10.0, 10.0, 60.0, 40.0], (400, 300));
        assert_eq!(squeeze(r, size, 1.0), r); // another window
        NOW.set(5);
        squeeze([0.0, 0.0, 400.0, 300.0], size, 1.0); // the card around it
        assert!(!PRESS.get().unwrap().hit);
        squeeze(r, size, 1.0);
        let mut p = PRESS.get().unwrap();
        assert!(p.hit);
        for _ in 0..40 { p = step(p, 0.01).unwrap(); }
        assert_eq!(p.s, (1.0, 0.0)); // in, and it rests there while it is held
        PRESS.set(Some(p));
        assert_eq!(squeeze(r, size, 1.0), [13.0, 13.0, 54.0, 34.0]);
        assert_eq!(squeeze([100.0, 10.0, 60.0, 40.0], size, 1.0)[0], 100.0); // its neighbour stays
        p.held = false;
        let (mut least, mut n) = (1.0f32, 0);
        while let Some(q) = step(p, 0.01) {
            (p, least, n) = (q, least.min(q.s.0), n + 1);
            assert!(n < 100, "it never rests");
        }
        assert!(least < -0.05 && least > -0.4, "{least}");
        PRESS.set(None);
        assert_eq!(squeeze(r, size, 1.0), r);
        assert!(step(Press { held: false, ..start }, 0.01).is_none()); // a click beside all glass
    }
}
