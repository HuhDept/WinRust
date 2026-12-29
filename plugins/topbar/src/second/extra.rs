//! Main-monitor extra panels: per-window settings, negotiated strips and visible rectangles.

use super::*;
use crate::panels::Panel;
use crate::workarea::Edge;
use placement::{Reservation, explorer_appbar as appbar};

#[derive(Clone, Copy)]
struct ExtraEntry {
    panel: Panel,
    rect: Option<[i32; 4]>,
}

thread_local! {
    static EXTRA_META: RefCell<HashMap<HWND, ExtraEntry>> = RefCell::new(HashMap::new());
}

/// Whether `w` is an extra panel instance on the main bar's monitor (as opposed to another monitor's bar).
pub(crate) fn is_extra(w: HWND) -> bool {
    EXTRA_META.with_borrow(|m| m.contains_key(&w))
}

pub(crate) fn extra_of(w: HWND) -> Option<crate::panels::Panel> {
    EXTRA_META.with_borrow(|m| m.get(&w).map(|e| e.panel))
}

/// The screen edge a specific secondary bar or extra panel `w` stands on.
pub(crate) fn edge_of(w: HWND) -> workarea::Edge {
    extra_of(w).map_or_else(current_edge, |p| p.edge)
}

/// Per-panel module visibility for `w` (extra panel's own config, or secondary-monitor defaults).
pub(crate) fn modules_of(w: HWND) -> crate::panels::PanelModules {
    if let Some(p) = extra_of(w) {
        return p.modules;
    }
    crate::panels::PanelModules {
        start: opt(Opt::SecondNoStart) == 0,
        pins: opt(Opt::SecondNoPins) == 0,
        windows: true,
        search: opt(Opt::SecondNoSearch) == 0,
        tray: opt(Opt::SecondNoTray) == 0,
        clock: opt(Opt::SecondNoClock) == 0,
        widgets: opt(Opt::SecondNoWidgets) == 0,
    }
}

/// Extra panels always render as standard edge bars rather than floating Oxid docks.
pub(crate) fn use_dock(w: HWND) -> bool {
    crate::mac_dock() && !is_extra(w)
}

/// The bar `w` is a floating dock, Oxid's or another style's: the main bar's row stands on it. Never an extra panel.
pub(crate) fn floats(w: HWND) -> bool {
    pill::floats() && !is_extra(w)
}

pub(crate) fn bar_side_titles(w: HWND) -> bool {
    edge_of(w).is_vert() && opt(Opt::SideTitles) != 0 && !crate::mac()
}

pub(super) fn track(w: HWND, panel: Panel) {
    EXTRA_META.with_borrow_mut(|map| {
        map.entry(w).and_modify(|e| e.panel = panel).or_insert(ExtraEntry { panel, rect: None });
    });
}

pub(super) fn forget(w: HWND) { EXTRA_META.with_borrow_mut(|map| map.remove(&w)); }

pub(super) fn rect_of(w: HWND) -> Option<[i32; 4]> {
    EXTRA_META.with_borrow(|map| map.get(&w).and_then(|e| e.rect))
}

pub(super) fn has_widgets() -> bool {
    EXTRA_META.with_borrow(|map| map.values().any(|e| e.panel.modules.widgets))
}

pub(super) fn extra_strip(edge: Edge) -> i32 {
    if i18n::style::autohide() { 0 } else { bar_h_for_vert(edge.is_vert()) }
}

/// Check the configured edges too: a panel in creation backoff has no entry in BARS.
pub(crate) fn extras_ready(mon: [i32; 4], panels: &[Panel], ready: impl Fn(HWND, Edge, i32) -> bool) -> bool {
    let live = bars();
    let here = live.iter().copied().filter(|&(_, m)| m == mon);
    here.clone().count() == panels.len() && panels.iter().all(|p| {
        here.clone().any(|(w, _)| extra_of(w).is_some_and(|e| e.edge == p.edge) && ready(w, p.edge, extra_strip(p.edge)))
    })
}

