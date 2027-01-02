//! Vertical secondary bar painting, tray geometry, and 4-edge popup positioning.

use super::*;
use super::HOT;
use super::layout::*;

pub(super) fn footer(hwnd: HWND, client: RECT, tray_slots: usize) -> Option<crate::tray_grid::VertFooter> {
    let mods = modules_of(hwnd);
    if !edge_of(hwnd).is_vert() || floats(hwnd) || (!mods.tray && !mods.clock) { return None; }
    let bar_w = if client.right > 0 { client.right } else { crate::bar_h_for_vert(true) };
    let bar_len = if client.bottom > 0 { client.bottom } else { unsafe { crate::axis_len() } };
    let end_y = if mods.clock { bar_len - sc(6) } else { bar_len };
    let titles = bar_side_titles(hwnd);
    Some(crate::tray_grid::secondary_footer(end_y, bar_w, if mods.tray { tray_slots } else { 0 }, mods.tray && (titles || is_extra(hwnd)), mods.clock, titles))
}

pub(super) unsafe fn clock_center(hwnd: HWND, b: RECT) -> i32 {
    let mut cr = RECT::default();
    GetClientRect(hwnd, &mut cr);
    let side = right(hwnd).0;
    footer(hwnd, cr, side.icons + 1).and_then(|f| f.clock).map_or(b.bottom - side.clock_w / 2, |c| b.top + (c.top + c.bottom) / 2)
}

pub(super) unsafe fn system_click(hwnd: HWND, key: i32, left: bool, mid: bool) {
    click(key, left, mid);
    if key == LANG && !left { return; }
    match fly::open_kind() {
        Some(fly::Kind::Menu) => {
            let center = at_monitor(hwnd, || {
                let (mut b, mut cr) = (RECT::default(), RECT::default());
                GetWindowRect(hwnd, &mut b);
                GetClientRect(hwnd, &mut cr);
                let (side, _) = right(hwnd);
                let y = footer(hwnd, cr, side.icons + 1).and_then(|f| f.status.rect_of(key)).map_or(0, |r| (r.top + r.bottom) / 2);
                b.top + y
            });
            let top = edge_of(hwnd) == workarea::Edge::Top;
            fly::move_menu(center, hwnd, top);
        }
        Some(k) => fly::move_to_bar(k, hwnd, edge_of(hwnd) == workarea::Edge::Top),
        None => {}
    }
}

/// Vertical space reserved at the bottom of a Left/Right secondary bar for the stacked clock (including 6 px bottom inset).
pub(super) fn clock_h_for(hwnd: HWND) -> i32 {
    crate::paint::vert_clock_h_for(bar_side_titles(hwnd)) + sc(6)
}

pub(super) fn tray_cell(client: RECT, side: &Side, k: usize) -> RECT {
    if let Some(g) = side.grid { return g.bounds(side.tray_x(client.bottom, 0), k); }
    let top = side.tray_x(client.bottom, k);
    RECT { left: sc(6), top, right: client.right - sc(6), bottom: top + side.cell }
}

/// Tray icon `slot` of `side`, `size` px square, on a vertical bar whose client area is `client`.
pub(super) fn tray_icon_bounds(client: RECT, side: &Side, slot: usize, size: i32) -> RECT {
    if let Some(g) = side.grid { return g.icon(side.tray_x(client.bottom, 0), slot + 1, size); }
    let left = client.right / 2 - size / 2;
    let top = side.tray_x(client.bottom, slot + 1) + (side.cell - size) / 2;
    RECT { left, top, right: left + size, bottom: top + size }
}

/// Screen y of the Start button's top edge on a vertical secondary bar, when Start is shown on it.
pub(crate) unsafe fn start_y(hwnd: HWND) -> Option<i32> {
    let (mut cr, mut wr): (RECT, RECT) = (zeroed(), zeroed());
    if GetClientRect(hwnd, &mut cr) == 0 || GetWindowRect(hwnd, &mut wr) == 0 {
        return None;
    }
    let list = shown(hwnd);
    let slot = list.iter().position(|&i| i == 0)?;
    let (sy, _) = *slots_for(hwnd, cr.bottom, &list, right(hwnd).0.width()).get(slot)?;
    Some(wr.top + sy)
}

