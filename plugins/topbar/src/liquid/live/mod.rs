//! Live glass: what moves behind a surface moves in its glass as it happens.
//!
//! One thread waits for the screen to change (`feed`), copies what lies behind each surface that is touched, has the GPU make
//! the glass anew and shows it, with the icons and text of the last paint laid over it (`layer`). The thread of the windows is
//! asked for nothing but, after a paint, that layer; a surface that shows its frames itself (the dock with its icons up) is
//! asked to paint. Without a feed (a game, the lock screen, a turned monitor) everything is as without live glass.

mod feed;
mod layer;
mod share;
mod turn;
mod veil;
mod work;
#[cfg(test)]
mod tests;

use super::*;
use super::capture::Area;
use super::fade::{Cache, Key};
use super::pop::Dib;
pub(crate) use layer::Lens;
use layer::{GROUNDS, Layer};
use std::sync::{Arc, MutexGuard};
pub(crate) use share::shared;
pub(crate) use veil::{pause, shot_key, unveil, veil, veiled};
pub(crate) use work::on;
pub(super) use work::stop;

/// The glass of a surface as the feed has it last.
struct Glass {
    serial: u64,
    px: Vec<u32>, // corners cut
    spans: Vec<(i32, i32)>,
}

/// Who shows the frames of a surface.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shown {
    Away,   // nobody now: on its way in or out, or not painted yet
    Itself, // the surface: asked to paint when there is new glass
    Here,   // we do, over the layer
}

/// A surface with live glass.
struct Surf {
    key: Key, // what its glass is made for, without a serial
    want: Area,
    scene: Area,
    scale: f32,
    cap: Vec<u32>,
    cap_at: Area, // where `cap` is
    serial: u64,
    glass: Option<Glass>,
    layer: Option<Layer>,
    shown: Shown,
    dim: u8,
    painted: u64,    // when it painted last, ms
    seen: u64,       // the glass on screen
    due: bool,       // looked at again without a change
    asked: u64,      // when it was asked for a layer or a paint, ms
    dib: Option<Dib>,
    pacer: isize,
    calm: Option<Vec<u16>>, // see `lens::calming`
    beat: u64, // the surface has a copy of its own of this serial, newer than ours (see `turn`)
    room: (Vec<u8>, Vec<u32>), // memory for the next glass
}
// SAFETY: the window and device context handles in it are used under its lock only
unsafe impl Send for Surf {}

static BOOK: Mutex<Vec<(isize, Arc<Mutex<Surf>>)>> = Mutex::new(Vec::new());

fn book() -> MutexGuard<'static, Vec<(isize, Arc<Mutex<Surf>>)>> {
    BOOK.lock().unwrap_or_else(|e| e.into_inner())
}

fn find(id: isize) -> Option<Arc<Mutex<Surf>>> {
    book().iter().find(|(h, _)| *h == id).map(|(_, s)| s.clone())
}

/// The windows' thread never waits long for ours.
fn soon(s: &Mutex<Surf>) -> Option<MutexGuard<'_, Surf>> {
    for _ in 0..40 {
        match s.try_lock() {
            Ok(g) => return Some(g),
            Err(std::sync::TryLockError::Poisoned(e)) => return Some(e.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => std::thread::sleep(Duration::from_micros(200)),
        }
    }
    None
}

