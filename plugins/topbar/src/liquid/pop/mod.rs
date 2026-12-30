//! Glass panels flow out of the button they belong to, like a drop, and back into it.
//!
//! The motion is shown by a window of its own that lies over the panel and lets every click through. The panel itself is
//! there from the start, all but unseen, so clicks and typing never wait; when the drop has come to rest the panel is shown
//! and the window over it goes one frame later. A panel that closes is gone at once: only its last picture flows back.

mod dib;
mod funnel;
pub(crate) mod genie;
mod inner;
pub(super) mod shape;
mod warp;
#[cfg(test)]
mod tests;

use super::*;
pub(super) use dib::Dib;
pub(crate) use inner::{Pane, clear as clear_inner, draw as draw_inner, step as step_inner};
pub(crate) use shape::Area;
use shape::Motion;
use std::time::Instant;
use warp::{Picture, Target, warp};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT, GetWindowDpiAwarenessContext, SetThreadDpiAwarenessContext};

const TIMER: usize = 0x504F;
const GENIE: usize = 0x5050;
const FIRST: f32 = 0.008; // the first frame is this far on its way
const CALM: f32 = 0.95; // from here on it moves so little that a paint of the panel is not seen in it

struct Pop {
    owner: isize, // the panel; 0 once it is closed
    key: u8,      // which panel: opened again while it still flows back, it turns round
    from: Area,
    at: Area, // where the panel is
    pic: Picture,
    motion: Motion,
    quick: f32,
    way: Option<Way>, // None: at rest
    held: bool,       // the panel has something new to paint (`holds`)
}

/// What a pop on its way needs.
struct Way {
    over: HWND,
    dib: Dib,
    last: Instant,
    ending: bool, // the panel is shown: the window over it goes with the next frame
}

impl Drop for Way {
    fn drop(&mut self) {
        unsafe {
            aside(self.over, false);
            KillTimer(self.over, TIMER);
            DestroyWindow(self.over);
        }
    }
}

thread_local! { static POPS: RefCell<Vec<Pop>> = const { RefCell::new(Vec::new()) }; }

/// Nothing moves with Windows' animation effects off, over an app that fills the screen, or in a picture for a file.
pub(super) fn moves() -> bool {
    winrust_common::motion::enabled() && PICTURE.get().is_none() && !crate::FULLSCREEN.load(Relaxed)
}

pub(super) unsafe fn rect_of(hwnd: HWND) -> [i32; 4] {
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut r);
    [r.left, r.top, r.right, r.bottom]
}

/// Runs `f` in the coordinates the window `owner` lives in.
pub(super) unsafe fn as_seen_by<R>(owner: HWND, f: impl FnOnce() -> R) -> R {
    let ctx: DPI_AWARENESS_CONTEXT = GetWindowDpiAwarenessContext(owner);
    let was = if ctx.is_null() { ctx } else { SetThreadDpiAwarenessContext(ctx) };
    let out = f();
    if !was.is_null() { SetThreadDpiAwarenessContext(was); }
    out
}

/// The window `owner`, about to be shown, comes out of `from` (px on the screen) once it has painted. `key`: which panel it
/// is; `quick`: how much faster than usual.
pub(crate) unsafe fn enter(owner: HWND, key: u8, from: Area, quick: f32) {
    if !moves() {
        return POPS.with_borrow_mut(|p| p.retain(|p| p.owner != owner as isize));
    }
    let back = POPS.with_borrow_mut(|p| {
        p.retain(|p| p.owner != owner as isize);
        let i = p.iter().position(|p| p.owner == 0 && p.key == key)?;
        Some(p.swap_remove(i).motion)
    });
    blank(owner);
    let motion = Motion { out: true, ..back.unwrap_or(Motion::START) };
    POPS.with_borrow_mut(|p| p.push(Pop { owner: owner as isize, key, from, at: [0.0; 4], pic: Picture::default(), motion, quick, way: None, held: false }));
}

