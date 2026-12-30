//! Refined Fluent List view: 3 risk-grouped sections, toggle switches, inline expandable details (`›`),
//! direct access to component settings (`⚙`), smooth scrollbar, and a pinned dynamic summary bar.
use super::*;
use winrust_common::scrollbar::Bar;

const FLUENT_BG: u32 = rgb(28, 31, 36);
const FLUENT_CARD: u32 = rgb(36, 40, 48);
const FLUENT_HOVER: u32 = rgb(43, 48, 58);
const FLUENT_DRAWER: u32 = rgb(26, 29, 36);
const FLUENT_BORDER: u32 = rgb(56, 62, 74);
const FLUENT_MUTED: u32 = rgb(149, 162, 178);
const ROW_L: f32 = 24.0;
const ROW_R: f32 = DESK_W - 26.0;

struct RowGeom {
    index: usize,
    card: Box4,
    header: Box4,
    toggle: Box4,
    chevron: Box4,
    gear: Option<Box4>,
    drawer_gear: Option<Box4>,
    expanded: bool,
}

fn layout_rows(page: u8, upd: bool, scroll: i32) -> (Vec<(Risk, f32)>, Vec<RowGeom>, f32) {
    let vp = list_viewport();
    let mut y = vp[1] + LIST_PAD_Y - scroll as f32;
    let start_y = y;
    let mut headers = Vec::new();
    let mut items = Vec::new();
    for risk in Risk::ALL {
        let group: Vec<usize> = rows().filter(|&i| risk_of(PLUGINS[i].name) == risk).collect();
        if group.is_empty() {
            continue;
        }
        headers.push((risk, y));
        y += LIST_SEC_HEAD_H;
        for i in group {
            let expanded = is_list_expanded(i);
            let show_gear = PLUGINS[i].settings && page == 0 && !upd;
            let h = list_row_height(expanded, show_gear);
            let card = [ROW_L, y, ROW_R, y + h];
            let header = [ROW_L, y, ROW_R, y + LIST_ROW_H];
            let mid = y + LIST_ROW_H / 2.0;
            let chevron = [ROW_R - 36.0, mid - 14.0, ROW_R - 8.0, mid + 14.0];
            let toggle = [ROW_R - 84.0, mid - 10.0, ROW_R - 44.0, mid + 10.0];
            let gear = show_gear.then(|| {
                let gw = if PLUGINS[i].name == "wintools" { 74.0 } else { 32.0 };
                [toggle[0] - 10.0 - gw, mid - 13.0, toggle[0] - 10.0, mid + 13.0]
            });
            let drawer_gear = (expanded && show_gear).then_some([ROW_L + 58.0, y + h - 28.0, ROW_L + 190.0, y + h - 8.0]);
            items.push(RowGeom { index: i, card, header, toggle, chevron, gear, drawer_gear, expanded });
            y += h + LIST_ROW_GAP;
        }
        y += LIST_SEC_GAP;
    }
    let total_h = (y - start_y + LIST_PAD_Y).max(0.0);
    (headers, items, total_h)
}

pub(crate) fn list_bar(page: u8, upd: bool, s: f32) -> Bar {
    let vp = list_viewport();
    let (_, _, total_h) = layout_rows(page, upd, 0);
    let sb = list_scrollbar_box();
    let vp_h = vp[3] - vp[1];
    Bar {
        top: (sb[1] * s).round() as i32,
        len: ((sb[3] - sb[1]) * s).round() as i32,
        page: vp_h.round() as i32,
        max: max_scroll(total_h, vp_h),
        min_thumb: (28.0 * s).round() as i32,
    }
}

pub(crate) fn clamp_scroll(page: u8, upd: bool) {
    let vp = list_viewport();
    let (_, _, total_h) = layout_rows(page, upd, 0);
    let max = max_scroll(total_h, vp[3] - vp[1]);
    LIST_SCROLL.set(LIST_SCROLL.get().clamp(0, max));
}

pub(crate) fn hit_list(s: &State, inside: impl Fn(Box4) -> bool) -> Option<usize> {
    let vp = list_viewport();
    if !inside(vp) {
        return None;
    }
    let (_, items, _) = layout_rows(s.page, s.upd, LIST_SCROLL.get());
    for row in items {
        if row.card[3] <= vp[1] || row.card[1] >= vp[3] {
            continue;
        }
        if let Some(g) = row.gear.filter(|&b| inside(b)) {
            let _ = g;
            return Some(ID_GEAR + row.index);
        }
        if let Some(dg) = row.drawer_gear.filter(|&b| inside(b)) {
            let _ = dg;
            return Some(ID_GEAR + row.index);
        }
        if s.page == 0 && inside(row.toggle) {
            let clickable = !s.upd || STALE[row.index].load(Relaxed);
            return clickable.then_some(ID_CHECK + row.index);
        }
        if inside(row.chevron) || inside(row.header) {
            return Some(ID_LIST_EXPAND + row.index);
        }
    }
    None
}

