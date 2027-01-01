//! Task View (the bar's window grid, Win+Tab and the Task View button) with the virtual desktops:
//! the windows of the current desktop as cards above, a strip of desktop tiles along the bottom.
//! A window card dragged onto a desktop tile moves there with `IVirtualDesktopManager::MoveWindowToDesktop`;
//! a click on a tile switches to that desktop and keeps the view open; a click on a card opens its window.
//! Falls back to the Alt+Tab grid when the desktops cannot be read.

mod drag;
mod vd;

use super::*;
use drag::{Drag, DropKind};
pub(super) use drag::{animate, on_capture_changed, on_lbutton_down, on_lbutton_up, on_mouse_move, sync_drag_thumb};
use vd::{Snapshot, snapshot};

#[cfg(test)]
use drag::{Drop, drop_target, ease_drop, ghost_rect, inset_rect, lerp_rect, map_thumb, past_drag_threshold};
#[cfg(test)]
use vd::bytes_to_guid;

const TILE_W: i32 = 186;
const LABEL_H: i32 = 24;

/// Timer on the switcher window for the drop/cancel glide only (the ghost itself follows the pointer directly).
pub(super) const ANIM_TIMER: usize = 12;

/// Posted by the worker after a desktop switch so the view refreshes on the new desktop's windows.
pub(crate) const REFRESH: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 95;

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static PANELS: RefCell<Vec<Panel>> = const { RefCell::new(Vec::new()) };
    static CARD_DESK: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) }; // desktop of each card, parallel to SW
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
    static PANEL_PRESS: Cell<Option<usize>> = const { Cell::new(None) };
    static AREA: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
}

#[derive(Clone)]
struct Panel {
    id: [u8; 16],
    name: String,
    current: bool,
    rect: RECT,
    preview: RECT,
    label: RECT,
}

struct Built {
    panels: Vec<Panel>,
    rects: Vec<RECT>,
    w: i32,
    h: i32,
    area: RECT,
}

pub(crate) fn active() -> bool {
    ACTIVE.get()
}

pub(super) fn dragging() -> bool {
    DRAG.get().is_some()
}

/// True while a released card is gliding to a tile or back to its place.
pub(super) fn gliding() -> bool {
    DRAG.get().is_some_and(|d| d.drop.is_some())
}

fn build(snap: &Snapshot, mon: RECT) -> Built {
    let n = snap.desks.len().max(1);
    let (scr, sch) = (mon.right - mon.left, mon.bottom - mon.top);
    let outer = sc(14);
    let gap = sc(10);
    let inner = sc(6);
    let label_h = sc(LABEL_H);
    let want_w = (scr * 94 / 100).max(sc(640)).min(scr);
    let want_h = (sch * 88 / 100).max(sc(440)).min(sch);
    let (w, h) = (want_w, want_h);

    // Bottom strip: one tile per desktop, centered.
    let avail = (w - 2 * outer - 2 * inner).max(sc(120));
    let tile_w = ((avail - (n as i32 - 1) * gap) / n as i32).clamp(sc(80), sc(TILE_W));
    let preview_h = ((tile_w - 2 * inner) * 9 / 16).max(1);
    let tile_h = inner + preview_h + sc(2) + label_h + sc(4);
    let strip_top = h - outer - tile_h;
    let area = RECT { left: outer, top: outer, right: w - outer, bottom: (strip_top - gap).max(outer + sc(120)) };
    let total_tw = n as i32 * tile_w + (n as i32 - 1) * gap;
    let x0 = (w - total_tw) / 2;
    let mut panels = Vec::with_capacity(snap.desks.len());
    for (i, desk) in snap.desks.iter().enumerate() {
        let left = x0 + i as i32 * (tile_w + gap);
        let top = strip_top;
        let rect = RECT { left, top, right: left + tile_w, bottom: top + tile_h };
        let preview = RECT { left: left + inner, top: top + inner, right: left + tile_w - inner, bottom: top + inner + preview_h };
        let label = RECT { left, top: preview.bottom + sc(2), right: left + tile_w, bottom: top + tile_h };
        panels.push(Panel { id: desk.id, name: desk.name.clone(), current: desk.current, rect, preview, label });
    }

    // Top area: cards of the current desktop's windows, centered.
    let mut rects = Vec::with_capacity(snap.wins.len());
    if !snap.wins.is_empty() {
        let (aw, ah) = ((area.right - area.left).max(1), (area.bottom - area.top).max(1));
        let (mut cards, tw, th) = thumbs::grid(snap.wins.len(), aw, ah, sc(thumbs::CARD_W), sc(thumbs::CARD_H), sc(thumbs::GAP));
        let ox = area.left + (aw - tw) / 2;
        let oy = area.top + (ah - th) / 2;
        for cr in cards.iter_mut() {
            *cr = RECT { left: cr.left + ox, top: cr.top + oy, right: cr.right + ox, bottom: cr.bottom + oy };
        }
        rects = cards;
    }
    Built { panels, rects, w, h, area }
}

