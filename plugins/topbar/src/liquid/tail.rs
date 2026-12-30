//! The tail of a glass panel: a drop that hangs between its edge and the button it belongs to.
//!
//! It is a small window of its own that belongs to the panel's and lets every click through. The edge and a round tip run
//! together the way water does, and every pixel has the panel's own colour at the same depth under the surface. Where the tail
//! ends it is therefore the panel itself, pixel by pixel, so there is no seam, and the rim runs on around it.

use super::pop::shape::{Area, Spring, spring};
use super::pop::Dib;
use super::*;
use std::cell::RefCell;
use std::time::Instant;

const LONG: f32 = 10.0; // how far the tip reaches
const TIP: f32 = 4.0; // its radius
const MELT: f32 = 12.0; // how softly tip and edge run together
const LEAN: f32 = 6.0; // how far the tip goes aside for a button beyond the panel's corner
const GROW: (f32, f32) = (24.0, 0.5); // how fast (1/s) and how damped it comes out: it wobbles once
const TIMER: usize = 0x5441;
const POKE: u32 = WM_APP + 1; // there is new live glass in the panel

/// The side of the panel it hangs on.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Side { Left, Top, Right, Bottom }

/// Where it is: `u` runs along the panel's edge from its left or upper end, `v` out of it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Place {
    side: Side,
    unit: f32,
    base: f32, // its middle at the edge
    lean: f32, // how far aside the tip is
    from: i32, // its window's first `u`
    wide: i32,
    deep: i32, // px of the panel its window covers
    out: i32,  // px beyond it
}

/// Half as wide as it is at the edge, in units.
fn half() -> f32 { ((TIP + MELT).powi(2) - (LONG - TIP).powi(2)).sqrt() }

/// The tail of `panel` (left, top, right, bottom; its corners round by `corner`) towards the button `from`. None: the panel
/// is too small for one, or lies over the button.
fn place(panel: [i32; 4], from: Area, corner: f32, unit: f32) -> Option<Place> {
    let p = panel.map(|v| v as f32);
    let side = if from[3] <= p[1] { Side::Top } else if from[1] >= p[3] { Side::Bottom } else if from[2] <= p[0] { Side::Left } else if from[0] >= p[2] { Side::Right } else { return None };
    let i = if matches!(side, Side::Top | Side::Bottom) { 0 } else { 1 };
    let (long, mid) = (p[i + 2] - p[i], (from[i] + from[i + 2]) / 2.0 - p[i]);
    let need = corner + half() * unit;
    let deep = (MELT * unit).ceil() as i32 + 1;
    if long < 2.0 * need || p[3 - i] - p[1 - i] < 2.0 * deep as f32 { return None; }
    let base = mid.clamp(need, long - need);
    let lean = (mid - base).clamp(-LEAN * unit, LEAN * unit);
    let reach = half() * unit + lean.abs() + 1.0;
    let a = ((base - reach).floor() as i32).max(0);
    let b = ((base + reach).ceil() as i32).min(long as i32);
    Some(Place { side, unit, base, lean, from: a, wide: b - a, deep, out: (LONG * unit * 1.25).ceil() as i32 + 1 })
}

impl Place {
    /// Its window on the screen.
    fn room(&self, p: [i32; 4]) -> [i32; 4] {
        let (a, b) = (self.from, self.from + self.wide);
        match self.side {
            Side::Top => [p[0] + a, p[1] - self.out, p[0] + b, p[1] + self.deep],
            Side::Bottom => [p[0] + a, p[3] - self.deep, p[0] + b, p[3] + self.out],
            Side::Left => [p[0] - self.out, p[1] + a, p[0] + self.deep, p[1] + b],
            Side::Right => [p[2] - self.deep, p[1] + a, p[2] + self.out, p[1] + b],
        }
    }

