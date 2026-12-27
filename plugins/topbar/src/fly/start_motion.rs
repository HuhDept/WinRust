//! topbar flyouts: what moves in Start's Windows 10 layout. The wheel's scroll glides, the list and the letters fade into
//! each other, and the rail opens by itself under the pointer. With Windows' animation effects off all of it is there at once.

use super::*;
use super::draw::CANVAS;
use crate::surface::Surface;

pub(super) const RAIL_TIMER: usize = 0x539;
const RAIL_WAIT: u32 = 200; // ms on the rail before it opens: a pointer that only crosses it opens nothing
const RAIL_MS: f32 = 280.0;
const VIEW_MS: f32 = 340.0;
const GLIDE_MS: f32 = 80.0; // the time to do 63 % of what is left

/// A scroll on its way: where it is, where it goes and when it last moved.
#[derive(Clone, Copy)]
struct Glide { at: f32, to: i32, shown: i32, ms: u64 }

/// The list as it was before it changed, fading out over the new one.
struct View { old: Surface, rc: RECT, t0: u64, grow: bool }

thread_local! {
    static GLIDES: Cell<[Option<Glide>; 2]> = const { Cell::new([None; 2]) }; // of the list, of the tiles
    static VIEW: RefCell<Option<View>> = const { RefCell::new(None) };
    static RAIL_T: Cell<(f32, u64)> = const { Cell::new((0.0, 0)) }; // how far it is open, and when that was
    static RAIL_ARMED: Cell<bool> = const { Cell::new(false) }; // the timer runs
    static RAIL_SHUT: Cell<bool> = const { Cell::new(false) }; // closed by a click: stays so until the pointer goes away
}

fn scrolls<R>(i: usize, f: impl FnOnce(&Cell<i32>) -> R) -> R {
    if i == 0 { SCROLL_Y.with(f) } else { TILES_Y.with(f) }
}

impl Glide {
    fn step(&mut self, now: u64) {
        let dt = now.saturating_sub(self.ms).min(50) as f32;
        self.at += (self.to as f32 - self.at) * (1.0 - (-dt / GLIDE_MS).exp());
        if (self.at - self.to as f32).abs() < 0.5 { self.at = self.to as f32; }
        self.shown = self.at.round() as i32;
        self.ms = now;
    }
}

/// The glide of `scroll`, unless something else has moved it since.
fn running(i: usize) -> Option<Glide> {
    GLIDES.get()[i].filter(|g| scrolls(i, |s| s.get()) == g.shown)
}

fn keep(i: usize, g: Option<Glide>) {
    let mut all = GLIDES.get();
    all[i] = g;
    GLIDES.set(all);
}

/// Where the list (0) or the tiles (1) will stand when they stop: the next notch counts from there.
pub(super) fn scroll_goal(i: usize) -> i32 {
    running(i).map_or_else(|| scrolls(i, |s| s.get()), |g| g.to)
}

/// Scrolls there, gliding when `smooth` (a wheel; a touchpad already sends small parts).
pub(super) unsafe fn scroll_to(i: usize, to: i32, smooth: bool) {
    if !smooth || !start_win10() || !winrust_common::motion::enabled() {
        keep(i, None);
        scrolls(i, |s| s.set(to));
        return;
    }
    let now = now_ms();
    let from = scrolls(i, |s| s.get());
    let mut g = running(i).unwrap_or(Glide { at: from as f32, to, shown: from, ms: now.saturating_sub(16) });
    g.to = to;
    g.step(now);
    scrolls(i, |s| s.set(g.shown));
    keep(i, Some(g).filter(|g| g.shown != to));
}

pub(super) fn gliding() -> bool { (0..2).any(|i| running(i).is_some()) }

/// The next frame of the scrolls that glide.
pub(super) unsafe fn step_glides() {
    for i in 0..2 {
        let Some(mut g) = running(i) else { keep(i, None); continue };
        g.step(now_ms());
        scrolls(i, |s| s.set(g.shown));
        keep(i, Some(g).filter(|g| g.shown != g.to));
    }
}

