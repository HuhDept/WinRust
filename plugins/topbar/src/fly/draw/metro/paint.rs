#![allow(unsafe_op_in_unsafe_fn)]
//! Frame, header, footer, and power dropdown painting for the Windows 8.1 Metro Start menu (strictly 0 px geometry).

use super::*;
use super::hit::{all_apps_entries, search_active, showing_list};
use super::layout::{
    LRect, footer_h, footer_layout, header_layout, power_menu_rect, power_menu_row,
    power_menu_rows, side_margin, viewport_bottom, viewport_top,
};
use super::paint_body::{paint_all_apps_body, paint_tiles_body};

/// Draws the Windows 8.1 Metro Start menu.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn paint_start_metro(
    dc: HDC,
    _k: Kind,
    w: i32,
    h: i32,
    f_txt: HFONT,
    f_small: HFONT,
    f_glyph: HFONT,
    f_semi: HFONT,
    f_title: HFONT,
    f_metro_title: HFONT,
) {
    let over = OVER.get();
    let q = QUERY.with_borrow(|q| q.clone());
    let q_empty = q.is_empty();
    let p = pal();
    let mp = metro_palette(p, style().light());
    let (pw, ph) = (sc(w), sc(h));
    let t = sc(1).max(1);

    // Flat Metro background (0 px corners); add crisp 1 px border in floating panel mode.
    if i18n::style::atmos::current().is_some() {
        i18n::style::atmos::fill(dc, 0, 0, pw, ph, mp.bg);
    } else {
        fill(dc, RECT { left: 0, top: 0, right: pw, bottom: ph }, mp.bg, 0);
    }
    if !crate::start_metro_full() {
        let border = mix(mp.bg, mp.text, 0.16);
        fill(dc, RECT { left: 0, top: 0, right: pw, bottom: t }, border, 0);
        fill(dc, RECT { left: 0, top: ph - t, right: pw, bottom: ph }, border, 0);
        fill(dc, RECT { left: 0, top: 0, right: t, bottom: ph }, border, 0);
        fill(dc, RECT { left: pw - t, top: 0, right: pw, bottom: ph }, border, 0);
    }

    let search_on = search_active();
    let hdr = header_layout(w, search_on);
    let list_mode = showing_list();

    // Header: large Segoe UI Light title on the left, Search & Power square buttons on the right.
    SelectObject(dc, f_metro_title);
    let heading = if !q_empty {
        t!("Поиск", "Search", ar: "بحث", ja: "検索", pt: "Pesquisar", zh: "搜索", cs: "Hledat", es: "Buscar", de: "Suchen", fr: "Rechercher", tr: "Ara", tw: "搜尋", ko: "검색", uk: "Пошук", pl: "Szukaj")
    } else if list_mode {
        t!("Приложения", "Apps", ar: "التطبيقات", ja: "アプリ", pt: "Apps", zh: "应用", cs: "Aplikace", es: "Aplicaciones", de: "Apps", fr: "Applications", tr: "Uygulamalar", tw: "應用程式", ko: "앱", uk: "Програми", pl: "Aplikacje")
    } else {
        t!("Пуск", "Start", ar: "ابدأ", ja: "スタート", pt: "Iniciar", zh: "开始", cs: "Start", es: "Inicio", de: "Start", fr: "Démarrer", tr: "Başlat", tw: "開始", ko: "시작", uk: "Пуск", pl: "Start")
    };
    text(dc, heading, hdr.title.to_phys(), mp.text, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
    SelectObject(dc, f_txt);

    draw_header_btn(dc, hdr.search_btn, "\u{E721}", over == Some(Act::MetroSearch), search_on, &mp, f_glyph);
    draw_header_btn(dc, hdr.power_btn, "\u{E7E8}", over == Some(Act::PowerMenu), POWER_MENU.get(), &mp, f_glyph);
    if w > 800 {
        let user = i18n::account::display_name().to_string();
        if !user.is_empty() {
            SelectObject(dc, f_txt);
            let ur = LRect::new((hdr.search_btn.left - 220).max(hdr.title.left + 160), hdr.search_btn.top, hdr.search_btn.left - 14, hdr.search_btn.bottom);
            text(dc, &user, ur.to_phys(), mp.text, DT_RIGHT | DT_VCENTER | DT_END_ELLIPSIS);
        }
    }

    // Optional square search bar below the header (field_bg matches ime::paint's pal().text).
    if let Some(sb) = hdr.search_bar {
        let src = sb.to_phys();
        let field_bg = if style().light() { rgb(255, 255, 255) } else { mix(mp.bg, 0, 0.28) };
        let hint_col = if style().light() { p.dim } else { mp.dim };
        fill(dc, src, mp.accent, 0);
        fill(dc, inset(src, sc(2).max(1)), field_bg, 0);
        SelectObject(dc, f_glyph);
        text(dc, "\u{E721}", RECT { left: src.left + sc(10), top: src.top, right: src.left + sc(34), bottom: src.bottom }, hint_col, DT_CENTER | DT_VCENTER);
        SelectObject(dc, f_txt);
        let field = RECT { left: src.left + sc(40), top: src.top, right: src.right - sc(10), bottom: src.bottom };
        if !ime::paint(dc, &q, field) {
            text(dc, t!("Введите для поиска", "Type to search apps", ja: "アプリを検索", pt: "Digite para pesquisar apps", zh: "输入以搜索应用", cs: "Vyhledejte aplikace", es: "Escribe para buscar aplicaciones", de: "Tippen, um Apps zu suchen", fr: "Saisissez du texte pour rechercher des applications", tr: "Uygulama aramak için yazın", tw: "輸入以搜尋應用程式", ko: "앱 검색", uk: "Введіть для пошуку програм", ar: "اكتب للبحث في التطبيقات", pl: "Pisz, aby wyszukać aplikacje"), field, hint_col, DT_LEFT | DT_VCENTER);
        }
    }

    // Prepare data before locking APPS to avoid re-entrant deadlocks.
    let f = filtered();
    let pin_items = lock_pins().items.clone();
    warm_pin_names(&pin_items);
    let entries = if list_mode { all_apps_entries() } else { Vec::new() };
    let apps = lock_apps();

    let vp_top = viewport_top(w, search_on);
    let vp_bot = viewport_bottom(w, h);
    let sy = SCROLL_Y.get();
    let chosen = CHOSEN.get();
    let sel = SEL.get();

    let saved = SaveDC(dc);
    IntersectClipRect(dc, 0, sc(vp_top), pw, sc(vp_bot));
    if list_mode {
        paint_all_apps_body(dc, w, vp_top, vp_bot, sy, &entries, &f, &apps, !q_empty, chosen, sel, over, &mp, f_txt, f_semi);
    } else {
        paint_tiles_body(dc, w, vp_top, vp_bot, sy, &pin_items, &f, &apps, chosen, sel, over, &mp, f_small, f_txt);
    }
    RestoreDC(dc, saved);

    // Footer: ↓ / ↑ toggle button at bottom-left, status or power confirmation at bottom-right.
    paint_footer(dc, w, h, q_empty, list_mode, over, &mp, f_small, f_glyph);

    // Square Power dropdown menu overlay.
    if POWER_MENU.get() && !asks_power() {
        paint_power_menu(dc, w, h, over, &mp, f_txt, f_glyph);
    }

    // Open Pinned Group card overlay.
    if q_empty {
        paint_open_group(dc, w, h, apps.as_slice(), card(), f_small, f_txt, f_title, start_icon_sizes().pin, None);
    }
}

unsafe fn draw_header_btn(dc: HDC, lrc: LRect, glyph: &str, hot: bool, active: bool, mp: &MetroPalette, f_glyph: HFONT) {
    let rc = lrc.to_phys();
    if active {
        fill(dc, rc, mp.accent, 0);
    } else if hot {
        fill(dc, rc, mix(mp.bg, mp.text, 0.14), 0);
    }
    SelectObject(dc, f_glyph);
    let fg = if active { mp.on_accent } else { mp.text };
    text(dc, glyph, rc, fg, DT_CENTER | DT_VCENTER);
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_footer(dc: HDC, w: i32, h: i32, q_empty: bool, list_mode: bool, over: Option<Act>, mp: &MetroPalette, f_small: HFONT, f_glyph: HFONT) {
    let ft = footer_layout(w, h);
    let m = side_margin(w);
    let line_y = sc(h - footer_h(w));
    fill(dc, RECT { left: sc(m), top: line_y, right: sc(w - m), bottom: line_y + sc(1).max(1) }, mix(mp.bg, mp.text, 0.12), 0);

    if q_empty {
        let trc = ft.toggle_btn.to_phys();
        let hot = over == Some(Act::MetroToggleView);
        fill(dc, trc, if hot { mp.accent } else { mix(mp.bg, mp.text, 0.16) }, 0);
        fill(dc, inset(trc, sc(1).max(1)), if hot { mp.accent } else { mp.bg }, 0);
        SelectObject(dc, f_glyph);
        let glyph = if list_mode { "\u{E74A}" } else { "\u{E74B}" };
        text(dc, glyph, trc, if hot { mp.on_accent } else { mp.text }, DT_CENTER | DT_VCENTER);
    }

    if asks_power() {
        let pv = CONFIRM.get() as u8;
        let cancel = ft.confirm_cancel.to_phys();
        let go = ft.confirm_go.to_phys();
        fill(dc, cancel, if over == Some(Act::PowerNo) { mix(mp.bg, mp.text, 0.20) } else { mix(mp.bg, mp.text, 0.10) }, 0);
        fill(dc, go, if over == Some(Act::PowerGo(pv)) { mp.accent_hot } else { mp.accent }, 0);
        SelectObject(dc, f_small);
        text(dc, crate::power_cancel(), cancel, mp.text, DT_CENTER | DT_VCENTER);
        text(dc, crate::power_verb(pv), go, mp.on_accent, DT_CENTER | DT_VCENTER);
        text(dc, crate::power_question(pv), ft.hint.to_phys(), mp.dim, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
    } else {
        let note = NOTE.with_borrow(|n| n.clone());
        let hint = if !note.is_empty() {
            note
        } else if over == Some(Act::MetroToggleView) {
            if list_mode {
                t!("Плитки", "Start tiles", ar: "مربعات ابدأ", ja: "スタート タイル", pt: "Blocos do Iniciar", zh: "开始磁贴", cs: "Dlaždice Start", es: "Mosaicos de Inicio", de: "Start-Kacheln", fr: "Vignettes Démarrer", tr: "Başlat kutucukları", tw: "開始磚", ko: "시작 타일", uk: "Плитки Пуску", pl: "Kafelki Start").to_string()
            } else {
                t!("Все приложения", "All apps", ar: "جميع التطبيقات", ja: "すべてのアプリ", pt: "Todos os apps", zh: "所有应用", cs: "Všechny aplikace", es: "Todas las aplicaciones", de: "Alle Apps", fr: "Toutes les applications", tr: "Tüm uygulamalar", tw: "所有應用程式", ko: "모든 앱", uk: "Усі програми", pl: "Wszystkie aplikacje").to_string()
            }
        } else {
            String::new()
        };
        if !hint.is_empty() {
            SelectObject(dc, f_small);
            text(dc, &hint, ft.hint.to_phys(), mp.dim, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        }
    }
}

unsafe fn paint_power_menu(dc: HDC, w: i32, h: i32, over: Option<Act>, mp: &MetroPalette, f_txt: HFONT, f_glyph: HFONT) {
    let pw = power_order();
    let n = power_menu_rows(w, h, pw.len());
    if n == 0 {
        return;
    }
    let menu = power_menu_rect(w, h, n);
    let mrc = menu.to_phys();
    winrust_common::dwrite::flush_text_frame();
    fill(dc, mrc, mix(mp.bg, mp.text, 0.28), 0);
    fill(dc, inset(mrc, sc(1).max(1)), mp.card_bg, 0);
    for (i, &pwr) in pw.iter().take(n).enumerate() {
        let rc = power_menu_row(menu, i).to_phys();
        let hot = over == Some(Act::Power(pwr));
        if hot {
            fill(dc, rc, mp.accent, 0);
        }
        let fg = if hot { mp.on_accent } else { mp.text };
        SelectObject(dc, f_glyph);
        text(dc, power_face(pwr).0, RECT { left: rc.left + sc(8), right: rc.left + sc(36), ..rc }, fg, DT_CENTER | DT_VCENTER);
        SelectObject(dc, f_txt);
        text(dc, crate::power_verb(pwr), RECT { left: rc.left + sc(42), right: rc.right - sc(8), ..rc }, fg, DT_LEFT | DT_VCENTER);
    }
}
