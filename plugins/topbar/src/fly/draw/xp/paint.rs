//! Windows XP two-column Start menu painter (Luna gradient header/footer, white left pane, light-blue right pane).

use super::*;
use super::layout::{
    all_programs_rect, avatar_rect, confirm_rects, footer_rect, header_rect, left_list_bottom,
    left_list_top, left_pane_rect, left_row, left_row_clip, logoff_rect, right_link_rect,
    right_pane_rect, shutdown_rect,
};
use crate::mac::draw_icon;
use i18n::materials::{LunaGradientParams, LunaVariant, sample_vertical_srgb};

unsafe fn fill_luna_band(dc: HDC, rc: RECT, variant: LunaVariant, fallback_bg: u32, use_luna: bool) {
    let h = (rc.bottom - rc.top).max(1);
    if use_luna {
        let params = LunaGradientParams::for_variant(variant);
        for dy in 0..h {
            let t = dy as f32 / (h - 1).max(1) as f32;
            let col = sample_vertical_srgb(params.stops, t).to_colorref().raw();
            fill(dc, RECT { left: rc.left, top: rc.top + dy, right: rc.right, bottom: rc.top + dy + 1 }, col, 0);
        }
    } else {
        let hi = mix(fallback_bg, rgb(255, 255, 255), 0.16);
        let lo = mix(fallback_bg, 0, 0.18);
        for dy in 0..h {
            let t = dy as f32 / (h - 1).max(1) as f32;
            fill(dc, RECT { left: rc.left, top: rc.top + dy, right: rc.right, bottom: rc.top + dy + 1 }, mix(hi, lo, t), 0);
        }
    }
}