fn last_approved(edge: Edge, size: i32, previous: Option<[i32; 4]>) -> Option<[i32; 4]> {
    previous.filter(|r| size > 0 && if edge.is_vert() { r[2] - r[0] == size } else { r[3] - r[1] == size })
}

unsafe fn negotiate(w: Option<HWND>, mon: [i32; 4], edge: Edge, dirty: Option<&[isize]>) -> Reservation {
    let strip = extra_strip(edge);
    let Some(w) = w else {
        return Reservation { edge, strip, rc: None, direct: strip == 0, pending: false };
    };
    let refresh = dirty.is_none_or(|list| list.contains(&(w as isize)));
    if strip == 0 {
        if refresh { appbar::release_bar(w); }
        return Reservation::released(edge, false, appbar::hwnd_release_status(w));
    }
    let approved = if refresh {
        if dirty.is_some() { appbar::invalidate_pos(w); }
        appbar::sync_bar(w, CALLBACK, mon, edge, strip)
    } else {
        last_approved(edge, strip, appbar::positioned_rect(w, mon, edge))
    };
    // A paused or exhausted slot must not move a stacked panel through the AppBar above it.
    let rc = approved.or_else(|| last_approved(edge, strip, rect_of(w)));
    Reservation { edge, strip, rc, direct: approved.is_some(), pending: false }
}

fn clipped(mon: [i32; 4], panel: Reservation, size: i32, occupied: &[(Edge, i32)]) -> [i32; 4] {
    let mut r = workarea::extra_bar_rect(mon, size, panel.edge, occupied);
    if let Some(rc) = panel.rc {
        let n = if panel.edge.is_vert() { 0 } else { 1 };
        r[n] = rc[n];
        r[n + 2] = rc[n + 2];
    }
    r
}

/// The main edge wins both corners. Horizontal companions then define the final
/// top and bottom cuts for vertical companions, independent of configuration order.
fn layout(mon: [i32; 4], main: Reservation, panels: &[(Reservation, i32)]) -> Vec<[i32; 4]> {
    let mut occupied = vec![(main.edge, main.depth(mon))];
    let mut rects = vec![[0; 4]; panels.len()];
    for (i, &(p, size)) in panels.iter().enumerate().filter(|(_, (p, _))| !p.edge.is_vert()) {
        let rc = clipped(mon, p, size, &occupied);
        occupied.push((p.edge, workarea::strip_on_edge(mon, rc, p.edge)));
        rects[i] = rc;
    }
    for (i, &(p, size)) in panels.iter().enumerate().filter(|(_, (p, _))| p.edge.is_vert()) {
        rects[i] = clipped(mon, p, size, &occupied);
    }
    rects
}

unsafe fn position(w: HWND, r: [i32; 4]) {
    if rect_of(w) == Some(r) { return; }
    let ok = SetWindowPos(w, HWND_TOPMOST, r[0], r[1], r[2] - r[0], r[3] - r[1], SWP_NOACTIVATE | SWP_NOZORDER);
    if ok != 0 {
        EXTRA_META.with_borrow_mut(|map| {
            if let Some(e) = map.get_mut(&w) { e.rect = Some(r); }
        });
    } else {
        placement::schedule_deferred_sync();
    }
}