    /// How far (`u`, `v`) is outside of the glass when the tail has grown to `k`; under 0: how deep in it.
    fn far(&self, u: f32, v: f32, k: f32) -> f32 {
        let (long, tip, melt) = (LONG * self.unit * k, TIP * self.unit * k, (MELT * self.unit * k).max(0.01));
        let drop = (u - self.base - self.lean * k).hypot(v - long + tip) - tip;
        let h = (melt - (v - drop).abs()).max(0.0) / melt;
        v.min(drop) - h * h * melt / 4.0
    }

    /// The part of the panel's frame it takes its colours from: `deep` rows from the edge in, each `wide` px.
    fn band(&self, px: &[u32], w: i32, h: i32, out: &mut Vec<u32>) {
        out.clear();
        for d in 0..self.deep {
            out.extend((self.from..self.from + self.wide).map(|u| {
                let (x, y) = match self.side { Side::Top => (u, d), Side::Bottom => (u, h - 1 - d), Side::Left => (d, u), Side::Right => (w - 1 - d, u) };
                px[(y * w + x) as usize]
            }));
        }
    }

    /// The pixel `i` along and `v` out of the edge, grown to `k`.
    fn pixel(&self, band: &[u32], i: i32, far: f32) -> u32 {
        if far >= 0.5 { return 0; }
        let depth = (-far - 0.5).clamp(0.0, (self.deep - 1) as f32);
        let at = |d: i32| band[(d.min(self.deep - 1) * self.wide + i) as usize];
        blend(at(depth as i32), at(depth as i32 + 1), depth.fract(), (0.5 - far).min(1.0))
    }

    /// Draws it, grown to `k`, into the pixels of `room`.
    fn draw(&self, band: &[u32], k: f32, px: &mut [u32]) {
        let all = self.deep + self.out;
        let across = matches!(self.side, Side::Left | Side::Right);
        let line = if across { all } else { self.wide };
        for row in 0..all {
            let v = (row - self.deep) as f32 + 0.5;
            for i in 0..self.wide {
                let c = self.pixel(band, i, self.far((self.from + i) as f32 + 0.5, v, k));
                let (x, y) = match self.side { Side::Top => (i, all - 1 - row), Side::Bottom => (i, row), Side::Left => (all - 1 - row, i), Side::Right => (row, i) };
                px[(y * line + x) as usize] = c;
            }
        }
    }

    /// Draws it into the picture `px` of the part `room` of the screen, over the panel `p` whose edge is still `off` px out
    /// of its place. It reaches no farther than it will at rest: it seems to stay at the button while the panel comes.
    fn over(&self, band: &[u32], p: [i32; 4], (off, k): (f32, f32), px: &mut [u32], room: [i32; 4]) {
        let k = k.min(((self.out - 1) as f32 - off) / (LONG * self.unit)).max(0.0);
        for row in (off.floor() as i32 - self.deep)..self.out {
            let v = row as f32 + 0.5 - off;
            for i in 0..self.wide {
                let u = self.from + i;
                let far = self.far(u as f32 + 0.5, v, k);
                if far > v - 0.01 || far >= 0.5 || k == 0.0 { continue; } // the panel as it is there, or nothing
                let (x, y) = match self.side { Side::Top => (p[0] + u, p[1] - 1 - row), Side::Bottom => (p[0] + u, p[3] + row), Side::Left => (p[0] - 1 - row, p[1] + u), Side::Right => (p[2] + row, p[1] + u) };
                if x < room[0] || y < room[1] || x >= room[2] || y >= room[3] { continue; }
                let o = &mut px[((y - room[1]) * (room[2] - room[0]) + x - room[0]) as usize];
                if v > -1.0 || *o != 0 { *o = self.pixel(band, i, far); }
            }
        }
    }
}

/// `t` of the way from `a` to `b`, `cover` of it.
fn blend(a: u32, b: u32, t: f32, cover: f32) -> u32 {
    [0, 8, 16, 24].into_iter().fold(0, |c, s| {
        let (a, b) = ((a >> s & 255) as f32, (b >> s & 255) as f32);
        c | (((a + (b - a) * t) * cover + 0.5) as u32) << s
    })
}

