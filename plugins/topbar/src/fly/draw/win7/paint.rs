//! Win7 Start menu painter: Aero Glass double bevel + 54-degree reflection, theme-derived
//! `extended_palette` columns, expandable "All Programs" / "Back" toggle, and B4-inscribed avatar.

use super::*;
use super::layout::{
    all_programs_rect, avatar_rect, content_bottom, divider_x, footer_rect, rows_bottom,
    search_rect, shutdown_rect,
};
use i18n::materials::AeroPassParams;
use i18n::style::{BarSurfaceKind, color::SrgbPremul8};

/// Draw the Win7-style Start menu using `resolved_bar().extended_palette` and Aero Glass/Opaque surface.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn paint_start_win7(dc: HDC, _k: Kind, w: i32, h: i32, f_txt: HFONT, f_small: HFONT, f_glyph: HFONT, _f_semi: HFONT, f_title: HFONT) {
    let over = OVER.get();
    let q = QUERY.with_borrow(|q| q.clone());
    let r = i18n::style::resolved_bar();
    let ext = &r.extended_palette;
    let p = pal();
    let q_empty = q.is_empty();
    let aero = r.bar_surface == BarSurfaceKind::Win7Aero;
    let frame_bg = if aero { ext.titlebar_active_bg.to_colorref().raw() } else { ext.elevated_pane.to_colorref().raw() };
    let left_bg = ext.window_client.to_colorref().raw();
    let left_fg = ext.text_primary.to_colorref().raw();
    let left_dim = ext.text_secondary.to_colorref().raw();
    let right_fg = if aero { ext.titlebar_active_fg.to_colorref().raw() } else { ext.text_primary.to_colorref().raw() };
    let right_dim = mix(right_fg, frame_bg, 0.28);

    let (pw, ph) = (sc(w), sc(h));
    let t = sc(1).max(1);
    if i18n::style::atmos::current().is_some() {
        i18n::style::atmos::fill(dc, 0, 0, pw, ph, frame_bg);
    } else {
        fill(dc, RECT { left: 0, top: 0, right: pw, bottom: ph }, frame_bg, 0);
        let lift = mix(frame_bg, rgb(255, 255, 255), if aero { 0.16 } else { 0.05 });
        let gh = sc(140).min(ph).max(1);
        for y in 0..gh {
            fill(dc, RECT { left: 0, top: y, right: pw, bottom: y + 1 }, mix(lift, frame_bg, y as f32 / gh as f32), 0);
        }
        if aero {
            paint_aero_bevel_and_reflection(dc, pw, ph, ext.titlebar_active_bg.with_alpha(255));
        }
    }
    if !aero {
        let line = mix(frame_bg, right_fg, 0.14);
        fill(dc, RECT { left: 0, top: 0, right: pw, bottom: t }, line, 0);
        fill(dc, RECT { left: 0, top: ph - t, right: pw, bottom: ph }, line, 0);
        fill(dc, RECT { left: 0, top: 0, right: t, bottom: ph }, line, 0);
        fill(dc, RECT { left: pw - t, top: 0, right: pw, bottom: ph }, line, 0);
    }

    // ---- Left column white/theme client surface ----
    let left_pane = RECT { left: sc(MARGIN - 6), top: sc(TOP_MARGIN - 6), right: sc(MARGIN + LEFT_W + 6), bottom: sc(content_bottom(h) + 4) };
    fill(dc, left_pane, mix(frame_bg, left_fg, 0.22), sc(6));
    fill(dc, inset(left_pane, 1), left_bg, sc(5));

    let sy = SCROLL_Y.get();
    let f = crate::fly::filtered();
    let pin_items = lock_pins().items.clone();
    warm_pin_names(&pin_items);
    let apps = lock_apps();
    let all_progs = WIN7_ALL_PROGRAMS.get() || !q_empty;
    let pin_n = if all_progs { 0 } else { visible_pin_count(q_empty).min(pin_items.len()) };
    let app_limit = if all_progs { f.len() } else { f.len().min(8) };

    let clip = RECT { left: sc(MARGIN - 4), top: sc(TOP_MARGIN), right: sc(MARGIN + LEFT_W + 4), bottom: sc(rows_bottom(h)) };
    let saved = SaveDC(dc);
    IntersectClipRect(dc, clip.left, clip.top, clip.right, clip.bottom);
    SelectObject(dc, f_txt);
    let drag_pin = PIN_DRAG.get().filter(|d| d.active).and_then(|d| match d.src {
        PinDragSrc::Top(idx) => Some(idx),
        _ => None,
    });
    for i in 0..pin_n {
        let Some(rc) = row_clip(left_row(i, sy), h) else { continue };
        let sel = drag_pin == Some(i) || (drag_pin.is_none() && SEL.get() == i);
        let is_hot = drag_pin.is_none() && over == Some(Act::PinItem(i));
        draw_row(dc, rc, sel, is_hot, left_bg, left_fg, p.accent);
        draw_pinned_item(dc, rc, &pin_items[i], apps.as_ref(), f_txt, f_glyph, left_fg, left_dim);
    }
    for i in 0..app_limit {
        let Some(rc) = row_clip(left_row(pin_n + i, sy), h) else { continue };
        let Some(&ai) = f.get(i) else { continue };
        let Some(app) = apps.get(ai) else { continue };
        let sel = SEL.get() == pin_n + i;
        let is_hot = over == Some(Act::App(i));
        draw_row(dc, rc, sel, is_hot, left_bg, left_fg, p.accent);
        draw_app_row(dc, rc, app, left_fg);
    }
    RestoreDC(dc, saved);

    // ---- Expandable "All Programs ▸" / "◂ Back" toggle above search box ----
    let ap = all_programs_rect(h);
    fill(dc, RECT { left: ap.left, top: ap.top - sc(3), right: ap.right, bottom: ap.top - sc(2) }, mix(left_bg, left_fg, 0.14), 0);
    let ap_hot = over == Some(Act::AllPrograms);
    if ap_hot { fill(dc, ap, mix(left_bg, p.accent, 0.22), sc(4)); }
    SelectObject(dc, f_txt);
    let ap_lbl = if WIN7_ALL_PROGRAMS.get() {
        t!("◂ Назад", "◂ Back", es: "◂ Atrás", de: "◂ Zurück", fr: "◂ Retour", zh: "◂ 返回", tw: "◂ 返回", uk: "◂ Назад")
    } else {
        t!("Все программы ▸", "All Programs ▸", es: "Todos los programas ▸", de: "Alle Programme ▸", fr: "Tous les programmes ▸", zh: "所有程序 ▸", tw: "所有程式 ▸", uk: "Усі програми ▸")
    };
    text(dc, ap_lbl, RECT { left: ap.left + sc(10), top: ap.top, right: ap.right - sc(10), bottom: ap.bottom }, left_fg, DT_LEFT | DT_VCENTER);

    // Divider between left and right columns.
    let dx = divider_x();
    fill(dc, RECT { left: dx, top: sc(TOP_MARGIN), right: dx + t, bottom: sc(content_bottom(h)) }, mix(frame_bg, right_fg, 0.10), 0);

    if show_start_search() {
        let sr = search_rect(h);
        let search_hot = over == Some(Act::Keyboard);
        let field_base = mix(left_bg, left_fg, 0.05);
        panel(dc, sr, field_base, mix(field_base, left_fg, 0.20), sc(6));
        SelectObject(dc, f_glyph);
        text(dc, "\u{E721}", RECT { left: sr.left + sc(12), top: sr.top, right: sr.left + sc(36), bottom: sr.bottom }, left_dim, DT_CENTER | DT_VCENTER);
        SelectObject(dc, f_txt);
        let field = RECT { left: sr.left + sc(44), top: sr.top, right: sr.right - sc(KEYBOARD_W), bottom: sr.bottom };
        if !ime::paint(dc, &q, field) {
            text(dc, tr!("topbar.type_to_search_apps_2"), field, left_dim, DT_LEFT | DT_VCENTER);
        }
        let kr = keyboard_rect(h);
        glow(dc, 1_009_900, search_hot, sr, field_base, p.hover, sc(6));
        SelectObject(dc, f_glyph);
        text(dc, "\u{E765}", kr, if search_hot { left_fg } else { left_dim }, DT_CENTER | DT_VCENTER);
    }

    // ---- Right column: B4-inscribed top avatar + system links ----
    let av = avatar_rect(w);
    fill(dc, av, mix(frame_bg, rgb(255, 255, 255), 0.45), sc(6));
    let av_in = inset(av, sc(2).max(1));
    fill(dc, av_in, mix(frame_bg, p.accent, 0.35), sc(4));
    SelectObject(dc, f_glyph);
    text(dc, "\u{E77B}", av_in, rgb(255, 255, 255), DT_CENTER | DT_VCENTER);

    for (j, &li) in crate::fly::win7_links(h).iter().enumerate() {
        draw_link_row(dc, link_rect(j, w), li, over == Some(Act::Link(li as u8)), frame_bg, right_fg, right_dim, f_txt, f_glyph);
    }

    // ---- Bottom right: shut-down split button or confirmation ----
    if asks_power() {
        let pv = CONFIRM.get() as u8;
        let (cancel, go) = confirm_rects(w, h);
        let rest = mix(frame_bg, p.hover, 0.75);
        fill(dc, cancel, rest, sc(6));
        glow(dc, 1_009_901, over == Some(Act::PowerNo), cancel, rest, p.hover, sc(6));
        SelectObject(dc, f_small);
        text(dc, crate::power_cancel(), cancel, right_fg, DT_CENTER | DT_VCENTER);
        let go_base = mix(rest, p.accent, 0.45);
        fill(dc, go, go_base, sc(6));
        glow(dc, 1_009_902, over == Some(Act::PowerGo(pv)), go, go_base, p.hover, sc(6));
        text(dc, crate::power_verb(pv), go, right_fg, DT_CENTER | DT_VCENTER);
    } else {
        paint_shutdown_button(dc, w, h, over, frame_bg, right_fg, p, f_txt, f_glyph);
    }

    draw_footer(dc, w, h, f_small, over, frame_bg, right_dim);

    if POWER_MENU.get() && !asks_power() {
        let pw = power_order();
        let n = power_menu_rows(w, h, pw.len());
        if n > 0 {
            let menu = power_menu_rect(w, h, n);
            winrust_common::dwrite::flush_text_frame();
            surface(dc, menu, card(), sc(8));
            for (i, &pwr) in pw.iter().take(n).enumerate() {
                let rc = power_menu_row(menu, i);
                let hot = over == Some(Act::Power(pwr));
                if hot { fill(dc, rc, mix(p.bg, p.accent, 0.24), sc(4)); }
                SelectObject(dc, f_glyph);
                text(dc, power_face(pwr).0, RECT { left: rc.left + sc(8), right: rc.left + sc(38), ..rc }, if hot { icon_ink() } else { p.dim }, DT_CENTER | DT_VCENTER);
                SelectObject(dc, f_txt);
                text(dc, crate::power_verb(pwr), RECT { left: rc.left + sc(44), right: rc.right - sc(8), ..rc }, p.text, DT_LEFT | DT_VCENTER);
            }
        }
    }
    if q_empty {
        paint_open_group(dc, w, h, apps.as_slice(), card(), f_small, f_txt, f_title, start_icon_sizes().pin, None);
    }
}

