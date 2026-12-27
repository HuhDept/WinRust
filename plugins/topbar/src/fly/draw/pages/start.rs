#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use super::start_tiles::{tile_inset, subtle_hover, draw_store_banner, draw_pin_tile, draw_tile_label, draw_list_row_text, draw_drag_ghost, draw_start_footer, draw_empty_hint};
use super::start_win10::{draw_drop_preview, paint_expand, paint_tile};
use super::start_rail::draw_start_letter_rail;

#[allow(clippy::too_many_arguments)]
pub(in crate::fly::draw) unsafe fn paint_start(dc: HDC, _k: Kind, w: i32, h: i32, f_txt: HFONT, f_small: HFONT, f_glyph: HFONT, f_semi: HFONT, f_title: HFONT, f_label: HFONT) {
    let card = card();
    let icons = start_icon_sizes();
    let over = OVER.get();
    let hot = |a: Act| over == Some(a);
    let g = |a: Act, rc: RECT, from: u32, to: u32, rad: i32| glow(dc, rc.top * 4096 + rc.left + 1_000_000, hot(a), rc, from, to, rad);
    let q = QUERY.with_borrow(|q| q.clone());
    if show_start_search() && RectVisible(dc, &r(0, 0, w, start_top())) != 0 {
        // Search bar
        let x = if start_win10() { STRIP_W + 8 } else { 20 }; // beside the rail
        surface(dc, r(x, 20, w - 20, 56), card, sc(36));
        SelectObject(dc, f_glyph);
        text(dc, "\u{E721}", r(x + 8, 20, x + 36, 56), pal().dim, DT_CENTER);
        SelectObject(dc, f_txt);
        let field = r(x + 44, 20, w - 64, 56);
        if !ime::paint(dc, &q, field) {
            text(dc, t!("Введите для поиска", "Type to search apps", ja: "アプリを検索", pt: "Digite para pesquisar apps", zh: "输入以搜索应用", es: "Escribe para buscar aplicaciones", de: "Zum Suchen nach Apps tippen", fr: "Saisissez du texte pour rechercher des applications", tr: "Uygulama aramak için yazın", tw: "輸入以搜尋應用程式", uk: "Введіть для пошуку програм", ar: "اكتب للبحث في التطبيقات", pl: "Pisz, aby wyszukać aplikacje"), field, pal().dim, DT_LEFT);
        }
        let (kr, ka) = (r(w - 58, 24, w - 26, 52), Act::Keyboard);
        g(ka, kr, card, mix(card, pal().text, 0.1), sc(14));
        SelectObject(dc, f_glyph);
        text(dc, "\u{E765}", kr, if hot(ka) { pal().text } else { pal().dim }, DT_CENTER);
        SelectObject(dc, f_txt);
    }
    // Optional mod store banner
    if store_on() { draw_store_banner(dc, w, card, hot(Act::Store), f_glyph, f_txt, f_small); }

    let vp_top = list_y();
    let vp_bot = start_vp_bottom();
    let hov = subtle_hover();

    let saved = SaveDC(dc);
    IntersectClipRect(dc, 0, sc(vp_top), sc(w), sc(vp_bot));

    if start_letters_active() {
        paint_start_letters(dc, w, over, hov, f_title, f_semi, f_txt);
    }
    if start_letters_active() && !tiles_on() {
        RestoreDC(dc, saved);
        paint_view(dc);
        if RectVisible(dc, &r(0, vp_bot, w, h)) != 0 {
            draw_start_footer(dc, w, h, f_glyph, f_txt, f_small, over);
        }
        return;
    }

    let active_drag = PIN_DRAG.get().filter(|d| d.active);
    let drag_on = active_drag.is_some();
    let layout = start_layout(w);
    let shown = layout.split.filter(|_| start_letters_active()).unwrap_or(layout.nodes.len());
    let f = &layout.filtered;
    let pin_items = lock_pins().items.clone();
    let drop_preview = active_drag.and_then(|d| pin_drop_preview(w, d));
    warm_pin_names(&pin_items);
    let apps = lock_apps();

    if layout.pin_count == 0 && (tiles_on() || layout.app_count == 0) {
        let (x, w) = if tiles_on() { tiles_span(w) } else { let p = layout.page(0, w); (p.0, p.1) };
        draw_empty_hint(dc, x, w, vp_top, q.is_empty());
    }

    let now = std::time::Instant::now();
    for (node_idx, node) in layout.nodes.iter().enumerate().take(shown) {
        let (x0, x1, sy) = layout.page(node_idx, w);
        match node {
            StartNode::SectionHeader { text: heading, top, bottom } => {
                let rc = start_node_rect(x0 + 24, *top + 2, x1 - 24, *bottom - 6, sy);
                if RectVisible(dc, &rc) != 0 {
                    SelectObject(dc, if tiles_on() { f_txt } else { f_semi });
                    text(dc, heading, rc, pal().text, DT_LEFT);
                    SelectObject(dc, f_txt);
                }
            }
            StartNode::LetterHeader { label, top, bottom } => {
                let row_rc = start_node_rect(x0 + 12, *top, x1 - 12, *bottom, sy);
                if RectVisible(dc, &row_rc) != 0 {
                    let is_hot = !drag_on && over == Some(Act::LetterHeader(node_idx));
                    row_glow(dc, 5_000_000 + node_idx as i32, is_hot, row_rc, pal().bg, hov, sc(6));
                    SelectObject(dc, if tiles_on() { f_txt } else { f_label });
                    let (right, how) = if tiles_on() { (x0 + 48, DT_CENTER) } else { (x1 - 24, DT_LEFT) }; // over the icons, as in Windows 10
                    text(dc, label, start_node_rect(x0 + 24, *top, right, *bottom, sy), pal().text, how);
                    SelectObject(dc, f_txt);
                }
            }
            StartNode::Expand { top, bottom } => paint_expand(dc, start_node_rect(x0 + 12, *top, x1 - 12, *bottom, sy), over == Some(Act::StartMore), hov, f_txt),
            StartNode::PinTile { idx, left, top, right, bottom } => {
                if active_drag.is_some_and(|d| d.src == PinDragSrc::Top(*idx)) {
                    continue;
                }
                let Some(item) = pin_items.get(*idx) else { continue };
                let (gx, gy) = tile_glide_offset(&pin_item_glide_key(item), now);
                let rc = start_node_rect(*left, *top, *right, *bottom, sy);
                let rc = RECT { left: rc.left + gx, top: rc.top + gy, right: rc.right + gx, bottom: rc.bottom + gy };
                if RectVisible(dc, &rc) == 0 {
                    continue; // scrolled away, or not part of this frame
                }
                let sel = *idx == SEL.get() && CHOSEN.get() && OPEN_PIN_GROUP.get().is_none();
                let is_hot = !drag_on && over == Some(Act::PinItem(*idx));
                if tiles_on() {
                    paint_tile(dc, *idx, rc, item, &apps, sel, is_hot, f_small, f_txt);
                    continue;
                }
                let box_rc = tile_inset(rc);
                let pulse = match item {
                    crate::start_pins::StartItem::App(path) => JUST.with_borrow(|j| {
                        let age = now_ms().saturating_sub(j.1) as f32 / 1200.0;
                        if winrust_common::motion::enabled() && age < 1.0 && !j.0.is_empty() && path.eq_ignore_ascii_case(&j.0) { (1.0 - age) * (1.0 - age) } else { 0.0 }
                    }),
                    _ => 0.0,
                };
                let base = if sel { mix(pal().bg, pal().accent, 0.12) } else { pal().bg };
                if pulse > 0.0 || sel {
                    BUSY.set(BUSY.get() || pulse > 0.0);
                    fill(dc, box_rc, mix(base, pal().accent, 0.45 * pulse), sc(8));
                }
                row_glow(dc, 2_000_000 + *idx as i32, is_hot, box_rc, base, if sel { mix(hov, pal().accent, 0.16) } else { hov }, sc(8));
                draw_pin_tile(dc, rc, item, &apps, card, f_small, f_txt, icons.pin);
            }
            StartNode::AppRow { idx, left, top, right, bottom, tile } => {
                let rc = start_node_rect(*left, *top, *right, *bottom, sy);
                if RectVisible(dc, &rc) == 0 {
                    continue; // scrolled away, or not part of this frame
                }
                let Some(app) = f.get(*idx).and_then(|&ai| apps.get(ai)) else { continue };
                let box_rc = if *tile { tile_inset(rc) } else { rc };
                let pulse = JUST.with_borrow(|j| {
                    let age = now_ms().saturating_sub(j.1) as f32 / 1200.0;
                    if age < 1.0 && !j.0.is_empty() && app.path == wide(&j.0) { (1.0 - age) * (1.0 - age) } else { 0.0 }
                });
                let sel = (layout.pin_count + *idx) == SEL.get() && CHOSEN.get() && OPEN_PIN_GROUP.get().is_none();
                let base = if sel { mix(pal().bg, pal().accent, 0.12) } else { pal().bg };
                if pulse > 0.0 || sel {
                    BUSY.set(BUSY.get() || pulse > 0.0);
                    fill(dc, box_rc, mix(base, pal().accent, 0.45 * pulse), sc(8));
                }
                let is_hot = !drag_on && over == Some(Act::App(*idx));
                row_glow(dc, 3_000_000 + *idx as i32, is_hot, box_rc, base, if sel { mix(hov, pal().accent, 0.16) } else { hov }, sc(8));
                if sel && !*tile {
                    fill(dc, RECT { left: rc.left, top: rc.top + sc(10), right: rc.left + sc(3), bottom: rc.bottom - sc(10) }, pal().accent, sc(3));
                }
                let recent = layout.horizontal_recent && *idx < layout.recent_count;
                let icon_size = if recent { icons.recent.min((rc.right - rc.left - sc(8)).max(1)) } else if *tile { icons.pin } else { icons.list };
                let folder = app.path_str.strip_prefix(GROUP);
                if folder.is_some() {
                    SelectObject(dc, f_glyph);
                    let at = if *tile { RECT { top: rc.top + sc(10), bottom: rc.top + sc(10) + icon_size, ..rc } } else { RECT { left: rc.left + sc(10), right: rc.left + sc(38), ..rc } };
                    text(dc, if folder == Some(lock_open_group().as_str()) { "\u{E70D}" } else { "\u{E8B7}" }, at, pal().accent, DT_CENTER);
                    if tiles_on() { super::start_win10::paint_chevron(dc, rc, folder == Some(lock_open_group().as_str())); }
                    SelectObject(dc, f_txt);
                } else {
                    let ic = cached_icon(&app.path, icons.pin);
                    if !ic.is_null() {
                        let (ix, iy) = if *tile { ((rc.left + rc.right - icon_size) / 2, rc.top + sc(if recent { 7 } else { 10 })) } else { (rc.left + sc(12), (rc.top + rc.bottom - icon_size) / 2) };
                        crate::mac::draw_icon(dc, ic, ix as f32, iy as f32, icon_size as f32, 0.0);
                    }
                }
                if *tile {
                    SelectObject(dc, f_small);
                    let inset = sc(if recent { 6 } else { 4 }).min((rc.right - rc.left) / 4);
                    let label_rc = RECT { left: rc.left + inset, top: rc.top + sc(if recent { 11 } else { 14 }) + icon_size, right: rc.right - inset, bottom: rc.bottom - sc(4) };
                    if recent { text(dc, &app.name, label_rc, pal().text, DT_CENTER); } else { draw_tile_label(dc, &app.name, label_rc); }
                    SelectObject(dc, f_txt);
                    continue;
                }
                let kind = if sel && !q.is_empty() { "Enter ↵" } else if tiles_on() { "" } else if app.is_store { t!("Приложение", "App", ar: "تطبيق", ja: "アプリ", pt: "App", ar: "تطبيق", zh: "应用", es: "Aplicación", fr: "Application", tr: "Uygulama", tw: "應用程式", uk: "Програма", de: "App", pl: "Aplikacja") } else { "" };
                draw_list_row_text(dc, rc, rc.left + sc(46), &app.name, kind, f_txt, f_small);
            }
        }
    }

    draw_drop_preview(dc, active_drag, drop_preview);

    RestoreDC(dc, saved);
    if !tiles_on() { draw_start_letter_rail(dc, &layout, SCROLL_Y.get(), vp_top, vp_bot, card, f_txt, f_semi, f_small, over); }
    paint_view(dc);
    if start_win10() || RectVisible(dc, &r(0, vp_bot, w, h)) != 0 {
        draw_start_footer(dc, w, h, f_glyph, f_txt, f_small, over);
    }

    if q.is_empty() {
        paint_open_group(dc, w, h, &apps, card, f_small, f_txt, f_title, icons.pin, active_drag);
        if let Some(d) = active_drag {
            draw_drag_ghost(dc, d, &pin_items, &apps, card, f_small, f_txt, icons.pin);
        }
    }
}