struct Tail {
    owner: isize,
    from: Area,
    corner: f32,
    unit: f32,
    band: Vec<u32>,
    grown: Spring,
    last: Instant,
    shown: Option<Shown>,
}

/// Its window while it is on screen.
struct Shown { hwnd: HWND, place: Place, dib: Dib }

impl Drop for Shown {
    fn drop(&mut self) {
        unsafe {
            WINDOWS.lock().unwrap_or_else(|e| e.into_inner()).retain(|w| w.1 != self.hwnd as isize);
            aside(self.hwnd, false);
            if IsWindow(self.hwnd) != 0 { DestroyWindow(self.hwnd); }
        }
    }
}

thread_local! { static TAILS: RefCell<Vec<Tail>> = const { RefCell::new(Vec::new()) }; }
/// (panel, its tail's window), for the thread that shows live glass.
static WINDOWS: Mutex<Vec<(isize, isize)>> = Mutex::new(Vec::new());

/// The panel `owner`, its corners round by `corner` px, belongs to the button at `from` (px on the screen; None: to nothing
/// that can be pointed at). The tail grows while the panel comes out of it (`flowing`).
pub(crate) fn point(owner: HWND, from: Option<Area>, corner: i32) {
    gone(owner);
    let Some(from) = from else { return };
    TAILS.with_borrow_mut(|t| {
        t.retain(|t| unsafe { IsWindow(t.owner as HWND) } != 0);
        t.push(Tail { owner: owner as isize, from, corner: corner as f32, unit: crate::SCALE.get(), band: Vec::new(), grown: (0.0, 0.0), last: Instant::now(), shown: None });
    });
}

/// The panel `owner` closes, or belongs to another button.
pub(super) fn gone(owner: HWND) {
    let old = TAILS.with_borrow_mut(|t| t.iter().position(|t| t.owner == owner as isize).map(|i| t.swap_remove(i)));
    drop(old); // the list is free: its window goes with it
}

/// The panel moves or stretches: its tail is in the picture of that (`flowing`), or comes again after it.
pub(super) fn hide(owner: HWND) {
    let old = TAILS.with_borrow_mut(|t| t.iter_mut().find(|t| t.owner == owner as isize).and_then(|t| { t.grown = (0.0, 0.0); t.shown.take() }));
    drop(old);
}

/// The panel `owner` is on screen, at rest, with the pixels `px`.
pub(super) unsafe fn painted(owner: HWND, px: &[u32], w: i32, h: i32) {
    TAILS.with_borrow_mut(|all| {
        let Some(t) = all.iter_mut().find(|t| t.owner == owner as isize) else { return };
        let r = pop::rect_of(owner);
        if (r[2] - r[0], r[3] - r[1]) != (w, h) || px.len() != (w * h) as usize { return; }
        let Some(at) = place(r, t.from, t.corner, t.unit) else { return };
        let room = at.room(r);
        if t.shown.as_ref().is_none_or(|s| s.place != at || s.dib.room != room) {
            let hwnd = match t.shown.take() {
                Some(s) => { let h = s.hwnd; keep(s); h }
                None => pop::as_seen_by(owner, || window(owner)),
            };
            if hwnd.is_null() { return; }
            let Some(dib) = Dib::new(room) else { DestroyWindow(hwnd); return };
            let mut list = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
            if !list.iter().any(|w| w.1 == hwnd as isize) { list.push((owner as isize, hwnd as isize)); }
            drop(list);
            aside(hwnd, true); // no glass sees it
            t.shown = Some(Shown { hwnd, place: at, dib });
            t.last = Instant::now();
        }
        at.band(px, w, h, &mut t.band);
        if !pop::moves() { t.grown = (1.0, 0.0); }
        t.show();
    });
}

/// How far the tail has grown when the panel has `wide` (0..1) of its width: not while its end is still a round neck, and
/// whole long before it has stopped swinging.
pub(super) fn grown(wide: f32) -> f32 { crate::smooth(0.7, 0.97, wide) }

