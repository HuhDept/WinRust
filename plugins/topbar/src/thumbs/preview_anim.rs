//! The previews fade in and rise from the bar, and fade out once the pointer has left, as Windows 11's do.
use super::*;
use super::preview_wnd::{hide_preview, hovering};

pub(super) const TIMER: usize = 2;
const OPEN_MS: f32 = 160.0;
const CLOSE_MS: f32 = 110.0;
const TRAVEL: i32 = 12; // logical px

#[derive(Clone, Copy)]
struct Fade {
    t0: u64,
    from: f32,
    to: f32,
    rest: (i32, i32), // the window's place once it is there
    btn: i32,
}

thread_local! {
    static FADE: Cell<Option<Fade>> = const { Cell::new(None) };
}

/// 0 (gone) to 1 (there) at `ms` after the start: quick at first, then settling.
fn progress(from: f32, to: f32, ms: f32) -> f32 {
    let t = (ms / if to > from { OPEN_MS } else { CLOSE_MS }).clamp(0.0, 1.0);
    from + (to - from) * (1.0 - (1.0 - t).powi(3))
}

impl Fade {
    fn at(self, now: u64) -> f32 {
        progress(self.from, self.to, now.saturating_sub(self.t0) as f32)
    }
}

/// See-through while it fades. With the glass background it only moves: that one needs a window that is not layered.
unsafe fn set_alpha(pv: HWND, p: f32) {
    let ex = GetWindowLongPtrW(pv, GWL_EXSTYLE);
    let layered = ex & WS_EX_LAYERED as isize != 0;
    if opt(Opt::PreviewGlass) != 0 {
        if layered { SetWindowLongPtrW(pv, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize)); }
        return;
    }
    if !layered { SetWindowLongPtrW(pv, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize); }
    SetLayeredWindowAttributes(pv, 0, (p * 255.0) as u8, LWA_ALPHA);
}

/// Where the window stands at `p`: it comes from the bar's side.
fn place((x, y): (i32, i32), p: f32, travel: i32) -> (i32, i32) {
    let d = ((1.0 - p) * travel as f32).round() as i32;
    match crate::second::current_edge() {
        workarea::Edge::Top => (x, y - d),
        workarea::Edge::Bottom => (x, y + d),
        workarea::Edge::Left => (x - d, y),
        workarea::Edge::Right => (x + d, y),
    }
}

/// Shows the preview window at `rest`, `w` by `h`. Another button's previews come in from half way, not from nothing.
pub(super) unsafe fn show(pv: HWND, btn: i32, rest: (i32, i32), w: i32, h: i32) {
    let now = now_ms();
    let from = match FADE.get() {
        _ if !winrust_common::motion::enabled() => 1.0,
        Some(f) if f.btn == btn => f.at(now),
        Some(f) => f.at(now).min(0.5),
        None => 0.0,
    };
    FADE.set(Some(Fade { t0: now, from, to: 1.0, rest, btn }));
    set_alpha(pv, from);
    let (x, y) = place(rest, from, sc(TRAVEL));
    SetWindowPos(pv, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    if from < 1.0 { winrust_common::frames::next(pv, TIMER); }
}

/// The pointer has left: fades the previews out, then hides them.
pub(super) unsafe fn leave(pv: HWND) {
    let Some(f) = FADE.get().filter(|_| winrust_common::motion::enabled() && opt(Opt::PreviewGlass) == 0) else { return hide_preview() };
    let now = now_ms();
    KillTimer(pv, 1);
    FADE.set(Some(Fade { t0: now, from: f.at(now), to: 0.0, ..f }));
    winrust_common::frames::next(pv, TIMER);
}

/// The previews are hidden.
pub(super) unsafe fn stop(pv: HWND) {
    if !pv.is_null() { KillTimer(pv, TIMER); }
    FADE.set(None);
}

pub(super) unsafe fn step(pv: HWND) {
    KillTimer(pv, TIMER);
    let Some(mut f) = FADE.get() else { return };
    let now = now_ms();
    let p = f.at(now);
    if f.to == 0.0 {
        if p <= 0.0 || fly::any_open() { return hide_preview(); }
        if hovering(pv) { // back on it in time
            f = Fade { t0: now, from: p, to: 1.0, ..f };
            FADE.set(Some(f));
            SetTimer(pv, 1, 150, None);
        }
    }
    set_alpha(pv, p);
    let (x, y) = place(f.rest, p, sc(TRAVEL));
    SetWindowPos(pv, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    if p != f.to { winrust_common::frames::next(pv, TIMER); }
}

#[cfg(test)]
#[test]
fn a_fade_ends_exactly_where_it_should() {
    assert_eq!((progress(0.0, 1.0, 0.0), progress(0.0, 1.0, OPEN_MS), progress(0.0, 1.0, 9000.0)), (0.0, 1.0, 1.0));
    assert_eq!((progress(1.0, 0.0, 0.0), progress(1.0, 0.0, CLOSE_MS)), (1.0, 0.0));
    assert_eq!(progress(0.3, 0.0, CLOSE_MS), 0.0); // left while it was still coming in
    assert!(progress(0.0, 1.0, OPEN_MS / 2.0) > 0.8);
}