unsafe fn apply(sw: HWND, snap: &Snapshot, keep: Option<HWND>) {
    let mon = SW_MON.get();
    let built = build(snap, mon);
    SW_CARDS.with_borrow_mut(|(_, ids)| thumbs::unregister(sw, ids));
    let sel = keep
        .and_then(|w| snap.wins.iter().position(|&x| x == w))
        .or_else(|| {
            let fg = GetForegroundWindow();
            snap.wins.iter().position(|&x| x == fg)
        })
        .unwrap_or(0);
    SW.set((snap.wins.clone(), if snap.wins.is_empty() { 0 } else { sel.min(snap.wins.len() - 1) }));
    CARD_DESK.set(snap.desk_of.clone());
    PANELS.set(built.panels);
    AREA.set(built.area);
    let ids: Vec<Option<thumbs::Thumbnail>> = snap.wins.iter().map(|_| None).collect();
    SW_CARDS.set((built.rects, ids));
    DRAG.set(None);
    PANEL_PRESS.set(None);
    SW_HOVER.set(None);
    SW_ON_X.set(false);
    let (scr, sch) = (mon.right - mon.left, mon.bottom - mon.top);
    let (w, h) = (built.w, built.h);
    SetWindowRgn(sw, CreateRoundRectRgn(0, 0, w + 1, h + 1, rr(18), rr(18)), 1);
    SetWindowPos(sw, HWND_TOPMOST, mon.left + (scr - w) / 2, mon.top + (sch - h) / 2, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    SW_PT.set(Some(cursor()));
    switcher_hover::reset(sw, None);
    load::start(sw);
    InvalidateRect(sw, null(), 0);
}

/// Opens the desktops overview. False when Windows has no virtual desktops to read (the caller then shows Alt+Tab).
pub(super) unsafe fn open(sw: HWND) -> bool {
    let snap = snapshot();
    if snap.desks.is_empty() {
        return false;
    }
    let [bl, bt, br, bb] = crate::barmon::rect();
    let mut mon = RECT { left: bl, top: bt, right: br, bottom: bb };
    let fg = GetForegroundWindow();
    if !fg.is_null() {
        let m = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if !m.is_null() {
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(m, &mut mi) != 0 {
                mon = mi.rcMonitor;
            }
        }
    }
    SW_MON.set(mon);
    ORIGIN.set(fg);
    ACTIVE.set(true);
    apply(sw, &snap, None);
    outside_click::watch();
    force_fg(sw);
    InvalidateRect(sw, null(), 0);
    true
}

/// Clears the desktops view state when the switcher closes (called by alt_done for both views).
pub(super) unsafe fn finish() {
    ACTIVE.set(false);
    DRAG.set(None);
    KillTimer(SWWND.get(), ANIM_TIMER);
    PANEL_PRESS.set(None);
    PANELS.with_borrow_mut(|p| p.clear());
    CARD_DESK.with_borrow_mut(|c| c.clear());
    AREA.set(RECT { left: 0, top: 0, right: 0, bottom: 0 });
    let sw = SWWND.get();
    if !sw.is_null() && GetCapture() == sw {
        ReleaseCapture();
    }
}

/// Rebuilds the view after a window moved, closed or showed up, or after a desktop switch.
pub(super) unsafe fn refresh(sw: HWND) {
    if !active() {
        return;
    }
    let keep = SW.with_borrow(|(v, i)| v.get(*i).copied());
    let snap = snapshot();
    if snap.desks.is_empty() {
        SWITCHING.store(false, Relaxed);
        alt_done(true);
        return;
    }
    let same = PANELS.with_borrow(|p| {
        p.len() == snap.desks.len()
            && p.iter().zip(&snap.desks).all(|(a, b)| a.id == b.id && a.name == b.name && a.current == b.current)
    }) && SW.with_borrow(|(v, _)| v.as_slice() == snap.wins.as_slice())
        && CARD_DESK.with_borrow(|c| c.as_slice() == snap.desk_of.as_slice());
    if same {
        return;
    }
    apply(sw, &snap, keep);
}

/// Called on the bar thread after a desktop switch: shows the new desktop's windows and takes the foreground again.
pub(crate) unsafe fn after_switch(sw: HWND) {
    if !active() {
        return;
    }
    refresh(sw);
    force_fg(sw);
    SWITCHING.store(true, Relaxed);
    InvalidateRect(sw, null(), 0);
}

pub(super) fn panel_at(x: i32, y: i32) -> Option<usize> {
    PANELS.with_borrow(|p| p.iter().position(|q| x >= q.rect.left && x < q.rect.right && y >= q.rect.top && y < q.rect.bottom))
}

/// Goes to card `k`: closes the view and activates its window, switching desktop first when needed.
unsafe fn activate(k: usize) {
    let Some(w) = SW.with_borrow(|(v, _)| v.get(k).copied()) else { return };
    if IsWindowVisible(w) == 0 {
        return;
    }
    let from = CARD_DESK.with_borrow(|c| c.get(k).copied());
    let cur = PANELS.with_borrow(|p| p.iter().position(|x| x.current));
    SWITCHING.store(false, Relaxed);
    if let Some((d, c)) = from.zip(cur).filter(|(d, c)| d != c) {
        alt_done(true);
        crate::run::step_desktops(d as isize - c as isize);
        let raw = w as usize;
        let bar = BAR.load(Relaxed);
        let _ = thread::Builder::new().name("deskview-activate".into()).spawn(move || {
            thread::sleep(std::time::Duration::from_millis(450));
            PostMessageW(bar as HWND, FOCUS_WIN, raw, 0);
        });
    } else {
        SW.with_borrow_mut(|(_, i)| *i = k);
        alt_done(false);
    }
}

/// Enter (or Alt release) in the desktops view.
pub(crate) unsafe fn done(cancel: bool) {
    if cancel {
        SWITCHING.store(false, Relaxed);
        alt_done(true);
    } else {
        let k = SW.with_borrow(|(_, i)| *i);
        activate(k);
    }
}

/// Delete while the desktops view is open: asks the selected window to close.
pub(crate) unsafe fn close_selected() {
    let k = SW.with_borrow(|(_, i)| *i);
    alt_close(k);
}

/// Arrow keys / wheel move the selection in the desktops view.
pub(crate) unsafe fn step(sw: HWND, back: bool) {
    let (old, new) = SW.with_borrow_mut(|(v, i)| {
        let n = v.len();
        if n == 0 {
            return (0, 0);
        }
        let old = (*i).min(n - 1);
        let new = if back { (old + n - 1) % n } else { (old + 1) % n };
        *i = new;
        (old, new)
    });
    if old != new {
        invalidate_sw_cards(sw, &[Some(old), Some(new)]);
    }
}

pub(super) unsafe fn paint(host: HWND, wins: &[HWND], rects: &[RECT], ids: &[Option<thumbs::Thumbnail>], sel: Option<usize>, hover: Option<usize>) {
    let names: Vec<String> = PANELS.with_borrow(|p| p.iter().map(|x| x.name.clone()).collect());
    let drag = DRAG.get();
    let src_desk = drag.and_then(|d| CARD_DESK.with_borrow(|c| c.get(d.card).copied()));
    let dragging = drag.is_some_and(|d| d.moved || d.drop.is_some());
    let target = drag.and_then(|d| match d.drop {
        Some(drop) => match drop.kind {
            DropKind::Move(to) => Some(to),
            DropKind::Cancel => None,
        },
        None => d.over,
    });
    let drag_paint = drag.map(|d| thumbs::DragPaint {
        card: d.card,
        rect: d.ghost,
        lift: 1.0,
        moved: d.moved || d.drop.is_some(),
    });
    let area = AREA.get();
    let paints: Vec<thumbs::PanelPaint<'_>> = PANELS.with_borrow(|p| {
        p.iter()
            .enumerate()
            .map(|(i, x)| thumbs::PanelPaint {
                rect: x.rect,
                preview: x.preview,
                label: x.label,
                name: names.get(i).map(String::as_str).unwrap_or(""),
                current: x.current,
                target: target == Some(i) && src_desk != Some(i),
                available: dragging && src_desk != Some(i),
            })
            .collect()
    });
    thumbs::paint_desktops(host, wins, rects, ids, sel, hover, &paints, drag_paint, area);
}