unsafe fn paint_aero_bevel_and_reflection(dc: HDC, pw: i32, ph: i32, base: i18n::style::color::Rgba8) {
    let params = AeroPassParams::default();
    let outer = SrgbPremul8::from_rgba(params.bevel_outer).over_opaque(base).to_colorref().raw();
    let inner = SrgbPremul8::from_rgba(params.bevel_inner).over_opaque(base).to_colorref().raw();
    // 1 px outer + 1 px inner double bevel.
    for (o, c) in [(0, outer), (1, inner)] {
        fill(dc, RECT { left: o, top: o, right: pw - o, bottom: o + 1 }, c, 0);
        fill(dc, RECT { left: o, top: ph - 1 - o, right: pw - o, bottom: ph - o }, c, 0);
        fill(dc, RECT { left: o, top: o, right: o + 1, bottom: ph - o }, c, 0);
        fill(dc, RECT { left: pw - 1 - o, top: o, right: pw - o, bottom: ph - o }, c, 0);
    }
    // Static 54-degree diagonal glass reflection streak across the frame.
    let dx_per_y = 1.0 / params.static_reflection_angle_deg.to_radians().tan().max(0.2);
    let streak_w = sc(64).max(16);
    let base_x = (pw / 2).max(sc(96));
    let glint = mix(base.to_colorref().raw(), rgb(255, 255, 255), 0.12);
    for y in 2..(ph - 2).max(2) {
        let sx = base_x - (y as f32 * dx_per_y).round() as i32;
        if sx + streak_w > 2 && sx < pw - 2 {
            fill(dc, RECT { left: sx.max(2), top: y, right: (sx + streak_w).min(pw - 2), bottom: y + 1 }, glint, 0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_shutdown_button(dc: HDC, w: i32, h: i32, over: Option<Act>, frame_bg: u32, fg: u32, p: &Pal, f_txt: HFONT, f_glyph: HFONT) {
    let (full, main, arrow) = (shutdown_rect(w, h), shutdown_main_rect(w, h), shutdown_arrow_rect(w, h));
    let base = mix(frame_bg, p.hover, 0.65);
    fill(dc, full, base, sc(6));
    if over == Some(Act::Power(3)) {
        fill(dc, RECT { right: arrow.left, ..full }, mix(frame_bg, p.accent, 0.30), sc(6));
    } else if over == Some(Act::PowerMenu) {
        fill(dc, RECT { left: arrow.left, ..full }, p.hover, sc(6));
    }
    let gap = sc(8);
    fill(dc, RECT { left: arrow.left, top: full.top + gap, right: arrow.left + sc(1).max(1), bottom: full.bottom - gap }, mix(frame_bg, fg, 0.20), 0);
    SelectObject(dc, f_glyph);
    text(dc, "\u{F04D}", RECT { left: main.left + sc(10), top: main.top, right: main.left + sc(40), bottom: main.bottom }, fg, DT_CENTER | DT_VCENTER);
    SelectObject(dc, f_txt);
    text(dc, crate::power_verb(3), RECT { left: main.left + sc(46), top: main.top, right: main.right - sc(4), bottom: main.bottom }, fg, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
    SelectObject(dc, f_glyph);
    text(dc, "\u{E70E}", arrow, fg, DT_CENTER | DT_VCENTER);
}

unsafe fn draw_row(dc: HDC, rc: RECT, sel: bool, hot: bool, bg: u32, fg: u32, accent: u32) {
    if sel { fill(dc, rc, mix(bg, accent, 0.26), sc(4)); }
    else if hot { fill(dc, rc, mix(bg, fg, 0.10), sc(4)); }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_pinned_item(dc: HDC, rc: RECT, item: &crate::start_pins::StartItem, apps: &[crate::fly::start::AppEntry], f_txt: HFONT, f_glyph: HFONT, fg: u32, dim: u32) {
    let px = start_icon_sizes().list;
    let icon_of = |path: &str| -> HICON {
        apps.iter().find(|a| a.path_str.eq_ignore_ascii_case(path)).map_or_else(|| cached_icon(&wide(path), px), |a| cached_icon(&a.path, px))
    };
    let label = |right: i32| RECT { left: rc.left + sc(52), top: rc.top, right: rc.right - sc(right), bottom: rc.bottom };
    match item {
        crate::start_pins::StartItem::App(path) => {
            draw_row_icon(dc, rc, icon_of(path), px);
            text(dc, &app_name_for_path(apps, path), label(12), fg, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        }
        crate::start_pins::StartItem::Group { name, apps: members } => {
            draw_row_icon(dc, rc, members.first().map_or(null_mut(), |p| icon_of(p)), px);
            let title = if name.trim().is_empty() { tr!("topbar.group") } else { name.as_str() };
            text(dc, title, label(30), fg, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
            SelectObject(dc, f_glyph);
            text(dc, "\u{E76C}", RECT { left: rc.right - sc(30), top: rc.top, right: rc.right - sc(10), bottom: rc.bottom }, dim, DT_CENTER | DT_VCENTER);
            SelectObject(dc, f_txt);
        }
    }
}

unsafe fn draw_row_icon(dc: HDC, rc: RECT, ic: HICON, px: i32) {
    if ic.is_null() { return; }
    let isz = px.min(rc.bottom - rc.top - sc(8)).max(sc(16));
    draw_icon(dc, ic, (rc.left + sc(12)) as f32, (rc.top + (rc.bottom - rc.top - isz) / 2) as f32, isz as f32, 0.0);
}

unsafe fn draw_app_row(dc: HDC, rc: RECT, app: &crate::fly::start::AppEntry, fg: u32) {
    let px = start_icon_sizes().list;
    draw_row_icon(dc, rc, cached_icon(&app.path, px), px);
    text(dc, &app.name, RECT { left: rc.left + sc(52), top: rc.top, right: rc.right - sc(12), bottom: rc.bottom }, fg, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_link_row(dc: HDC, rc: RECT, li: usize, hot: bool, bg: u32, fg: u32, dim: u32, f_txt: HFONT, f_glyph: HFONT) {
    let Some(&(glyph, _, label, _, _, _, _)) = i18n::style::START_LINKS.get(li) else { return };
    let ink = if hot { fg } else { dim };
    if hot { fill(dc, rc, mix(bg, fg, 0.14), sc(4)); }
    SelectObject(dc, f_glyph);
    text(dc, glyph, RECT { left: rc.left + sc(8), top: rc.top, right: rc.left + sc(34), bottom: rc.bottom }, ink, DT_CENTER | DT_VCENTER);
    SelectObject(dc, f_txt);
    text(dc, label, RECT { left: rc.left + sc(44), top: rc.top, right: rc.right - sc(8), bottom: rc.bottom }, ink, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
}

unsafe fn draw_footer(dc: HDC, w: i32, h: i32, f_small: HFONT, over: Option<Act>, bg: u32, dim: u32) {
    let hint = if let Some(Act::Power(power) | Act::PowerGo(power)) = over {
        crate::power_verb(power).to_string()
    } else if let pv @ 0..=6 = CONFIRM.get() {
        crate::power_question(pv as u8).to_string()
    } else {
        let note = NOTE.with_borrow(|n| n.clone());
        if !note.is_empty() {
            note
        } else {
            let user = i18n::account::display_name().to_string();
            if user.is_empty() {
                tr!("topbar.log_on_as").to_string()
            } else {
                user
            }
        }
    };
    let line = sc(h - FOOTER_H);
    fill(dc, RECT { left: sc(MARGIN), top: line, right: sc(w - MARGIN), bottom: line + sc(1).max(1) }, mix(bg, dim, 0.20), 0);
    SelectObject(dc, f_small);
    text(dc, &hint, footer_rect(w, h), dim, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
}

/// Draw the Win7 tools dropdown: a compact strip of tool glyphs in one row above the bar.
pub(crate) unsafe fn paint_tools(dc: HDC, w: i32, h: i32, f_glyph: HFONT) {
    let (over, p) = (OVER.get(), pal());
    fill(dc, r(0, 0, w, h), mix(p.bg, p.text, 0.18), 0);
    fill(dc, RECT { left: 1, top: 1, right: sc(w) - 1, bottom: sc(h) - 1 }, card(), 0);
    SelectObject(dc, f_glyph);
    for (i, &key) in crate::tools_keys().iter().enumerate() {
        let rc = tool_rect(i);
        if over == Some(Act::Tool(key)) { fill(dc, rc, mix(p.bg, p.accent, 0.26), sc(8)); }
        let glyph = match key { GEAR => "\u{E713}", SEARCH => "\u{E721}", TASKVIEW => "\u{E7C4}", TRASH => "\u{E74D}", _ => continue };
        text(dc, glyph, rc, if over == Some(Act::Tool(key)) { icon_ink() } else { mix(p.dim, icon_ink(), 0.45) }, DT_CENTER | DT_VCENTER);
    }
}