/// A frame of `hwnd` is about to be painted over glass for `key`: gives `e` the live glass, or at least the newest copy of
/// the screen. True: `e` has the glass.
pub(super) fn fill(hwnd: HWND, key: Key, want: Area, scene: Area, e: &mut Cache) -> bool {
    if !work::wake() {
        return false;
    }
    let id = hwnd as isize;
    let s = {
        let mut all = book();
        match all.iter().find(|(h, _)| *h == id) {
            Some((_, s)) => s.clone(),
            None => {
                let s = Arc::new(Mutex::new(Surf { key, want, scene, scale: 1.0, cap: Vec::new(), cap_at: Area::default(), serial: 0, glass: None, layer: None, shown: Shown::Away, dim: 0, painted: 0, seen: 0, due: false, asked: 0, dib: None, pacer: 0, calm: None, beat: 0, room: Default::default() }));
                all.push((id, s.clone()));
                s
            }
        }
    };
    veil(hwnd);
    let Some(mut s) = soon(&s) else { return false };
    s.scale = crate::SCALE.get();
    if s.key != key || s.want != want {
        (s.key, s.scene) = (key, scene);
        (s.glass, s.layer, s.dib, s.calm) = (None, None, None, None);
        if s.want != want {
            (s.want, s.due) = (want, true);
            s.cap.clear();
        } else {
            s.due = true; // its copy stands, but the glass is another
        }
    }
    if !on() {
        return false;
    }
    if s.leads(e.serial) && let Some(g) = &s.glass {
        if e.key != (Key { serial: g.serial, ..key }) {
            e.baked.clear();
            e.baked.extend_from_slice(&g.px);
            e.spans.clone_from(&g.spans);
            (e.key, e.serial) = (Key { serial: g.serial, ..key }, g.serial);
            (e.cap, e.cap_px) = (Area::default(), Vec::new());
        }
        (e.stale, e.look, e.asked) = (false, None, None);
        e.was.clear();
        return true;
    }
    if s.serial > e.serial && !s.cap.is_empty() {
        (e.cap, e.serial, e.stale, e.look) = (want, s.serial, false, None);
        e.cap_px.clone_from(&s.cap);
    }
    false
}

/// `hwnd` painted a frame over the glass `serial` that it shows itself, or that nobody shows (`away`).
pub(super) fn itself(hwnd: HWND, away: bool, serial: u64) {
    let Some(s) = find(hwnd as isize) else { return };
    let Some(mut s) = soon(&s) else { return };
    (s.shown, s.layer, s.seen) = (if away { Shown::Away } else { Shown::Itself }, None, serial);
    s.painted = unsafe { crate::now_ms() };
}

/// `hwnd` shows a frame painted over the glass `serial`, darkened by `dim`: from here on new glass is shown under it.
pub(super) fn shown(hwnd: HWND, serial: u64, dim: u8) {
    let Some(s) = find(hwnd as isize) else { return };
    let Some(mut s) = soon(&s) else { return };
    (s.shown, s.layer, s.dim, s.seen) = (Shown::Here, None, dim, serial);
    s.painted = unsafe { crate::now_ms() };
    s.pacer = unsafe { super::fade::pacer() } as isize;
    if s.glass.as_ref().is_some_and(|g| g.serial > serial) {
        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) }; // newer glass came while it painted
    }
}

/// `hwnd` is on screen as it was painted last (its pop is over).
pub(super) fn settled(hwnd: HWND) {
    if let Some(s) = find(hwnd as isize) && let Some(mut s) = soon(&s) {
        (s.shown, s.due) = (Shown::Here, true);
        s.pacer = unsafe { super::fade::pacer() } as isize;
    }
}

/// What is behind `hwnd` is to be looked at although nothing tells of a change. False: it has no live glass.
pub(super) fn again(hwnd: HWND) -> bool {
    let Some(s) = find(hwnd as isize).filter(|_| on()) else { return false };
    soon(&s).map(|mut s| s.due = true).is_some()
}

pub(super) fn forget(hwnd: HWND) {
    let gone = {
        let mut all = book();
        all.iter().position(|(h, _)| *h == hwnd as isize).map(|i| all.swap_remove(i))
    };
    drop(gone);
    unveil(hwnd);
}

/// The frame of `hwnd` we showed last.
pub(super) fn last(hwnd: HWND) -> Option<(Vec<u32>, i32, i32)> {
    let s = find(hwnd as isize)?;
    let mut s = soon(&s)?;
    s.layer.as_ref()?;
    let d = s.dib.as_mut()?;
    let (w, h) = d.size();
    Some((unsafe { d.px() }.to_vec(), w, h))
}