pub(crate) unsafe fn paint(ui: &Ui, s: &State, hover: Option<usize>) {
    clamp_scroll(s.page, s.upd);
    let vp = list_viewport();
    ui.gradient([0.0, TOP_H, WIN_W, DESK_H], rgb(24, 34, 46), FLUENT_BG);

    let saved = SaveDC(ui.dc);
    let (cl, ct, cr, cb) = (ui.px(vp[0]), ui.px(vp[1]), ui.px(vp[2]), ui.px(vp[3]));
    IntersectClipRect(ui.dc, cl, ct, cr, cb);
    GdipSetClipRectI(ui.g, cl, ct, cr - cl, cb - ct, CombineModeIntersect);

    let scroll = LIST_SCROLL.get();
    let (headers, items, _) = layout_rows(s.page, s.upd, scroll);
    let keep_ws = keep_windows_search();
    let icons = winrust_common::style::icon_face();
    let (l_what, l_touches, l_undo) = detail_labels();

    for (risk, y) in headers {
        if y + LIST_SEC_HEAD_H < vp[1] || y > vp[3] {
            continue;
        }
        let (title, hint) = section_header(risk);
        ui.text(title, [ROW_L + 2.0, y, ROW_L + 360.0, y + 24.0], 12.5, 600, rgb(214, 221, 230), DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        ui.text(hint, [ROW_L + 360.0, y, ROW_R - 2.0, y + 24.0], 11.5, 400, FLUENT_MUTED, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
    }

    for row in items {
        if row.card[3] < vp[1] || row.card[1] > vp[3] {
            continue;
        }
        let i = row.index;
        let p = &PLUGINS[i];
        let l = s.look(i);
        let risk = risk_of(p.name);
        let row_hot = hover == Some(ID_LIST_EXPAND + i) || hover == Some(ID_CHECK + i) || hover == Some(ID_GEAR + i);
        let fill = if row_hot { FLUENT_HOVER } else { FLUENT_CARD };
        let line = if l.word.is_some_and(|w| w.1) { BAD } else if l.now { TEXT } else { FLUENT_BORDER };
        ui.round(row.card, 7.0, fill, line);
        if let Some(stripe) = risk_stripe(risk) {
            ui.shape([row.card[0], row.card[1] + 2.0, row.card[0] + 3.5, row.card[3] - 2.0], 1.5, argb(stripe, 255));
        }

        // Icon badge
        let mid = row.header[1] + LIST_ROW_H / 2.0;
        let ico = [ROW_L + 14.0, mid - 16.0, ROW_L + 46.0, mid + 16.0];
        let ico_bg = if l.on { lerp(FLUENT_CARD, tile_color(p.name), 0.24) } else { rgb(46, 51, 61) };
        ui.round(ico, 6.0, ico_bg, ico_bg);
        ui.text_in(p.glyph, ico, 15.0, 400, if l.on { tile_color(p.name) } else { FLUENT_MUTED }, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);

        // Title + optional lock + status pill + micro-subtitle
        let right_lim = row.gear.map_or(row.toggle[0] - 12.0, |g| g[0] - 10.0);
        let mut tx = ROW_L + 58.0;
        if risk == Risk::Permanent {
            ui.text_in("\u{E72E}", [tx, row.header[1] + 9.0, tx + 15.0, row.header[1] + 29.0], 11.5, 400, rgb(235, 130, 115), DT_LEFT | DT_VCENTER | DT_SINGLELINE, icons);
            tx += 17.0;
        }
        let title = p.title.get();
        let tw = ui.width(title, 13.5, 600).min(right_lim - tx);
        ui.text(title, [tx, row.header[1] + 9.0, tx + tw + 4.0, row.header[1] + 29.0], 13.5, 600, TEXT, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        if let Some((word, bad)) = l.word {
            let sx = tx + tw + 12.0;
            if sx + 40.0 < right_lim {
                ui.text(word, [sx, row.header[1] + 10.0, right_lim, row.header[1] + 29.0], 11.0, 600, if bad { rgb(255, 138, 128) } else { LIT }, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
        }
        let info = plugin_info(p.name, keep_ws);
        ui.text(info.sub, [ROW_L + 58.0, row.header[1] + 30.0, right_lim, row.header[3] - 6.0], 11.5, 400, FLUENT_MUTED, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

        // Gear button (with count for wintools)
        if let Some(gb) = row.gear {
            let ghot = hover == Some(ID_GEAR + i);
            ui.round(gb, 5.0, if ghot { rgb(58, 66, 78) } else { rgb(46, 52, 62) }, if ghot { ACCENT } else { FLUENT_BORDER });
            if p.name == "wintools" {
                let lbl = format!("{}/8", wt_selected().count());
                ui.text_in("\u{E713}", [gb[0] + 7.0, gb[1], gb[0] + 23.0, gb[3]], 12.0, 400, if ghot { ON_ACCENT } else { SOFT }, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);
                ui.text(&lbl, [gb[0] + 24.0, gb[1], gb[2] - 6.0, gb[3]], 11.5, 600, if ghot { ON_ACCENT } else { SOFT }, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            } else {
                ui.text_in("\u{E713}", gb, 13.0, 400, if ghot { ON_ACCENT } else { SOFT }, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);
            }
        }

        // Toggle switch + expand chevron
        switch(ui, row.toggle, l.on, l.faded || locked(i) || s.page != 0);
        let chot = hover == Some(ID_LIST_EXPAND + i);
        let chev_glyph = if row.expanded { "\u{E70D}" } else { "\u{E76C}" };
        ui.text_in(chev_glyph, row.chevron, 11.0, 400, if chot || row.expanded { TEXT } else { FLUENT_MUTED }, DT_CENTER | DT_VCENTER | DT_SINGLELINE, icons);

        // Expanded inline drawer
        if row.expanded {
            let dy = row.header[3];
            ui.shape([row.card[0] + 4.0, dy, row.card[2] - 1.0, row.card[3] - 1.0], 5.0, argb(FLUENT_DRAWER, 255));
            ui.shape([row.card[0] + 10.0, dy, row.card[2] - 10.0, dy + 1.0], 0.0, argb(FLUENT_BORDER, 255));
            let dx = ROW_L + 58.0;
            let dr = ROW_R - 18.0;
            ui.text(&format!("{l_what} {}", info.what), [dx, dy + 8.0, dr, dy + 38.0], 11.5, 400, SOFT, DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS);
            ui.text(&format!("{l_touches} {}", info.touches), [dx, dy + 38.0, dr, dy + 68.0], 11.5, 400, SOFT, DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS);
            ui.text(&format!("{l_undo} {}", info.undo), [dx, dy + 68.0, dr, dy + 98.0], 11.5, 400, SOFT, DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS);
            if let Some(dg) = row.drawer_gear {
                ui.text(options_link_label(), dg, 11.5, 600, if hover == Some(ID_GEAR + i) { TEXT } else { LIT }, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            }
        }
        if l.faded {
            ui.shape(row.card, 7.0, argb(FLUENT_BG, 160));
        }
    }

    // Scrollbar thumb
    let bar = list_bar(s.page, s.upd, ui.s);
    if let Some((t, b)) = bar.thumb(scroll) {
        let sb = list_scrollbar_box();
        let active = LIST_DRAG.get().is_some();
        ui.round([sb[0], t as f32 / ui.s, sb[2], b as f32 / ui.s], 4.0, if active { rgb(125, 140, 158) } else { rgb(78, 88, 102) }, if active { rgb(125, 140, 158) } else { rgb(78, 88, 102) });
    }

    GdipResetClip(ui.g);
    RestoreDC(ui.dc, saved);

    paint_summary_bar(ui, s);
}

unsafe fn paint_summary_bar(ui: &Ui, s: &State) {
    let sb = list_summary_box();
    ui.shape(sb, 0.0, argb(rgb(21, 25, 32), 255));
    ui.shape([sb[0], sb[1], sb[2], sb[1] + 1.0], 0.0, argb(FLUENT_BORDER, 255));
    let sum = current_summary();
    let left_text = summary_line(sum);
    let left_fg = if sum.permanent > 0 { rgb(255, 158, 146) } else { SOFT };
    let (msg, ok) = MSG.lock().unwrap().clone();
    let (right_text, right_fg) = if !msg.is_empty() {
        (msg, if ok { SOFT } else { rgb(255, 166, 156) })
    } else if s.page == 0 && LTSC_NOTE.get() {
        (ltsc_notice().to_string(), rgb(242, 212, 152))
    } else if s.page == 0 && !winrust_common::proc::elevated() {
        (t!("Нет прав администратора: запустите от имени администратора", "Not an administrator: run the installer as administrator", id: "Bukan administrator: jalankan penginstal sebagai administrator", ar: "لست مسؤولًا: شغّل المثبّت كمسؤول", ja: "管理者ではありません: 管理者として実行してください", pt: "Sem direitos de administrador: execute como administrador", zh: "没有管理员权限：请以管理员身份运行", es: "Sin permisos de administrador: ejecuta el instalador como administrador", de: "Kein Administrator: Starten Sie das Setup als Administrator", fr: "Vous n’êtes pas administrateur : relancez l’installeur en tant qu’administrateur", tr: "Yönetici izni yok: kurucuyu yönetici olarak aç", tw: "沒有系統管理員權限：請以系統管理員身分執行安裝程式", ko: "관리자 권한이 없습니다. 설치 프로그램을 관리자 권한으로 실행하세요.", uk: "Немає прав адміністратора: запустіть від імені адміністратора", pl: "Brak uprawnień administratora: uruchom instalator jako administrator").into(), rgb(255, 166, 156))
    } else {
        (String::new(), FLUENT_MUTED)
    };
    if right_text.is_empty() {
        ui.text(&left_text, [PAD, sb[1], WIN_W - PAD, sb[3]], 12.0, 500, left_fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    } else {
        ui.text(&left_text, [PAD, sb[1], 360.0, sb[3]], 12.0, 500, left_fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        ui.text(&right_text, [370.0, sb[1], WIN_W - PAD, sb[3]], 11.5, 400, right_fg, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
}