/// It comes out of `from` after all: it was moved to another bar.
pub(crate) fn aim(owner: HWND, from: Area) {
    let gone = POPS.with_borrow_mut(|p| {
        let p = p.iter_mut().find(|p| p.owner == owner as isize)?;
        p.from = from;
        let r = unsafe { rect_of(owner) };
        let room = p.way.as_ref()?.dib.room;
        if r[0] >= room[0] && r[1] >= room[1] && r[2] <= room[2] && r[3] <= room[3] { return None; }
        // its window does not reach there: it begins again at the new place
        (p.pic, p.motion, p.at) = (Picture::default(), Motion::START, [0.0; 4]);
        p.way.take()
    });
    drop(gone); // the list is free: its window goes with it
}

/// A window that is shown again must not show what it had last time.
unsafe fn blank(owner: HWND) {
    let r = rect_of(owner);
    if r[2] > r[0] && r[3] > r[1] && GetWindowLongPtrW(owner, GWL_EXSTYLE) & WS_EX_LAYERED as isize != 0 && let Some(d) = Dib::new(r) {
        d.show(owner);
    }
}

/// The panel must not paint now (a paint takes several frames): it is on the fast part of its way out. It is asked to again
/// a moment later. A panel of another size is painted at once.
pub(crate) unsafe fn holds(owner: HWND) -> bool {
    POPS.with_borrow_mut(|pops| {
        let Some(p) = pops.iter_mut().find(|p| p.owner == owner as isize && p.way.is_some()) else { return false };
        let r = rect_of(owner);
        let fast = p.motion.out && p.motion.long.0 <= CALM && moves() && p.pic.whole().is_some_and(|(_, w, h)| (w, h) == (r[2] - r[0], r[3] - r[1]));
        p.held |= fast;
        fast
    })
}

/// `present` has a new frame of `owner`: how opaque the panel itself is shown (255, or all but unseen under its drop).
pub(super) unsafe fn frame(owner: HWND, px: &[u32], w: i32, h: i32) -> u8 {
    POPS.with_borrow_mut(|pops| {
        let Some(p) = pops.iter_mut().find(|p| p.owner == owner as isize) else { return 255 };
        let was = p.pic.whole().map(|(_, w, h)| (w, h));
        let old = p.at;
        p.at = rect_of(owner).map(|v| v as f32);
        p.pic.set(px, w, h, p.way.is_some() || was.is_none());
        if let Some((_, h0)) = was.filter(|_| p.way.is_none()) {
            // another height: it stretches from the old one
            if p.quick > 1.0 || (h0 - h).abs() < 5 || !moves() { return 255; }
            let far = |a: Area| if (p.from[1] - a[1]).abs() < (p.from[3] - a[3]).abs() { a[3] - p.from[3] } else { p.from[1] - a[1] };
            let k = far(old) / far(p.at).max(1.0);
            if !k.is_finite() || !(0.2..3.0).contains(&k) { return 255; }
            p.motion = Motion { long: (k.clamp(0.4, 1.8), 0.0), ..Motion::WHOLE };
            p.pic.halve();
        }
        if p.way.is_none() {
            if !start(p, owner, old) { return 255; }
            step(p, FIRST);
        } else if p.way.as_ref().is_some_and(|w| w.ending) {
            return 255;
        }
        1
    })
}

/// Makes the window over `p`. False: there is none, and the panel is shown as it is.
unsafe fn start(p: &mut Pop, near: HWND, old: Area) -> bool {
    let (w, h) = (p.at[2] - p.at[0], p.at[3] - p.at[1]);
    let air = (0.05 * w.max(h)).ceil() + 4.0;
    let old = if old[2] > old[0] { old } else { p.at };
    let all = |i: usize| (p.from[i].min(p.at[i]).min(old[i]) - air).floor() as i32;
    let end = |i: usize| (p.from[i].max(p.at[i]).max(old[i]) + air).ceil() as i32;
    let room = [all(0), all(1), end(2), end(3)];
    let Some(dib) = Dib::new(room) else { return false };
    let over = as_seen_by(near, || window());
    if over.is_null() { return false; }
    aside(over, true); // no glass sees it
    p.way = Some(Way { over, dib, last: Instant::now(), ending: false });
    true
}