/// The list is about to show something else: keeps its picture to fade it out, growing if `grow` (the letters come closer
/// and give way to the list).
pub(super) fn view_changes(grow: bool) {
    unsafe {
        if !start_win10() || FLY.get() != Some(Kind::Start) || fly_glass(Kind::Start) || !winrust_common::motion::enabled() { return; }
        let rc = r(STRIP_W, list_y(), list_end(size(Kind::Start).0), start_vp_bottom());
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        let mut old = Surface::default();
        let kept = CANVAS.with_borrow(|c| !c.dc.is_null() && old.resize(c.dc, w, h, true) && BitBlt(old.dc, 0, 0, w, h, c.dc, rc.left, rc.top, SRCCOPY) != 0);
        VIEW.set(kept.then(|| View { old, rc, t0: now_ms(), grow }));
    }
}

pub(super) fn forget_motion() {
    VIEW.set(None);
    GLIDES.set([None; 2]);
    RAIL_T.set((0.0, 0));
    RAIL_ARMED.set(false);
    RAIL_SHUT.set(false);
}

/// How much of the change of view is still to come: 1 to 0.
unsafe fn view_left(v: &View) -> f32 {
    let t = (now_ms().saturating_sub(v.t0) as f32 / VIEW_MS).min(1.0);
    (1.0 - t).powi(3)
}

/// Paints what is left of the old view over the new one.
pub(super) unsafe fn paint_view(dc: HDC) {
    let done = VIEW.with_borrow(|v| {
        let Some(v) = v else { return false };
        let left = view_left(v);
        if left <= 0.0 { return true; }
        winrust_common::dwrite::flush_text_frame();
        let (w, h) = (v.rc.right - v.rc.left, v.rc.bottom - v.rc.top);
        let by = if v.grow { 0.15 * (1.0 - left) } else { 0.0 };
        let (dx, dy) = ((w as f32 * by) as i32, (h as f32 * by) as i32);
        let saved = SaveDC(dc);
        IntersectClipRect(dc, v.rc.left, v.rc.top, v.rc.right, v.rc.bottom);
        SetStretchBltMode(dc, HALFTONE);
        let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: (left * 255.0) as u8, AlphaFormat: 0 };
        AlphaBlend(dc, v.rc.left - dx, v.rc.top - dy, w + 2 * dx, h + 2 * dy, v.old.dc, 0, 0, w, h, blend);
        RestoreDC(dc, saved);
        BUSY.set(true);
        false
    });
    if done { VIEW.set(None); }
}

/// A letter of the grid while the grid comes: they start further apart and draw together.
pub(super) unsafe fn letter_rect(rc: RECT) -> RECT {
    VIEW.with_borrow(|v| {
        let Some(v) = v.as_ref().filter(|v| !v.grow) else { return rc };
        let by = 0.35 * view_left(v);
        let (cx, cy) = ((v.rc.left + v.rc.right) / 2, (v.rc.top + v.rc.bottom) / 2);
        let dx = (((rc.left + rc.right) / 2 - cx) as f32 * by) as i32;
        let dy = (((rc.top + rc.bottom) / 2 - cy) as f32 * by) as i32;
        RECT { left: rc.left + dx, top: rc.top + dy, right: rc.right + dx, bottom: rc.bottom + dy }
    })
}

/// How far the rail is open, 0 to 1.
pub(super) unsafe fn rail_open_t() -> f32 {
    let goal = RAIL_OPEN.get() as u8 as f32;
    let ((t, ms), now) = (RAIL_T.get(), now_ms());
    let by = now.saturating_sub(ms).min(if t == 0.0 || t == 1.0 { 16 } else { 50 }) as f32 / RAIL_MS; // the first frame after a rest must not jump
    let t = if winrust_common::motion::enabled() { t + (goal - t).clamp(-by, by) } else { goal };
    RAIL_T.set((t, now));
    if t != goal { BUSY.set(true); }
    ease(t)
}