/// The panel `owner` flows out of its button or stretches: with its picture at `now`, on the way to `at`, its tail is drawn too.
pub(super) fn flowing(owner: HWND, (px, w, h): (&[u32], i32, i32), at: Area, now: Area, k: f32, to: &mut [u32], room: [i32; 4]) {
    TAILS.with_borrow_mut(|all| {
        let Some(t) = all.iter_mut().find(|t| t.owner == owner as isize) else { return };
        let r = at.map(|v| v as i32);
        if (r[2] - r[0], r[3] - r[1]) != (w, h) { return; } // `px` is of another size
        let Some(p) = place(r, t.from, t.corner, t.unit) else { return };
        let off = match p.side { Side::Top => at[1] - now[1], Side::Bottom => now[3] - at[3], Side::Left => at[0] - now[0], Side::Right => now[2] - at[2] };
        p.band(px, w, h, &mut t.band);
        p.over(&t.band, r, (off, k), to, room);
        t.grown = (1.0, 0.0); // its window goes on from here
    });
}

/// Its window lives on in a new `Shown`.
fn keep(s: Shown) {
    let s = std::mem::ManuallyDrop::new(s);
    // SAFETY: `s` is not dropped, so its pixels are dropped here alone
    drop(unsafe { std::ptr::read(&s.dib) });
}

impl Tail {
    unsafe fn show(&mut self) {
        let Some(s) = &mut self.shown else { return };
        s.place.draw(&self.band, self.grown.0.max(0.0), s.dib.px());
        s.dib.show(s.hwnd);
        if IsWindowVisible(s.hwnd) == 0 { ShowWindow(s.hwnd, SW_SHOWNOACTIVATE); }
        if self.grown != (1.0, 0.0) { winrust_common::frames::next(s.hwnd, TIMER); }
    }
}

/// New live glass was shown in the panel `owner` (any thread).
pub(super) unsafe fn poke(owner: HWND) {
    let at = WINDOWS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|w| w.0 == owner as isize).map(|w| w.1);
    if let Some(w) = at { PostMessageW(w as HWND, POKE, 0, 0); }
}

unsafe fn window(owner: HWND) -> HWND {
    let hi = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
    let class = crate::wide("topbar_tail");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi, lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
    let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
    CreateWindowExW(ex, class.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 1, 1, owner, null_mut(), hi, std::ptr::null())
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp == TIMER => TAILS.with_borrow_mut(|all| {
            KillTimer(hwnd, TIMER);
            let Some(t) = all.iter_mut().find(|t| t.shown.as_ref().is_some_and(|s| s.hwnd == hwnd)) else { return };
            let dt = t.last.elapsed().as_secs_f32().min(0.05);
            t.last = Instant::now();
            t.grown = spring(t.grown, 1.0, GROW, dt);
            if (t.grown.0 - 1.0).abs() < 0.01 && t.grown.1.abs() < 0.1 { t.grown = (1.0, 0.0); }
            t.show();
        }),
        POKE => {
            let owner = TAILS.with_borrow(|all| all.iter().find(|t| t.shown.as_ref().is_some_and(|s| s.hwnd == hwnd)).map(|t| t.owner));
            if let Some(o) = owner && let Some((px, w, h)) = live::last(o as HWND) { painted(o as HWND, &px, w, h); }
        }
        WM_NCHITTEST => return HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

/// The grown tail of a panel at `panel` with the pixels `px`: where it is, and its own pixels.
#[cfg(test)]
pub(crate) fn picture(panel: [i32; 4], from: Area, corner: i32, px: &[u32]) -> Option<([i32; 4], Vec<u32>)> {
    let p = place(panel, from, corner as f32, crate::SCALE.get())?;
    let (room, mut band) = (p.room(panel), Vec::new());
    p.band(px, panel[2] - panel[0], panel[3] - panel[1], &mut band);
    let mut out = vec![0; ((room[2] - room[0]) * (room[3] - room[1])) as usize];
    p.draw(&band, 1.0, &mut out);
    Some((room, out))
}

#[cfg(test)]
mod tests;
