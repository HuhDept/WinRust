//! Task View without Explorer (#4676): the Alt+Tab grid with the bar's own desktops in a strip above it.

use super::*;

mod drag;
mod strip;
use strip::Hit;

const TILE_W: i32 = 168;
const TILE_H: i32 = 112;
const EMPTY_H: i32 = 96; // room for the note on a desktop without windows

#[derive(Default)]
struct View {
    tiles: Vec<RECT>,
    minis: Vec<Vec<RECT>>, // the windows of each desktop, in screen coordinates, back to front
    hover: Option<Hit>,
    press: Option<Hit>,
    empty: Option<RECT>,
}

static ON: AtomicBool = AtomicBool::new(false); // read by the keyboard hook too

thread_local! {
    static VIEW: RefCell<View> = RefCell::new(View::default());
}

pub(crate) fn on() -> bool { ON.load(Relaxed) }

pub(super) fn begin() { ON.store(true, Relaxed); }

pub(super) fn end() {
    ON.store(false, Relaxed);
    unsafe { drag::cancel() };
    VIEW.take();
}

/// Ctrl+Left/Right in Task View go to the desktop beside; with Shift they send the selected window there.
pub(crate) fn key(mods: u32, vk: u16) -> Option<desks::Cmd> {
    use i18n::shortcuts::{MOD_CONTROL, MOD_SHIFT};
    if !on() { return None; }
    let send = mods == MOD_CONTROL | MOD_SHIFT;
    if !send && mods != MOD_CONTROL { return None; }
    match (vk, send) {
        (VK_LEFT, false) => Some(desks::Cmd::Left),
        (VK_RIGHT, false) => Some(desks::Cmd::Right),
        (VK_LEFT, true) => Some(desks::Cmd::SendLeft),
        (VK_RIGHT, true) => Some(desks::Cmd::SendRight),
        _ => None,
    }
}

pub(crate) unsafe fn send_selected(by: isize) {
    if !on() { return; }
    let (cur, count) = desks::state();
    let Some(to) = cur.checked_add_signed(by).filter(|&i| i < count) else { return };
    let Some(w) = SW.with_borrow(|(v, i)| v.get(*i).copied()) else { return };
    if desks::send(w, to) { reload(SWWND.get()); }
}

pub(super) unsafe fn lost_capture(sw: HWND) {
    if drag::moving() { repaint(sw); }
    drag::cancel();
}

/// The windows Task View lists: those of the current desktop.
pub(super) unsafe fn windows() -> Vec<HWND> { desks::here() }

unsafe fn places(wins: &[HWND]) -> Vec<RECT> {
    wins.iter().rev().filter(|&&w| IsIconic(w) == 0).filter_map(|&w| {
        let mut r: RECT = zeroed();
        (GetWindowRect(w, &mut r) != 0).then_some(r)
    }).collect()
}

/// Lays the strip out above the cards `rects` of size `tw` x `th`; moves the cards down and returns the new size.
pub(super) unsafe fn layout(rects: &mut [RECT], tw: i32, th: i32, room: i32) -> (i32, i32) {
    if !on() { return (tw, th); }
    let (cur, count) = desks::state();
    let gap = sc(thumbs::GAP);
    let (mut tiles, sw, sh) = strip::row(count, count < desks::MAX, room, sc(TILE_W), sc(TILE_H), gap);
    let w = tw.max(sw);
    let body = if rects.is_empty() { sc(EMPTY_H) } else { th };
    let shift = |r: &mut RECT, dx: i32, dy: i32| { r.left += dx; r.right += dx; r.top += dy; r.bottom += dy; };
    tiles.iter_mut().for_each(|r| shift(r, (w - sw) / 2, 0));
    rects.iter_mut().for_each(|r| shift(r, (w - tw) / 2, sh + gap));
    let minis = (0..count).map(|i| if i == cur { SW.with_borrow(|(v, _)| places(v)) } else { places(&desks::waiting(i)) }).collect();
    let empty = rects.is_empty().then_some(RECT { left: 0, top: sh + gap, right: w, bottom: sh + gap + body });
    VIEW.set(View { tiles, minis, empty, ..View::default() });
    (w, sh + gap + body)
}

/// The strip's height, to leave room for it when the cards are sized.
pub(super) fn reserve() -> i32 { if on() { sc(TILE_H) + sc(thumbs::GAP) } else { 0 } }

pub(super) fn pad(pad: i32) {
    if !on() { return; }
    VIEW.with_borrow_mut(|v| for r in v.tiles.iter_mut().chain(v.empty.as_mut()) { r.left += pad; r.right += pad; r.top += pad; r.bottom += pad; });
}

fn hit(x: i32, y: i32) -> Option<Hit> {
    let count = desks::state().1;
    VIEW.with_borrow(|v| strip::hit(&v.tiles, count, x, y, thumbs::close_rect))
}

unsafe fn repaint(sw: HWND) {
    VIEW.with_borrow(|v| for r in &v.tiles { InvalidateRect(sw, r, 0); });
}

