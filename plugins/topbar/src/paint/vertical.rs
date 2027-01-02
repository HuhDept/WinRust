//! Vertical bar painting layout.

use super::*;

pub(crate) fn side_button_bg(labeled: bool) -> u32 {
    if labeled { mix(pal().bg, pal().text, 0.05) } else { pal().bg }
}

/// The side bar: the same layout as the bottom one, run along the height (top to bottom: gear, search, Start, pins and windows,
/// tray, system, clock), icons only, or with the windows' titles (side_titles).
pub(super) unsafe fn paint_vert(dc: HDC, cr: RECT, fonts: [HFONT; 4]) {
    if winrust_common::style::caelestia() {
        return super::caelestia_bar::paint_bar(dc, cr, fonts);
    }
    let [f_txt, f_small, f_glyph, f_bold] = fonts;
    let l = client_layout(cr);
    let f = l.footer;
    tray::note_notify_span(argus::tray_start(l.apps.0, l.wid.0, l.sys.0), f.map_or(l.clock.1, |f| f.end_y), cr.bottom, true);
    let fg = GetForegroundWindow();
    let (lft, rgt) = (sc(6), cr.right - sc(6));
    let cx = (lft + rgt) / 2;
    let left = i18n::style::side() == i18n::style::Side::Left;
    let hot = HOT.get();
    let active_bg = mix(pal().active, pal().accent, 0.12);
    let cell = |y: i32, len: i32| RECT { left: lft, top: y, right: rgt, bottom: y + len };
    let titles = side_titles();

    paint_lead(dc, &l, hot, f_glyph, cell);

    BTNS.with_borrow(|btns| {
        for (i, b) in btns.iter().take(PRIMARY_N.get()).enumerate() {
            let y = l.btn_pos(i as i32);
            let r = cell(y, l.bw);
            let mid = y + l.bw / 2;
            let act = b.wins.contains(&fg);
            let att = !act && crate::paint::win10::attention(&b.wins); // flashing: blinks until it is activated (#129)
            // icon hover growth on the center buttons: Start grows alone, apps grow with their neighbours
            let n = PRIMARY_N.get() as i32;
            let (iscale, th) = if i == 0 { icon_scale(0, hot == 0) } else { dock_scale(i as i32, hot, n) };
            let ta = hv(2000 + i as i32, act);
            let tp = press_t(i as i32);
            let rest = side_button_bg(titles && i != 0 && !b.wins.is_empty());
            let classic = i != 0 && crate::paint::win10::enabled();
            if classic {
                crate::paint::win10::draw(dc, r, cr, crate::second::current_edge(), &b.wins, (th > 0.01 || tp > 0.0, act, att));
            } else if rest != pal().bg || th > 0.01 || ta > 0.01 || tp > 0.0 {
                fill(dc, r, mix(mix(mix(rest, pal().hover, th), active_bg, ta), pal().accent, 0.5 * tp), bar_btn_rad());
            }
            if att && !classic {
                fill(dc, r, mix(pal().bg, pal().accent, 0.4), sc(8));
            }
            if i == 0 {
                let edge = if left { GrowEdge::Left } else { GrowEdge::Right };
                start_logo(dc, grow_rect_from_edge(r, cap_scale(r, iscale, edge, cr.right, cr.bottom), edge), th, tp);
                continue;
            }
            let ic = match b.pin {
                Some(p) => PINS.with_borrow(|pins| pins.get(p).map_or(null_mut(), |p| p.icon)),
                None => b.icon,
            };
            let ic = if ic.is_null() { b.wins.first().map_or(ic, |&w| icon_of(w)) } else { ic }; // a pin whose icon failed to load (#91)
            // no pop-in: an icon is always drawn at the size it was loaded at (the 260 ms zoom read as "the icons
            // changed size when the app opened")
            // titled or not, the icon follows the chosen app-icon size, bounded by its row height and the
            // drawable band (`rgt - lft`, inside the side padding) (#4066)
            let want = bar_compact_icon();
            let full = fit::side_compact_icon(want, l.bw, rgt - lft, fit::side_paint_air(want, l.bw, icon_air()), sc(12));
            // grows only in the icons-only column (and away from the screen edge): with titles the text follows the icon
            let grow = if titles { 1.0 } else { iscale.min(((l.bw - sc(2)) as f32 / full.max(1) as f32).max(1.0)) };
            let (pl, gl) = bar_label_pad();
            let icx = if titles { lft + pl + full / 2 } else { cx };
            let base_r = RECT { left: icx - full / 2, top: mid - full / 2, right: icx + full / 2, bottom: mid + full / 2 };
            let vedge = if left { GrowEdge::Left } else { GrowEdge::Right };
            let grow = cap_scale(base_r, grow, vedge, cr.right, cr.bottom);
            let rr = grow_rect_from_edge(base_r, grow, vedge);
            let isz = (full as f32 * grow * (1.0 - 0.10 * tp)).round() as i32;
            task_icon(dc, ic, rr.left, rr.top, isz, att, &b.wins);
            if titles && !b.wins.is_empty() {
                let min = b.wins.iter().all(|&w| IsIconic(w) != 0);
                let tc = if classic && att { crate::paint::win10::INK } else if act || att { pal().text } else if min { mix(pal().dim, pal().text, 0.3) } else { mix(pal().text, pal().dim, 0.15) };
                SelectObject(dc, f_txt);
                text(dc, &b.title, RECT { left: lft + pl + full + gl, right: rgt - pl, ..r }, tc, DT_LEFT);
            }
            if !b.wins.is_empty() {
                // the running-app pill stands on the edge facing the screen's border
                let min = b.wins.iter().all(|&w| IsIconic(w) != 0);
                let pl = sc(6) + (sc(12) as f32 * ta) as i32;
                let col = if act || att { pal().accent } else if min { mix(pal().dim, pal().bg, 0.45) } else { pal().dim };
                let px = if left { sc(1) } else { cr.right - sc(4) };
                app_mark(dc, RECT { left: px, top: mid - pl / 2, right: px + sc(3), bottom: mid + pl / 2 }, l.bw, &b.wins, col, act || att, true);
            }
        }
    });

    let has_chevron = tray::chevron_shown();
    let bar = bar_idx();
    let (tray_top, grid, top_line) = match f {
        Some(f) => (f.tray_top, Some(f.tray), f.top_line),
        None => {
            let g = tray::Rows::primary(cr.right, bar.len() + usize::from(has_chevron));
            let half = g.map_or(sc(9), |g| g.divider_half(sc(9)));
            (l.apps.0, g, (cx - half, cx + half))
        }
    };
    if crate::opt(Opt::NoTrayLine) == 0 {
        let sep_y = f.map_or(l.apps.0, |f| f.top) - sc(5);
        fill(dc, RECT { left: top_line.0, top: sep_y, right: top_line.1, bottom: sep_y + 1 }, pal().line, 0);
    }

    let tray_cell = |k: usize| grid.map_or_else(|| cell(tray_top + k as i32 * sc(24), sc(24)), |g| g.bounds(tray_top, k));
    if has_chevron {
        let c = tray_cell(0);
        glow(dc, TAPP, hot == TAPP, c, pal().bg, pal().hover, sc(8));
        let turn = hv(TF_KEY, IsWindowVisible(TRAYFLY.get()) != 0);
        let chev_s = tray_grid::glyph_px_for_dpi(display_scale(), tray_grid::metrics().chevron_half());
        chevron(dc, (c.left + c.right) / 2, (c.top + c.bottom) / 2, chev_s, if left { 90.0 } else { 270.0 } + 180.0 * turn, mix(icon_ink(), pal().accent, turn));
    }
    SelectObject(dc, f_txt);
    TAPPS.with_borrow(|t| {
        for (k, &ix) in bar.iter().enumerate() {
            let (id, ti) = (k + 1, &t[ix]);
            let slot = tray::tray_slot(k, has_chevron);
            glow(dc, TAPP + id as i32, hot == TAPP + id as i32, tray_cell(slot), pal().bg, pal().hover, sc(8));
            if !ti.icon.is_null() {
                let r = tray::slot_bounds(cr, tray_top, slot, grid);
                let size = r.right - r.left;
                icon_contrast::draw_tray(dc, r.left, r.top, ti.icon, size);
                tray_attention(dc, ix, r.left, r.top, size);
            }
        }
    });

    paint_power(dc, &l, hot, f_glyph, cell);
    let status = f.map_or_else(|| tray_grid::VertStatus::from_live(l.sys.0, cr.right), |f| f.status);
    tray_grid::paint_system_v_at(dc, &status, hot, [f_txt, f_small, f_bold]);
    if let Some(vd) = f.and_then(|f| f.v_div) {
        fill(dc, vd, pal().line, 0);
    }

    let cb = match f {
        Some(f) => match f.clock { Some(r) => r, None => return },
        None if l.clock.1 <= l.clock.0 => return,
        None => side_clock_rect(cr.right, l.clock.0, l.clock.1, titles, sc(NARROW_PAD_X), sc(6)),
    };
    glow(dc, CLOCK, hot == CLOCK || fly::is_open(fly::Kind::Cal) && !fly::month_only(), cb, pal().bg, pal().hover, sc(8));
    paint_vert_clock(dc, cb, f_bold, f_small);
}