/// Vertical room in px available for a flyout next to a secondary bar (`pad` total top+bottom air).
pub(crate) fn panel_room(monitor: [i32; 4], bar: [i32; 4], pad: i32, edge: workarea::Edge) -> i32 {
    match edge {
        workarea::Edge::Top => monitor[3] - bar[3] - pad,
        workarea::Edge::Bottom => bar[1] - monitor[1] - pad,
        workarea::Edge::Left | workarea::Edge::Right => monitor[3] - monitor[1] - pad,
    }.max(1)
}

/// Screen `(x, y)` of a flyout panel (`w` x `h`) anchored to a secondary monitor's bar.
#[allow(clippy::too_many_arguments)]
pub(crate) fn panel_pos(
    is_start: bool,
    monitor: Option<[i32; 4]>,
    bar: [i32; 4],
    w: i32,
    h: i32,
    start_left: bool,
    start_y: Option<i32>,
    margin: i32,
    edge: workarea::Edge,
) -> (i32, i32) {
    match edge {
        workarea::Edge::Top | workarea::Edge::Bottom => {
            let raw_x = if is_start && start_left { bar[0] } else if is_start { (bar[0] + bar[2] - w) / 2 } else { bar[2] - w - margin };
            let x = monitor.map_or(raw_x, |m| raw_x.min(m[2] - w - margin).max(m[0] + margin));
            let raw_y = if edge == workarea::Edge::Top { bar[3] + margin } else { bar[1] - margin - h };
            let y = monitor.map_or(raw_y, |m| raw_y.max(m[1] + margin));
            (x, y)
        }
        workarea::Edge::Left | workarea::Edge::Right => {
            let raw_x = if edge == workarea::Edge::Left { bar[2] + margin } else { bar[0] - margin - w };
            let x = monitor.map_or(raw_x, |m| raw_x.min(m[2] - w - margin).max(m[0] + margin));
            let raw_y = if is_start {
                start_y.unwrap_or_else(|| if start_left { bar[1] + margin } else { (bar[1] + bar[3] - h) / 2 })
            } else {
                bar[3] - margin - h
            };
            let y = monitor.map_or(raw_y, |m| raw_y.min(m[3] - h - margin).max(m[1] + margin));
            (x, y)
        }
    }
}

/// Screen `(x, y)` of a context menu or tray overflow (`w` x `h`) anchored at `anchor` (screen x for horizontal bars,
/// screen y for vertical bars) next to a secondary monitor's bar.
pub(crate) fn menu_pos(
    anchor: i32,
    monitor: Option<[i32; 4]>,
    bar: [i32; 4],
    w: i32,
    h: i32,
    margin: i32,
    edge: workarea::Edge,
) -> (i32, i32) {
    let m = monitor.unwrap_or(bar);
    match edge {
        workarea::Edge::Top | workarea::Edge::Bottom => {
            let x = (anchor - w / 2).min(m[2] - w - margin).max(m[0] + margin);
            let raw_y = if edge == workarea::Edge::Top { bar[3] + margin } else { bar[1] - margin - h };
            (x, raw_y.max(m[1] + margin))
        }
        workarea::Edge::Left | workarea::Edge::Right => {
            let raw_x = if edge == workarea::Edge::Left { bar[2] + margin } else { bar[0] - margin - w };
            let x = match monitor {
                Some(mon) => raw_x.min(mon[2] - w - margin).max(mon[0] + margin),
                None => raw_x,
            };
            let y = (anchor - h / 2).min(m[3] - h - margin).max(m[1] + margin);
            (x, y)
        }
    }
}