/// True while a card is dragged: the cards below leave the pointer alone then.
pub(super) unsafe fn moved(sw: HWND, x: i32, y: i32) -> bool {
    if !on() { return false; }
    let dragging = drag::moved(sw, x, y);
    let h = hit(x, y);
    if VIEW.with_borrow_mut(|v| std::mem::replace(&mut v.hover, h)) != h { repaint(sw); }
    dragging
}

pub(super) unsafe fn left(sw: HWND) {
    if on() && VIEW.with_borrow_mut(|v| v.hover.take()).is_some() { repaint(sw); }
}

pub(super) unsafe fn pressed(sw: HWND, x: i32, y: i32) {
    if !on() { return; }
    let h = hit(x, y);
    VIEW.with_borrow_mut(|v| v.press = h);
    drag::press(sw, x, y);
}

/// A click on the strip; true when it was one.
pub(super) unsafe fn released(sw: HWND, x: i32, y: i32) -> bool {
    if !on() { return false; }
    if drag::release(sw, x, y) { return true; }
    let Some(p) = VIEW.with_borrow_mut(|v| v.press.take()) else { return hit(x, y).is_some() };
    if hit(x, y) != Some(p) { return true; }
    match p {
        Hit::Desk(i) => {
            desks::go(i);
            SWITCHING.store(false, Relaxed);
            alt_done(true);
        }
        Hit::Close(i) => { desks::close(i); }
        Hit::New => if desks::add().is_some() { reload(sw); },
    }
    true
}

/// The desktops changed while the grid is open: list the current one's windows again.
pub(crate) unsafe fn reload(sw: HWND) {
    if !on() {
        SWITCHING.store(false, Relaxed);
        return alt_done(true);
    }
    let v = windows();
    let with_topmost: Vec<_> = v.iter().map(|&w| (w, GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0)).collect();
    let front = desks::front();
    SW.set((recent::order(&with_topmost, front), 0));
    ORIGIN.set(front);
    sw_layout(sw);
    InvalidateRect(sw, null(), 0);
}

/// Draws the strip into the grid's frame.
pub(crate) unsafe fn paint(frame: &preview_material::Frame) {
    if !on() { return; }
    let (mem, area) = (frame.dc(), frame.paint());
    let (cur, count) = desks::state();
    let mon = SW_MON.get();
    VIEW.with_borrow(|v| {
        for (i, t) in v.tiles.iter().enumerate() {
            if !thumbs::rects_intersect(*t, area) { continue; }
            let hot = matches!(v.hover, Some(Hit::Desk(k) | Hit::Close(k)) if k == i) || (i == count && v.hover == Some(Hit::New));
            let on = i == cur;
            let drop = hot && drag::moving() && drag::target(v.hover, cur, count).is_some();
            let inner = RECT { left: t.left + sc(2), top: t.top + sc(2), right: t.right - sc(2), bottom: t.bottom - sc(2) };
            if on || drop {
                fill(mem, *t, pal().accent, sc(10));
            } else if hot {
                fill(mem, *t, mix(pal().hover, pal().text, 0.25), sc(10));
                frame.opaque(*t, sc(10));
            } else {
                frame.opaque(inner, sc(8));
            }
            fill(mem, inner, if on { pal().active } else { pal().hover }, sc(8));
            let label = RECT { left: t.left + sc(8), top: t.bottom - sc(26), right: t.right - sc(8), bottom: t.bottom - sc(2) };
            let canvas = RECT { left: t.left + sc(8), top: t.top + sc(8), right: t.right - sc(8), bottom: label.top };
            if i >= count {
                thumbs::glyph(mem, "\u{E710}", canvas, area, pal().text, 20);
                thumbs::text_clipped(mem, tr!("topbar.new_desktop"), label, area, pal().text, DT_CENTER);
                continue;
            }
            fill(mem, canvas, mix(pal().bg, pal().line, 0.35), sc(4));
            let pane = mix(pal().hover, pal().text, 0.18);
            for &w in v.minis.get(i).map_or(&[][..], Vec::as_slice) {
                let Some(m) = strip::miniature(w, mon, canvas) else { continue };
                fill(mem, m, pal().line, sc(2));
                fill(mem, RECT { left: m.left + 1, top: m.top + 1, right: m.right - 1, bottom: m.bottom - 1 }, pane, sc(2));
            }
            thumbs::text_clipped(mem, &default_desktop_name(i), label, area, pal().text, DT_CENTER);
            if hot && count > 1 && !drag::moving() {
                let x = thumbs::close_rect(t);
                let over = v.hover == Some(Hit::Close(i));
                fill(mem, x, if over { 0x001C_2BC4 } else { pal().hover }, sc(4));
                frame.opaque(x, sc(4));
                thumbs::glyph(mem, "\u{E711}", x, area, if over { 0x00FF_FFFF } else { pal().text }, 12);
            }
        }
        if let Some(e) = v.empty {
            thumbs::text_clipped(mem, tr!("topbar.no_windows_on_this_desktop"), e, area, pal().dim, DT_CENTER);
        }
    });
}