#[cfg(test)]
mod tests {
    use super::bytes_to_guid;

    #[test]
    fn registry_guid_bytes_keep_windows_layout() {
        let b: [u8; 16] = [0x74, 0x28, 0xA2, 0xD0, 0xA4, 0xD4, 0xFB, 0x44, 0xAA, 0x55, 0x9A, 0xF4, 0x89, 0x4F, 0xE2, 0xFA];
        let g = bytes_to_guid(&b);
        assert_eq!(g.data1, 0xD0A2_2874);
        assert_eq!(g.data2, 0xD4A4);
        assert_eq!(g.data3, 0x44FB);
        assert_eq!(&g.data4, &b[8..]);
    }

    mod ease_drop {
        use super::super::ease_drop;

        #[test]
        fn starts_at_zero_and_ends_at_one() {
            assert_eq!(ease_drop(0.0), 0.0);
            assert_eq!(ease_drop(1.0), 1.0);
        }

        #[test]
        fn is_past_halfway_at_the_midpoint() {
            assert!((ease_drop(0.5) - 0.875).abs() < 1e-6, "ease_drop(0.5) = {}", ease_drop(0.5));
        }

        #[test]
        fn increases_monotonically_over_the_glide() {
            let samples: Vec<f32> = (0..=20).map(|i| ease_drop(i as f32 / 20.0)).collect();
            assert!(samples.windows(2).all(|w| w[1] > w[0]), "ease_drop not increasing: {samples:?}");
        }
    }