/// Screen `(x, y)` of a hover preview (`w` x `h`) anchored at `anchor` (screen x for horizontal bars, screen y for
/// vertical bars) next to a secondary monitor's bar.
#[allow(clippy::too_many_arguments)]
pub(crate) fn preview_pos(
    monitor: [i32; 4],
    bar: [i32; 4],
    w: i32,
    h: i32,
    anchor: i32,
    gap: i32,
    margin: i32,
    edge: workarea::Edge,
) -> (i32, i32) {
    match edge {
        workarea::Edge::Top | workarea::Edge::Bottom => {
            let x = (anchor - w / 2).min(monitor[2] - w - margin).max(monitor[0] + margin);
            let y = if edge == workarea::Edge::Top { bar[3] + gap } else { bar[1] - h - gap };
            (x, y)
        }
        workarea::Edge::Left | workarea::Edge::Right => {
            let raw_x = if edge == workarea::Edge::Left { bar[2] + gap } else { bar[0] - w - gap };
            let x = raw_x.min(monitor[2] - w - margin).max(monitor[0] + margin);
            let y = (anchor - h / 2).min(monitor[3] - h - margin).max(monitor[1] + margin);
            (x, y)
        }
    }
}

/// Paints a Left/Right secondary bar: stacked buttons, tray chevron/icons, and 2-line (or 3-line with week) clock.
pub(super) unsafe fn paint_vert(hwnd: HWND, dc: HDC, cr: RECT, fonts: [HFONT; 4]) {
    let [f_txt, f_small, f_glyph, f_bold] = fonts;
    let (lft, rgt) = (sc(6), cr.right - sc(6));
    let cx = (lft + rgt) / 2;
    let left = edge_of(hwnd) == workarea::Edge::Left;
    let titles = bar_side_titles(hwnd);
    let hot = if HOT.get().0 == hwnd { HOT.get().1 } else { NONE };
    let fg = GetForegroundWindow();
    let list = shown(hwnd);
    let (side, kept, foot) = right_with_footer(hwnd);
    let slots = slots_for(hwnd, cr.bottom, &list, side.width());
    let rad = bar_btn_rad();
    let extra = is_extra(hwnd);

    BTNS.with_borrow(|btns| {
        for (slot, &i) in list.iter().enumerate() {
            let Some(b) = btns.get(i) else { continue };
            let (y, bh) = slots[slot];
            let r = RECT { left: lft, top: y, right: rgt, bottom: y + bh };
            let mid = y + bh / 2;
            let away = crate::opt(crate::Opt::OwnMonitor) != 0 && if extra { b.mon != 0 } else { b.mon == 0 };
            let act = !away && b.wins.contains(&fg);
            let att = !act && crate::paint::win10::attention(&b.wins);
            hv(i as i32, hot == i as i32); // under the active or flashing colour too, or an old hover would fade out after it
            let classic = i != 0 && crate::paint::win10::enabled();
            if classic {
                crate::paint::win10::draw(dc, r, cr, edge_of(hwnd), if away { &[] } else { &b.wins }, (hot == i as i32, act, att));
            } else if att {
                fill(dc, r, mix(pal().bg, pal().accent, 0.4), rad);
            } else if act {
                fill(dc, r, mix(pal().active, pal().accent, 0.12), rad);
            } else {
                let rest = crate::paint::side_button_bg(titles && i != 0 && !away && !b.wins.is_empty());
                if rest != pal().bg {
                    fill(dc, r, rest, rad);
                }
                glow(dc, i as i32, hot == i as i32, r, rest, pal().hover, rad);
            }
            if i == 0 {
                crate::paint::start_logo(dc, r, hv(0, hot == 0), 0.0);
                continue;
            }
            let ic = match b.pin {
                Some(p) => PINS.with_borrow(|pins| pins.get(p).map_or(null_mut(), |p| p.icon)),
                None => b.icon,
            };
            let ic = if ic.is_null() { b.wins.first().map_or(ic, |&w| icon_of(w)) } else { ic };
            let ic = crisp_icon(b, ic);
            let want = bar_compact_icon();
            let isz = fit::side_compact_icon(want, bh, rgt - lft, fit::side_paint_air(want, bh, icon_air()), sc(12));
            if titles {
                // as on the main bar: the chosen app-icon size, bounded by the row height and the band (#4066)
                let (pl, gl) = bar_label_pad();
                task_icon(dc, ic, lft + pl, mid - isz / 2, isz, att, &b.wins);
                if !away && !b.wins.is_empty() {
                    let min = b.wins.iter().all(|&w| IsIconic(w) != 0);
                    let tc = if classic && att { crate::paint::win10::INK } else if act || att { pal().text } else if min { mix(pal().dim, pal().text, 0.3) } else { mix(pal().text, pal().dim, 0.15) };
                    SelectObject(dc, f_txt);
                    text(dc, &b.title, RECT { left: lft + pl + isz + gl, right: rgt - pl, ..r }, tc, DT_LEFT);
                }
            } else {
                task_icon(dc, ic, cx - isz / 2, mid - isz / 2, isz, att, &b.wins);
            }
            if !away && !b.wins.is_empty() {
                let min = b.wins.iter().all(|&w| IsIconic(w) != 0);
                let pl = if act { sc(18) } else { sc(6) };
                let col = if act || att { pal().accent } else if min { mix(pal().dim, pal().bg, 0.45) } else { pal().dim };
                let px = if left { sc(1) } else { cr.right - sc(4) };
                app_mark(dc, RECT { left: px, top: mid - pl / 2, right: px + sc(3), bottom: mid + pl / 2 }, bh, &b.wins, col, act || att, true);
            }
        }
    });
    if let Some((top, len)) = search::span(&list, &slots) {
        search::paint(dc, RECT { left: lft, top, right: rgt, bottom: top + len }, hot == SEARCH, f_glyph);
    }

    if side.width() > 0 && crate::opt(crate::Opt::NoTrayLine) == 0 {
        let sep_y = foot.map_or(cr.bottom - side.width(), |f| f.top) - sc(if titles { 5 } else { 3 });
        let (l_x, r_x) = foot.map_or_else(|| { let h = side.grid.map_or(sc(9), |g| g.divider_half(sc(9))); (cx - h, cx + h) }, |f| f.top_line);
        fill(dc, RECT { left: l_x, top: sep_y, right: r_x, bottom: sep_y + 1 }, pal().line, 0);
    }

    if side.tray {
        let cell = |k| foot.map_or_else(|| tray_cell(cr, &side, k), |f| f.tray.bounds(f.tray_top, k));
        let c0 = cell(0);
        glow(dc, TAPP, hot == CHEV, c0, pal().bg, tray::hover::color(), sc(8));
        let chev_s = crate::tray_grid::glyph_px_for_dpi(crate::display_scale(), crate::tray_grid::metrics().chevron_half());
        chevron(dc, (c0.left + c0.right) / 2, (c0.top + c0.bottom) / 2, chev_s, if left { 90.0 } else { 270.0 }, if titles { icon_ink() } else { pal().dim });
        let size = sc(crate::tray::tray_px());
        TAPPS.with_borrow(|t| {
            for (k, &i) in kept.iter().enumerate() {
                let Some(app) = t.get(i) else { continue };
                if hot == TAPP + k as i32 {
                    fill(dc, cell(k + 1), tray::hover::color(), sc(8));
                }
                let bounds = foot.map_or_else(|| tray_icon_bounds(cr, &side, k, size), |f| f.tray.icon(f.tray_top, k + 1, size));
                icon_contrast::draw_tray(dc, bounds.left, bounds.top, app.icon, size);
                tray_attention(dc, i, bounds.left, bounds.top, size);
            }
        });
    }

    if let Some(f) = foot {
        if f.status.height > 0 { crate::tray_grid::paint_system_v_at(dc, &f.status, hot, [f_txt, f_small, f_bold]); }
        if let Some(vd) = f.v_div { fill(dc, vd, pal().line, 0); }
        if let Some(cb) = f.clock {
            glow(dc, CLOCK, hot == CLOCK, cb, pal().bg, tray::hover::color(), sc(8));
            crate::paint::paint_vert_clock_for(dc, cb, f_bold, f_small, titles, left);
        }
    }
}