/// Only dirty HWNDs negotiate on repair, but their neighbours may need a shorter or longer span.
pub(super) unsafe fn commit(hwnd: HWND, mon: [i32; 4], neg: placement::MainNegotiation, panels: &[Panel], dirty: Option<&[isize]>, removed_needs_spi: bool) -> bool {
    if placement::valid_main_negotiation(hwnd, mon).is_none() { return false; }
    let main = neg.reservation();
    let live = bars();
    let mut windows = Vec::new();
    let mut edges = Vec::new();
    for p in panels {
        let w = live.iter().find(|&&(w, m)| m == mon && extra_of(w).is_some_and(|e| e.edge == p.edge)).map(|b| b.0);
        windows.push(w);
        edges.push((negotiate(w, mon, p.edge, dirty), bar_h_for_vert(p.edge.is_vert())));
    }
    for (w, rc) in windows.into_iter().zip(layout(mon, main, &edges)) {
        let Some(w) = w else { continue };
        if dirty.is_none() {
            dock_anim::forget(w);
            crate::liquid::release(w);
            apply_opacity(w);
        }
        position(w, rc);
        InvalidateRect(w, null(), 0);
    }
    let mut reservations = vec![main];
    reservations.extend(edges.into_iter().map(|(p, _)| p));
    placement::commit_main_monitor(neg, &reservations, removed_needs_spi);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use Edge::*;

    const MON: [i32; 4] = [0, 0, 1920, 1080];

    fn bar(edge: Edge, strip: i32, rc: Option<[i32; 4]>) -> Reservation {
        Reservation { edge, strip, rc, direct: rc.is_some(), pending: false }
    }

    #[test]
    fn every_configured_edge_must_have_a_ready_window_on_the_main_monitor() {
        let top = Panel::new(Top);
        let right = Panel::new(Right);
        let w = std::ptr::without_provenance_mut(1);
        let other = std::ptr::without_provenance_mut(2);
        track(w, top);
        track(other, right);
        BARS.set(vec![(w, MON), (other, [-1920, 0, 0, 1080])]);
        assert!(extras_ready(MON, &[top], |h, e, _| h == w && e == Top));
        assert!(!extras_ready(MON, &[top], |_, _, _| false));
        assert!(!extras_ready(MON, &[right], |_, _, _| true));
        assert!(!extras_ready(MON, &[top, right], |_, _, _| true));
        assert!(!extras_ready(MON, &[], |_, _, _| true));
        BARS.take();
        forget(w);
        forget(other);
    }

    #[test]
    fn approved_top_offset_survives_fallback_and_recuts_an_unchanged_side_panel() {
        let main = bar(Bottom, 48, None);
        let right = bar(Right, 60, Some([1840, 0, 1900, 1080]));
        let top = [0, 40, 1920, 88];
        let first = layout(MON, main, &[(right, 60), (bar(Top, 48, None), 48)]);
        assert_eq!(first[0], [1840, 48, 1900, 1032]);
        let updated = layout(MON, main, &[(right, 60), (bar(Top, 48, Some(top)), 48)]);
        assert_eq!(updated, [[1840, 88, 1900, 1032], top]);
        let fallback = last_approved(Top, 48, Some(updated[1]));
        assert_eq!(bar(Top, 48, fallback).depth(MON), 88);
        assert_eq!(layout(MON, main, &[(right, 60), (bar(Top, 48, fallback), 48)]), updated);
        assert_eq!(last_approved(Top, 56, Some(top)), None);
        assert_eq!(last_approved(Top, 0, Some(top)), None);
    }

    #[test]
    fn vertical_main_wins_both_corners_before_horizontal_panels_clip_the_other_side() {
        for (edge, other, rc, x1, x2, side) in [
            (Left, Right, [20, 0, 80, 1080], 80, 1920, [1860, 88, 1920, 1000]),
            (Right, Left, [1840, 0, 1900, 1080], 0, 1840, [0, 88, 60, 1000]),
        ] {
            let top = bar(Top, 48, Some([0, 40, 1920, 88]));
            let bottom = bar(Bottom, 48, Some([0, 1000, 1920, 1048]));
            let bars = [(bar(other, 60, None), 60), (top, 48), (bottom, 48)];
            assert_eq!(layout(MON, bar(edge, 60, Some(rc)), &bars),
                [side, [x1, 40, x2, 88], [x1, 1000, x2, 1048]]);
            let plain = layout(MON, bar(edge, 60, None), &[(bar(Top, 40, None), 40), (bar(Bottom, 48, None), 48)]);
            assert_eq!(plain[0], workarea::extra_bar_rect(MON, 40, Top, &[(edge, 60)]));
            assert_eq!(plain[1], workarea::extra_bar_rect(MON, 48, Bottom, &[(edge, 60)]));
        }
    }
}