    mod ghost_rect {
        use super::super::{ghost_rect, past_drag_threshold};
        use windows_sys::Win32::Foundation::RECT;

        fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT { RECT { left: l, top: t, right: r, bottom: b } }
        fn bounds(r: RECT) -> (i32, i32, i32, i32) { (r.left, r.top, r.right, r.bottom) }

        #[test]
        fn follows_the_pointer_with_the_grab_offset() {
            let r0 = rect(100, 80, 300, 240);
            let client = rect(0, 0, 800, 600);
            let g = ghost_rect(r0, client, (20, 10), 400, 300, 4);
            assert_eq!(bounds(g), (380, 290, 580, 450));
        }

        #[test]
        fn clamps_to_the_margin_at_the_left_and_top_edges() {
            let r0 = rect(100, 80, 300, 240);
            let client = rect(0, 0, 800, 600);
            let g = ghost_rect(r0, client, (20, 10), 0, 0, 4);
            assert_eq!(bounds(g), (4, 4, 204, 164));
        }

        #[test]
        fn clamps_to_the_margin_at_the_right_and_bottom_edges() {
            let r0 = rect(100, 80, 300, 240);
            let client = rect(0, 0, 800, 600);
            let g = ghost_rect(r0, client, (20, 10), 799, 599, 4);
            assert_eq!(bounds(g), (596, 436, 796, 596));
        }

        #[test]
        fn clamps_to_the_left_top_margin_when_the_card_is_larger_than_the_view() {
            let r0 = rect(10, 20, 310, 220);
            let client = rect(0, 0, 200, 120);
            let g = ghost_rect(r0, client, (0, 0), 150, 100, 4);
            assert_eq!(bounds(g), (4, 4, 304, 204));
        }

        #[test]
        fn drag_threshold_ignores_small_jitter() {
            assert!(!past_drag_threshold((100, 100), 105, 105, 6));
            assert!(!past_drag_threshold((100, 100), 95, 95, 6));
        }

        #[test]
        fn drag_threshold_marks_a_move_on_either_axis() {
            assert!(past_drag_threshold((100, 100), 106, 100, 6));
            assert!(past_drag_threshold((100, 100), 94, 100, 6));
            assert!(past_drag_threshold((100, 100), 100, 106, 6));
            assert!(past_drag_threshold((100, 100), 100, 94, 6));
        }
    }

    mod drop_target {
        use super::super::drop_target;

        #[test]
        fn refuses_the_source_desktop() {
            assert_eq!(drop_target(Some(1), Some(1)), None);
        }

