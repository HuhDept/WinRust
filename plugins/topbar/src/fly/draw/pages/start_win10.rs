#![allow(unsafe_op_in_unsafe_fn)]
//! What only Start's Windows 10 layout draws: the tiles, the rail at the left and the question after a power button.

use super::*;
use super::start_tiles::{cached_icon, draw_stack_on_outline};

/// The text colour, `alpha` of 255 opaque, as GDI+ takes it.
fn ink(alpha: u32) -> u32 {
    let c = pal().text;
    alpha << 24 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255)
}

/// One tile: a lighter square with the icon in its middle and the name at the bottom left, on two lines if it must; a
/// small one has no name. A group shows the icons of its apps, as many as it has room for.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn paint_tile(dc: HDC, idx: usize, rc: RECT, item: &crate::start_pins::StartItem, apps: &[AppEntry], sel: bool, hot: bool, f_small: HFONT, f_txt: HFONT) {
    let base = mix(pal().bg, pal().text, 0.11);
    fill(dc, rc, base, sc(4));
    row_glow(dc, 2_000_000 + idx as i32, hot, rc, base, mix(pal().bg, pal().text, 0.18), sc(4));
    if sel || hot {
        fill_outline_alpha(dc, inset(rc, sc(1)), 0, ink(if sel { 0xE0 } else { 0x70 }), sc(if sel { 2 } else { 1 }) as f32, sc(4));
    }
    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
    let small = w < sc(60);
    let icon = |path: &str, x: i32, y: i32, px: i32| {
        let ic = cached_icon(&wide(path), sc(48));
        if !ic.is_null() { crate::mac::draw_icon(dc, ic, x as f32, y as f32, px as f32, 0.0); }
    };
    let name = match item {
        crate::start_pins::StartItem::App(path) => {
            let px = sc(if small { 24 } else if h > sc(110) { 48 } else { 32 });
            icon(path, (rc.left + rc.right - px) / 2, rc.top + (h - px) / 2 - if small { 0 } else { sc(2) }, px);
            app_name_for_path(apps, path)
        }
        crate::start_pins::StartItem::Group { name, apps: members } => {
            let (px, gap) = if small { (sc(16), sc(4)) } else { (sc(26), sc(8)) };
            let room = if small { h } else { h - sc(24) }; // over the name
            let (cols, rows) = (((w - gap) / (px + gap)).max(1), ((room - gap) / (px + gap)).max(1));
            let (x0, y0) = if small { (rc.left + (w - cols * (px + gap) + gap) / 2, rc.top + (h - rows * (px + gap) + gap) / 2) } else { (rc.left + gap, rc.top + sc(10)) };
            for (i, m) in (0..cols * rows).zip(members) {
                icon(m, x0 + i % cols * (px + gap), y0 + i / cols * (px + gap), px);
            }
            name.clone()
        }
    };
    if !small {
        use winrust_common::dwrite::{draw_text, measure_text};
        SelectObject(dc, f_small);
        let (left, right) = (rc.left + sc(8), rc.right - sc(6));
        let line = measure_text(dc, "Ag", 0, DT_SINGLELINE | DT_NOPREFIX).1.max(1);
        let tall = measure_text(dc, &name, right - left, DT_WORDBREAK | DT_NOPREFIX).1.clamp(line, 2 * line);
        let bottom = rc.bottom - sc(4);
        draw_text(dc, &name, RECT { left, top: bottom - tall, right, bottom }, pal().text, DT_LEFT | DT_TOP | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX);
        SelectObject(dc, f_txt);
    }
}

/// The arrow at the right end of a folder's row.
pub(super) unsafe fn paint_chevron(dc: HDC, rc: RECT, open: bool) {
    let f = CreateFontW(-sc(10), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(winrust_common::style::icon_face()).as_ptr());
    let old = SelectObject(dc, f);
    text(dc, if open { "\u{E70E}" } else { "\u{E70D}" }, RECT { left: rc.right - sc(36), ..rc }, pal().text, DT_CENTER);
    SelectObject(dc, old);
    winrust_common::dwrite::flush_text_frame(); // the text is drawn with the font it was given
    DeleteObject(f);
}

/// "Expand" under the recently added apps.
pub(super) unsafe fn paint_expand(dc: HDC, rc: RECT, hot: bool, hov: u32, f_txt: HFONT) {
    row_glow(dc, 7_000_000, hot, rc, pal().bg, hov, sc(6));
    SelectObject(dc, f_txt);
    let open = ALL_ADDED.get();
    let label = if open { t!("Свернуть", "Collapse", ar: "طي", ja: "折りたたむ", pt: "Recolher", zh: "折叠", cs: "Sbalit", es: "Contraer", de: "Reduzieren", fr: "Réduire", tr: "Daralt", tw: "摺疊", ko: "축소", uk: "Згорнути", pl: "Zwiń") }
        else { t!("Развернуть", "Expand", ar: "توسيع", ja: "展開", pt: "Expandir", zh: "展开", cs: "Rozbalit", es: "Expandir", de: "Erweitern", fr: "Développer", tr: "Genişlet", tw: "展開", ko: "확장", uk: "Розгорнути", pl: "Rozwiń") };
    text(dc, label, RECT { left: rc.left + sc(12), ..rc }, pal().text, DT_LEFT);
    let tw = winrust_common::dwrite::measure_text(dc, label, 0, DT_SINGLELINE | DT_NOPREFIX).0;
    paint_chevron(dc, RECT { right: rc.left + sc(12) + tw + sc(32), ..rc }, open);
}