impl Surf {
    /// Shows its glass with its layer over it. False: there is no layer for it.
    unsafe fn show(&mut self, hwnd: HWND, room: &mut Vec<u32>) -> bool {
        let (Some(g), Some(l)) = (&self.glass, &self.layer) else { return false };
        let (w, h) = (self.key.w, self.key.h);
        let mut r: RECT = std::mem::zeroed();
        if l.size != (w, h) || GetWindowRect(hwnd, &mut r) == 0 || (r.right - r.left, r.bottom - r.top) != (w, h) {
            return false;
        }
        if self.dib.as_ref().is_none_or(|d| d.size() != (w, h)) {
            self.dib = Dib::new([0, 0, w, h]);
        }
        let Some(d) = &mut self.dib else { return false };
        let out = d.px();
        l.over(&g.px, out, room);
        for (y, &(a, b)) in g.spans.iter().enumerate() {
            let row = y * w as usize;
            for part in [row..row + a as usize, row + b as usize..row + w as usize] {
                out[part.clone()].copy_from_slice(&g.px[part]);
            }
        }
        if self.dim > 0 { crate::dim::darken_pixels(out, self.dim); }
        d.show_there(hwnd);
        super::tail::poke(hwnd);
        self.seen = g.serial;
        true
    }
}

// ---------- the layer, on the windows' own thread ----------

struct Taking {
    id: isize,
    step: usize,
    got: [Option<Vec<u32>>; 2],
    lenses: Vec<Lens>,
}
thread_local! { static TAKING: RefCell<Option<Taking>> = const { RefCell::new(None) }; }

/// The layer of a window is being taken: what is painted now is not for the screen.
pub(crate) fn taking() -> bool {
    TAKING.with_borrow(|t| t.is_some())
}

/// The ground to paint over while a layer is taken.
pub(super) fn ground(hwnd: HWND) -> Option<u32> {
    TAKING.with_borrow(|t| t.as_ref().filter(|t| t.id == hwnd as isize).map(|t| GROUNDS[t.step]))
}

/// Keeps a frame painted for a layer. False: it is one to show.
pub(super) unsafe fn catch(hwnd: HWND, bits: *const u32, w: i32, h: i32) -> bool {
    TAKING.with_borrow_mut(|t| {
        let Some(t) = t else { return false };
        if t.id == hwnd as isize {
            GdiFlush();
            t.got[t.step] = Some(std::slice::from_raw_parts(bits, (w * h) as usize).to_vec());
        }
        true
    })
}

pub(super) fn note_lens(l: Lens) {
    TAKING.with_borrow_mut(|t| if let Some(t) = t && t.step == 0 { t.lenses.push(l); });
}

/// New glass came for `hwnd`, which has painted since its layer was taken: takes it anew and shows it over that glass.
pub(super) unsafe fn asked(hwnd: HWND) {
    let Some(s) = find(hwnd as isize) else { return };
    {
        let Some(s) = soon(&s) else { return };
        if s.layer.is_some() || s.shown != Shown::Here { return; }
        // it is painting all the time: the paint takes the new glass by itself
        let busy = crate::now_ms().saturating_sub(s.painted) < 40 || GetUpdateRect(hwnd, null_mut(), 0) != 0;
        if busy || IsWindowVisible(hwnd) == 0 {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            return;
        }
    }
    let _t = Span::new("layer");
    TAKING.set(Some(Taking { id: hwnd as isize, step: 0, got: [None, None], lenses: Vec::new() }));
    for step in 0..2 {
        TAKING.with_borrow_mut(|t| if let Some(t) = t { t.step = step; });
        RedrawWindow(hwnd, std::ptr::null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
    }
    let Some(Taking { got: [black, grey], lenses, .. }) = TAKING.take() else { return };
    let Some(mut s) = soon(&s) else { return };
    let size = (s.key.w, s.key.h);
    s.layer = black.zip(grey).and_then(|(b, g)| Layer::new(size, [&b, &g], &lenses));
    if s.shown != Shown::Here || !s.show(hwnd, &mut Vec::new()) {
        s.layer = None;
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}