        #[test]
        fn accepts_another_desktop_tile() {
            assert_eq!(drop_target(Some(2), Some(1)), Some(2));
        }

        #[test]
        fn is_none_when_no_tile_is_under_the_pointer() {
            assert_eq!(drop_target(None, Some(1)), None);
            assert_eq!(drop_target(None, None), None);
        }
    }

    mod inset_rect {
        use super::super::inset_rect;
        use windows_sys::Win32::Foundation::RECT;

        #[test]
        fn shrinks_a_tile_preview_by_the_gap() {
            let r = RECT { left: 10, top: 20, right: 190, bottom: 120 };
            let i = inset_rect(r, 3);
            assert_eq!((i.left, i.top, i.right, i.bottom), (13, 23, 187, 117));
        }

        #[test]
        fn keeps_a_minimum_one_pixel_rect_on_tiny_inputs() {
            let r = RECT { left: 10, top: 20, right: 11, bottom: 21 };
            let i = inset_rect(r, 3);
            assert!(i.right > i.left && i.bottom > i.top, "tiny inset: {:?}", (i.left, i.top, i.right, i.bottom));
        }
    }

    mod drag_glide {
        use super::super::{DRAG, Drag, Drop, DropKind, gliding, on_lbutton_down};
        use std::ptr::null_mut;
        use windows_sys::Win32::Foundation::RECT;

        #[test]
        fn a_press_during_the_release_glide_leaves_the_pending_drop_alone() {
            let r = RECT { left: 10, top: 20, right: 110, bottom: 100 };
            let drop = Drop { kind: DropKind::Cancel, t0: 5, from: r, to: r, from_thumb: None, to_thumb: None };
            let d = Drag { card: 1, grab: (4, 6), from: (40, 50), over: None, moved: true, ghost: r, thumb0: None, drop: Some(drop) };
            DRAG.set(Some(d));
            assert!(gliding());
            unsafe { on_lbutton_down(null_mut(), None, None, 40, 50); }
            let after = DRAG.get().expect("drop kept");
            assert_eq!(after.card, 1);
            assert!(after.moved);
            assert!(after.drop.is_some());
            DRAG.set(None);
            assert!(!gliding());
        }
    }

    mod panel_at {
        use super::super::{PANELS, Panel, panel_at};
        use windows_sys::Win32::Foundation::RECT;

        #[test]
        fn hits_only_inside_the_tile_rects() {
            let tile = RECT { left: 10, top: 20, right: 110, bottom: 80 };
            PANELS.with_borrow_mut(|p| {
                p.clear();
                p.push(Panel { id: [7; 16], name: "Desktop 1".into(), current: true, rect: tile, preview: tile, label: tile });
            });
            assert_eq!(panel_at(10, 20), Some(0));
            assert_eq!(panel_at(109, 79), Some(0));
            assert_eq!(panel_at(9, 50), None);
            assert_eq!(panel_at(110, 50), None);
            assert_eq!(panel_at(50, 80), None);
            assert_eq!(panel_at(50, 19), None);
            PANELS.with_borrow_mut(|p| p.clear());
        }
    }

    #[test]
    fn a_ghost_following_a_drag_keeps_its_cover_in_place() {
        use super::{lerp_rect, map_thumb};
        use windows_sys::Win32::Foundation::RECT;
        let r = RECT { left: 100, top: 50, right: 320, bottom: 210 };
        let moved = RECT { left: 140, top: 65, right: 360, bottom: 225 };
        let thumb = RECT { left: 108, top: 78, right: 312, bottom: 202 };
        let t = map_thumb(thumb, r, moved);
        assert_eq!((t.left, t.top, t.right, t.bottom), (148, 93, 352, 217));
        let tile = RECT { left: 10, top: 300, right: 190, bottom: 420 };
        let s = map_thumb(thumb, r, tile);
        assert!(s.left >= tile.left && s.top >= tile.top && s.right <= tile.right && s.bottom <= tile.bottom);
        let m = lerp_rect(r, tile, 0.5);
        assert_eq!((m.left, m.top, m.right, m.bottom), (55, 175, 255, 315));
        let (a, b) = (lerp_rect(r, tile, 0.0), lerp_rect(r, tile, 1.0));
        assert_eq!((a.left, a.top, a.right, a.bottom), (100, 50, 320, 210));
        assert_eq!((b.left, b.top, b.right, b.bottom), (10, 300, 190, 420));
    }
}