/// Paints the Windows XP classic two-column Start menu.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn paint_start_xp(
    dc: HDC,
    _k: Kind,
    w: i32,
    h: i32,
    f_txt: HFONT,
    f_small: HFONT,
    f_glyph: HFONT,
    f_semi: HFONT,
    f_title: HFONT,
) {
    let over = OVER.get();
    let r = i18n::style::resolved();
    let ext = &r.extended_palette;
    let luna_var = crate::paint::xp_bar::luna_variant_for(r.era_variant);
    let use_luna = luna_var.is_some() || r.light;
    let variant = luna_var.unwrap_or(LunaVariant::Blue);
    let hdr_bg = ext.titlebar_active_bg.to_colorref().raw();
    let hdr_fg = if luna_var.is_some() { ext.titlebar_active_fg.to_colorref().raw() } else if use_luna { rgb(255, 255, 255) } else { ext.titlebar_active_fg.to_colorref().raw() };
    let left_bg = if use_luna { rgb(255, 255, 255) } else { ext.window_client.to_colorref().raw() };
    let left_fg = if use_luna { rgb(0x00, 0x00, 0x00) } else { ext.text_primary.to_colorref().raw() };
    let right_bg = if variant == LunaVariant::Blue && use_luna { rgb(0xD3, 0xE5, 0xFA) } else { ext.elevated_pane.to_colorref().raw() };
    let right_fg = if variant == LunaVariant::Blue && use_luna { rgb(0x0A, 0x24, 0x6A) } else { ext.text_primary.to_colorref().raw() };
    let sel_bg = if variant == LunaVariant::Blue && use_luna { rgb(0x31, 0x6A, 0xC5) } else { ext.accent_ramp.base.to_colorref().raw() };
    let sel_fg = ext.on_accent.to_colorref().raw();
    let border_c = if use_luna { sample_vertical_srgb(LunaGradientParams::for_variant(variant).stops, 1.0).to_colorref().raw() } else { ext.stroke_default.to_colorref().raw() };

    let (pw, ph) = (sc(w), sc(h));
    fill(dc, RECT { left: 0, top: 0, right: pw, bottom: ph }, border_c, 0);

    // ---- Top Luna header: avatar + username ----
    let hdr = header_rect(w);
    fill_luna_band(dc, RECT { left: 2, top: 2, right: pw - 2, bottom: hdr.bottom }, variant, hdr_bg, use_luna);
    let av = avatar_rect(w);
    fill(dc, av, rgb(255, 255, 255), sc(4));
    let av_in = inset(av, sc(2).max(1));
    fill(dc, av_in, mix(hdr_bg, rgb(255, 255, 255), 0.25), sc(2));
    SelectObject(dc, f_glyph);
    text(dc, "\u{E77B}", av_in, rgb(255, 255, 255), DT_CENTER | DT_VCENTER);

    let user = std::env::var("USERNAME").unwrap_or_else(|_| "User".into());
    SelectObject(dc, f_title);
    let uname_rc = RECT { left: av.right + sc(10), top: hdr.top, right: pw - sc(12), bottom: hdr.bottom };
    if hdr_fg == rgb(255, 255, 255) {
        text(dc, &user, RECT { left: uname_rc.left + 1, top: uname_rc.top + 1, right: uname_rc.right, bottom: uname_rc.bottom }, rgb(0x00, 0x1E, 0x5A), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
    }
    text(dc, &user, uname_rc, hdr_fg, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);

    // Classic XP subtle orange/gold accent line below the blue Luna header.
    let line_h = sc(1).max(1);
    let (accent_top, accent_bot) = if use_luna {
        (rgb(0xE6, 0x8B, 0x2C), rgb(0xF2, 0xC9, 0x77))
    } else {
        let a = ext.accent_ramp.base.to_colorref().raw();
        (a, mix(a, rgb(255, 255, 255), 0.35))
    };
    fill(dc, RECT { left: 2, top: hdr.bottom - line_h * 2, right: pw - 2, bottom: hdr.bottom - line_h }, accent_top, 0);
    fill(dc, RECT { left: 2, top: hdr.bottom - line_h, right: pw - 2, bottom: hdr.bottom }, accent_bot, 0);

    // ---- Two column panes ----
    let lp = left_pane_rect(w, h);
    let rp = right_pane_rect(w, h);
    fill(dc, lp, left_bg, 0);
    fill(dc, rp, right_bg, 0);
    fill(dc, RECT { left: rp.left, top: lp.top, right: rp.left + 1, bottom: lp.bottom }, mix(right_bg, border_c, 0.35), 0);

    // ---- Left column: pinned apps, separator, frequent apps ----
    let sy = SCROLL_Y.get();
    let f = crate::fly::filtered();
    let pin_items = lock_pins().items.clone();
    warm_pin_names(&pin_items);
    let apps = lock_apps();
    let (pin_n, total_rows) = xp_rows();
    let freq_n = total_rows.saturating_sub(pin_n);
    let saved = SaveDC(dc);
    IntersectClipRect(dc, lp.left, sc(left_list_top()), lp.right, sc(left_list_bottom(h)));
    SelectObject(dc, f_txt);
    for i in 0..pin_n {
        let Some(rc) = left_row_clip(left_row(i, sy), h) else { continue };
        let hi = SEL.get() == i || over == Some(Act::PinItem(i));
        if hi { fill(dc, rc, sel_bg, sc(2)); }
        let fg = if hi { sel_fg } else { left_fg };
        paint_xp_pin_row(dc, rc, &pin_items[i], apps.as_slice(), fg, f_semi);
    }
    if pin_n > 0 && freq_n > 0 {
        let sep_y = left_row(pin_n, sy).top;
        if sep_y > sc(left_list_top()) && sep_y < sc(left_list_bottom(h)) {
            fill(dc, RECT { left: lp.left + sc(10), top: sep_y, right: lp.right - sc(10), bottom: sep_y + 1 }, mix(left_bg, left_fg, 0.18), 0);
        }
    }
    SelectObject(dc, f_txt);
    for i in 0..freq_n {
        let row_idx = pin_n + i;
        let Some(rc) = left_row_clip(left_row(row_idx, sy), h) else { continue };
        let Some(&ai) = f.get(i) else { continue };
        let Some(app) = apps.get(ai) else { continue };
        let hi = SEL.get() == row_idx || over == Some(Act::App(i));
        if hi { fill(dc, rc, sel_bg, sc(2)); }
        let px = sc(20);
        draw_icon(dc, cached_icon(&app.path, px), (rc.left + sc(8)) as f32, (rc.top + (rc.bottom - rc.top - px) / 2) as f32, px as f32, 0.0);
        text(dc, &app.name, RECT { left: rc.left + sc(36), top: rc.top, right: rc.right - sc(6), bottom: rc.bottom }, if hi { sel_fg } else { left_fg }, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
    }
    RestoreDC(dc, saved);

    // ---- "All Programs ▸" button at bottom of left column ----
    let ap = all_programs_rect(w, h);
    fill(dc, RECT { left: lp.left + sc(8), top: ap.top - sc(4), right: lp.right - sc(8), bottom: ap.top - sc(3) }, mix(left_bg, left_fg, 0.16), 0);
    let ap_hot = all_programs_highlight(over == Some(Act::AllPrograms), is_open());
    if ap_hot { fill(dc, ap, sel_bg, sc(2)); }
    SelectObject(dc, f_semi);
    let all_label = t!(
        "Все программы", "All Programs",
        es: "Todos los programas", de: "Alle Programme", fr: "Tous les programmes",
        zh: "所有程序", tw: "所有程式", ja: "すべてのプログラム", uk: "Усі програми"
    );
    text(dc, all_label, RECT { left: ap.left + sc(10), top: ap.top, right: ap.right - sc(28), bottom: ap.bottom }, if ap_hot { sel_fg } else { left_fg }, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
    let badge = RECT { left: ap.right - sc(22), top: ap.top + sc(6), right: ap.right - sc(6), bottom: ap.bottom - sc(6) };
    fill(dc, badge, rgb(0x3B, 0xA8, 0x3A), sc(8));
    SelectObject(dc, f_small);
    text(dc, "▸", badge, rgb(255, 255, 255), DT_CENTER | DT_VCENTER);

    // ---- Right column: localized system links with clean vector icons ----
    for (j, &li) in xp_links(h).iter().enumerate() {
        let rc = right_link_rect(j, w);
        let hot = over == Some(Act::Link(li as u8));
        if hot { fill(dc, rc, sel_bg, sc(2)); }
        let label = crate::fly::draw::classic_links::link_label(li);
        let fg = if hot { sel_fg } else { right_fg };
        crate::fly::draw::classic_links::paint_link_icon(dc, RECT { left: rc.left + sc(4), top: rc.top, right: rc.left + sc(26), bottom: rc.bottom }, li, fg);
        SelectObject(dc, f_semi);
        text(dc, label, RECT { left: rc.left + sc(30), top: rc.top, right: rc.right - sc(6), bottom: rc.bottom }, fg, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
    }

    // ---- Bottom Luna footer: Log Off (yellow) + Turn Off Computer (red) ----
    let ftr = footer_rect(w, h);
    fill_luna_band(dc, RECT { left: 2, top: ftr.top, right: pw - 2, bottom: ph - 2 }, variant, hdr_bg, use_luna);
    if asks_power() {
        let pv = CONFIRM.get() as u8;
        let (cancel, go) = confirm_rects(w, h);
        fill(dc, cancel, mix(hdr_bg, rgb(255, 255, 255), if over == Some(Act::PowerNo) { 0.30 } else { 0.16 }), sc(4));
        fill(dc, go, rgb(0xC8, 0x37, 0x2D), sc(4));
        SelectObject(dc, f_small);
        text(dc, crate::power_cancel(), cancel, rgb(255, 255, 255), DT_CENTER | DT_VCENTER);
        text(dc, crate::power_verb(pv), go, rgb(255, 255, 255), DT_CENTER | DT_VCENTER);
    } else {
        paint_footer_btn(dc, logoff_rect(w, h), rgb(0xE8, 0xB4, 0x20), "\u{E7E8}", t!("Выход", "Log Off", es: "Cerrar sesión", de: "Abmelden", fr: "Fermer la session", zh: "注销", tw: "登出", uk: "Вихід"), over == Some(Act::Power(5)), hdr_fg, f_small, f_glyph);
        paint_footer_btn(dc, shutdown_rect(w, h), rgb(0xD6, 0x36, 0x29), "\u{E7E8}", t!("Выключение", "Turn Off", es: "Apagar equipo", de: "Ausschalten", fr: "Arrêter", zh: "关闭计算机", tw: "關閉電腦", uk: "Вимкнення"), over == Some(Act::Power(3)), hdr_fg, f_small, f_glyph);
    }
}

unsafe fn paint_xp_pin_row(dc: HDC, rc: RECT, item: &crate::start_pins::StartItem, apps: &[crate::fly::start::AppEntry], fg: u32, f_semi: HFONT) {
    let px = sc(20);
    let label_rc = RECT { left: rc.left + sc(36), top: rc.top, right: rc.right - sc(6), bottom: rc.bottom };
    SelectObject(dc, f_semi);
    match item {
        crate::start_pins::StartItem::App(path) => {
            let ic = apps.iter().find(|a| a.path_str.eq_ignore_ascii_case(path)).map_or_else(|| cached_icon(&wide(path), px), |a| cached_icon(&a.path, px));
            draw_icon(dc, ic, (rc.left + sc(8)) as f32, (rc.top + (rc.bottom - rc.top - px) / 2) as f32, px as f32, 0.0);
            text(dc, &app_name_for_path(apps, path), label_rc, fg, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        }
        crate::start_pins::StartItem::Group { name, .. } => {
            let title = if name.trim().is_empty() { t!("Группа", "Group", es: "Grupo", zh: "组", tw: "群組", uk: "Група") } else { name.as_str() };
            text(dc, title, label_rc, fg, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_footer_btn(dc: HDC, rc: RECT, badge_col: u32, glyph: &str, label: &str, hot: bool, fg: u32, f_small: HFONT, f_glyph: HFONT) {
    if hot {
        fill(dc, rc, mix(badge_col, rgb(255, 255, 255), 0.25), sc(4));
    }
    let sz = sc(22);
    let bx = rc.left + sc(4);
    let by = rc.top + (rc.bottom - rc.top - sz) / 2;
    let badge = RECT { left: bx, top: by, right: bx + sz, bottom: by + sz };
    fill(dc, badge, rgb(255, 255, 255), sc(4));
    fill(dc, inset(badge, 1), badge_col, sc(3));
    SelectObject(dc, f_glyph);
    text(dc, glyph, badge, rgb(255, 255, 255), DT_CENTER | DT_VCENTER);
    SelectObject(dc, f_small);
    text(dc, label, RECT { left: badge.right + sc(6), top: rc.top, right: rc.right - sc(4), bottom: rc.bottom }, fg, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
}