pub(super) unsafe fn paint_tile_ghost(dc: HDC, at: POINT, item: &crate::start_pins::StartItem, apps: &[AppEntry], f_small: HFONT, f_txt: HFONT) {
    let (w, h) = tile_px(size_of_tile(item));
    winrust_common::dwrite::flush_text_frame();
    let (left, top) = (at.x - w / 2, at.y - h / 2);
    paint_tile(dc, 900_000, RECT { left, top, right: left + w, bottom: top + h }, item, apps, true, false, f_small, f_txt);
}

/// What letting go of the dragged pin would do: an outline on the tile it would make a group with, or, between tiles of
/// the Windows 10 layout, a bar where it would go (elsewhere the pins already move aside).
pub(super) unsafe fn draw_drop_preview(dc: HDC, drag: Option<PinDrag>, to: Option<(usize, crate::start_pins::DropAction, RECT)>) {
    let (Some(d), Some((target, action, rc))) = (drag, to) else { return };
    if d.src == PinDragSrc::Top(target) {
        return;
    }
    if matches!(action, crate::start_pins::DropAction::StackOn(_)) {
        draw_stack_on_outline(dc, rc);
    } else if tiles_on() {
        let x = if d.cur.0 < (rc.left + rc.right) / 2 { rc.left - sc(4) } else { rc.right };
        fill(dc, RECT { left: x, right: x + sc(4), ..rc }, pal().accent, sc(2));
    }
}

fn rail_face(a: Act) -> (&'static str, String) {
    match a {
        Act::StartRail => ("\u{E700}", t!("Пуск", "Start", ar: "ابدأ", ja: "スタート", pt: "Iniciar", zh: "开始", cs: "Start", es: "Inicio", de: "Start", fr: "Démarrer", tr: "Başlat", tw: "開始", ko: "시작", uk: "Пуск", pl: "Start").to_uppercase()),
        Act::StartUser => ("\u{E77B}", crate::mac::user_name()),
        _ => ("\u{E7E8}", t!("Питание", "Power", ar: "الطاقة", ja: "電源", pt: "Energia", zh: "电源", cs: "Napájení", es: "Inicio/Apagado", de: "Ein/Aus", fr: "Marche/Arrêt", tr: "Güç", tw: "電源", ko: "전원", uk: "Живлення", pl: "Zasilanie").to_string()),
    }
}

pub(super) unsafe fn paint_rail(dc: HDC, w: i32, h: i32, f_glyph: HFONT, f_txt: HFONT, f_small: HFONT, over: Option<Act>) {
    let t = rail_open_t();
    let open = t > 0.0;
    let base = mix(pal().bg, pal().text, 0.06 * t);
    let saved = SaveDC(dc);
    if open {
        winrust_common::dwrite::flush_text_frame();
        let edge = sc(STRIP_W) + (sc(RAIL_OPEN_W - STRIP_W) as f32 * t) as i32;
        IntersectClipRect(dc, 0, 0, edge, sc(h));
        fill(dc, r(0, 0, RAIL_OPEN_W, h), base, 0);
    }
    for (rc, a) in rail_rects(h) {
        if matches!(a, Act::PowerGo(_) | Act::PowerNo) { continue; }
        glow(dc, rc.top * 4096 + rc.left + 1_000_000, over == Some(a), rc, base, mix(base, pal().text, 0.12), 0);
        let box_rc = RECT { right: rc.left + sc(STRIP_W), ..rc };
        let d = sc(20);
        let (x, y) = ((box_rc.left + box_rc.right - d) / 2, (rc.top + rc.bottom - d) / 2);
        let (glyph, name) = rail_face(a);
        if a != Act::StartUser || !crate::mac::draw_avatar(dc, x as f32, y as f32, d as f32) {
            SelectObject(dc, f_glyph);
            text(dc, glyph, box_rc, pal().text, DT_CENTER);
        }
        if open {
            SelectObject(dc, f_txt);
            text(dc, &name, RECT { left: box_rc.right, right: rc.left + sc(RAIL_OPEN_W - 8), ..rc }, pal().text, DT_LEFT | DT_END_ELLIPSIS);
        }
    }
    if open { winrust_common::dwrite::flush_text_frame(); }
    RestoreDC(dc, saved);
    let note = NOTE.with_borrow(|n| n.clone());
    if asks_power() {
        winrust_common::dwrite::flush_text_frame();
        surface(dc, r(STRIP_W + 8, h - 112, STRIP_W + 288, h - 8), card(), sc(10));
        SelectObject(dc, f_small);
        text(dc, crate::power_question(CONFIRM.get() as u8), r(STRIP_W + 20, h - 104, STRIP_W + 276, h - 64), pal().text, DT_LEFT);
        for (rc, a) in rail_rects(h) {
            let (rest, lit, label) = match a {
                Act::PowerGo(p) => (mix(pal().bg, BAD, 0.45), BAD, crate::power_verb(p)),
                Act::PowerNo => (mix(pal().bg, pal().hover, 0.6), pal().hover, crate::power_cancel()),
                _ => continue,
            };
            fill(dc, rc, rest, sc(8));
            glow(dc, rc.top * 4096 + rc.left + 1_000_000, over == Some(a), rc, rest, lit, sc(8));
            text(dc, label, rc, pal().text, DT_CENTER);
        }
    } else if !note.is_empty() {
        winrust_common::dwrite::flush_text_frame();
        surface(dc, r(STRIP_W + 8, h - 48, w - 8, h - 8), card(), sc(8));
        SelectObject(dc, f_small);
        text(dc, &note, r(STRIP_W + 20, h - 48, w - 20, h - 8), pal().text, DT_LEFT);
    }
}