/// A click opens or closes the rail.
pub(super) fn set_rail(open: bool) {
    RAIL_OPEN.set(open);
    RAIL_SHUT.set(!open);
}

/// The pointer is at `x` of Start (outside: -1), with the button down if `held`.
pub(super) unsafe fn rail_hover(hw: HWND, x: i32, held: bool) {
    if !start_win10() { return; }
    let open = RAIL_OPEN.get();
    if !(0..sc(if open { RAIL_OPEN_W } else { STRIP_W })).contains(&x) {
        RAIL_SHUT.set(false);
        if RAIL_ARMED.replace(false) { KillTimer(hw, RAIL_TIMER); }
        if open {
            RAIL_OPEN.set(false);
            OVER.set(None);
            InvalidateRect(hw, null(), 0);
        }
    } else if !open && !held && !RAIL_SHUT.get() && !asks_power() && !RAIL_ARMED.replace(true) {
        start_bar::entered(hw); // the rail is at the panel's edge
        SetTimer(hw, RAIL_TIMER, RAIL_WAIT, None);
    }
}

/// The pointer stayed on the rail.
pub(super) unsafe fn rail_due(hw: HWND) {
    KillTimer(hw, RAIL_TIMER);
    if RAIL_ARMED.replace(false) && !RAIL_SHUT.get() && !asks_power() {
        start_bar::entered(hw);
        RAIL_OPEN.set(true);
        InvalidateRect(hw, null(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glide_always_nears_its_goal_and_stops_on_it() {
        let mut g = Glide { at: 0.0, to: 60, shown: 0, ms: 0 };
        let mut last = 0;
        for f in 1..60 {
            g.step(f * 16);
            assert!(g.shown >= last && g.shown <= 60);
            last = g.shown;
        }
        assert_eq!(g.at, 60.0);
        assert!({ let mut g = Glide { at: 0.0, to: 60, shown: 0, ms: 0 }; g.step(16); g.shown > 5 && g.shown < 30 }, "the first frame moves, but not all the way");
    }

    #[test]
    fn a_scroll_moved_by_something_else_ends_the_glide() {
        SCROLL_Y.set(10);
        keep(0, Some(Glide { at: 10.0, to: 70, shown: 10, ms: 0 }));
        assert_eq!(scroll_goal(0), 70);
        SCROLL_Y.set(0);
        assert_eq!((scroll_goal(0), gliding()), (0, false));
    }

    #[test]
    fn the_rail_opens_under_a_pointer_that_stays_and_not_again_after_a_click() {
        super::super::start_pins_ui::win10::tests::ON.set(true);
        let hw = unsafe { CreateWindowExW(WS_EX_NOACTIVATE, wide("STATIC").as_ptr(), null(), WS_POPUP, -32000, -32000, 100, 100, null_mut(), null_mut(), GetModuleHandleW(null()), null()) };
        assert!(!hw.is_null());
        FH.set(hw);
        FLY.set(Some(Kind::Start));
        // through the window's own procedure: the timer must get past the other panels' one
        let at = |x: i32, held| unsafe {
            rail_hover(hw, x, held);
            super::super::wnd::proc(hw, WM_TIMER, RAIL_TIMER, 0);
            RAIL_OPEN.get()
        };
        assert!(!at(sc(STRIP_W), false), "beside the rail");
        assert!(!at(5, true), "a drag");
        unsafe { rail_hover(hw, 5, false); rail_hover(hw, sc(STRIP_W), false); rail_due(hw); }
        assert!(!RAIL_OPEN.get(), "it only crossed the rail");
        assert!(at(5, false) && at(sc(RAIL_OPEN_W) - 1, false) && !at(sc(RAIL_OPEN_W), false));
        assert!(at(5, false));
        set_rail(false);
        assert!(!at(5, false), "closed by a click");
        assert!(!at(-1, false) && at(5, false), "back from outside");
        unsafe {
            rail_hover(hw, -1, false);
            FH.set(null_mut());
            FLY.set(None);
            DestroyWindow(hw);
        }
    }
}