unsafe fn window() -> HWND {
    let hi = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
    let class = crate::wide("topbar_pop");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi, lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
    let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
    CreateWindowExW(ex, class.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hi, std::ptr::null())
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp == TIMER => tick(hwnd),
        WM_TIMER if wp == GENIE => genie::tick(),
        WM_NCHITTEST => return HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

unsafe fn tick(over: HWND) {
    // a pop that is over is dropped only after the list is free again: its window goes with it
    let gone = POPS.with_borrow_mut(|pops| {
        let i = pops.iter().position(|p| p.way.as_ref().is_some_and(|w| w.over == over))?;
        let p = &mut pops[i];
        let way = p.way.as_mut()?;
        if p.owner != 0 && IsWindow(p.owner as HWND) == 0 { return pops.swap_remove(i).way; }
        if way.ending {
            p.pic.rest();
            return p.way.take();
        }
        let now = Instant::now();
        let dt = now.duration_since(std::mem::replace(&mut way.last, now)).as_secs_f32();
        if p.owner != 0 { p.at = rect_of(p.owner as HWND).map(|v| v as f32); }
        if step(p, dt.min(0.05)) { None } else { pops.swap_remove(i).way }
    });
    drop(gone);
}

/// The next frame, `dt` seconds later. False: a closed panel is all gone.
unsafe fn step(p: &mut Pop, dt: f32) -> bool {
    let _t = Span::new("pop");
    p.motion.step(if moves() { dt * p.quick } else { 10.0 });
    if p.motion.long.0 > CALM && std::mem::take(&mut p.held) {
        InvalidateRect(p.owner as HWND, std::ptr::null(), 0);
    }
    let Some(way) = &mut p.way else { return true };
    if p.motion.over() {
        if !p.motion.out { return false; }
        p.motion = Motion::WHOLE;
        way.ending = true;
    }
    let (at, (w, _)) = ((way.dib.room[0] as f32, way.dib.room[1] as f32), way.dib.size());
    let px = way.dib.px();
    px.fill(0);
    let corner = 0.0; // it is in the picture already
    let shape = p.motion.shape(p.from, p.at);
    warp(&p.pic, &shape, corner, if way.ending { 1.0 } else { p.motion.alpha() }, Target { px, w: w as usize, at });
    if p.owner != 0 && let Some(pic) = p.pic.whole() {
        let room = way.dib.room;
        tail::flowing(p.owner as HWND, pic, p.at, shape.edges(), tail::grown(p.motion.wide.0), way.dib.px(), room);
    }
    way.dib.show(way.over);
    if IsWindowVisible(way.over) == 0 {
        SetWindowPos(way.over, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    if way.ending {
        show_whole(p);
    }
    winrust_common::frames::next(p.way.as_ref().unwrap().over, TIMER);
    true
}

/// The panel itself, as it was painted last.
unsafe fn show_whole(p: &Pop) {
    let (hwnd, Some((px, w, h))) = (p.owner as HWND, p.pic.whole()) else { return };
    let r = rect_of(hwnd);
    if let Some(mut d) = Dib::new([r[0], r[1], r[0] + w, r[1] + h]) {
        d.px().copy_from_slice(px);
        d.show(hwnd);
        live::settled(hwnd);
        tail::painted(hwnd, px, w, h);
    }
}

/// The panel `owner` is about to close: its picture flows back into the button.
pub(crate) unsafe fn leave(owner: HWND) {
    tail::gone(owner);
    let gone = POPS.with_borrow_mut(|pops| {
        let i = pops.iter().position(|p| p.owner == owner as isize)?;
        let ready = moves() && IsWindowVisible(owner) != 0 && pops[i].pic.whole().is_some();
        if ready {
            let p = &mut pops[i];
            if let Some((px, w, h)) = live::last(owner) { p.pic.set(&px, w, h, true); }
            p.at = rect_of(owner).map(|v| v as f32);
            p.pic.halve();
            p.motion.out = false;
            if let Some(w) = &mut p.way { w.ending = false; }
            if p.way.is_some() || start(p, owner, p.at) {
                p.owner = 0;
                step(p, FIRST); // over the panel before that is gone
                return None;
            }
        }
        Some(pops.swap_remove(i))
    });
    drop(gone);
}

/// Everything on its way is gone at once: an app takes the whole screen, or a picture of it is taken.
pub(crate) fn stop() {
    let gone = POPS.with_borrow_mut(|p| {
        let (gone, stay): (Vec<_>, Vec<_>) = p.drain(..).partition(|p| p.owner == 0);
        *p = stay;
        gone
    });
    drop(gone);
}
