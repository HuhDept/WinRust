//! Painting the Charms bar and the Clock Toast with GDI/GDI+ on the windows `wnd.rs` owns.

#![allow(unsafe_op_in_unsafe_fn)]

use super::*;

/// The bar's opaque background; hover is one step lighter, the active charm takes the accent.
const BG: u32 = 0x00111111;
const HOVER: u32 = 0x002B2B2B;
const INK: u32 = 0x00FFFFFF;

/// Paints the whole Charms bar: background, then each charm's hover plate, glyph and label.
pub(super) unsafe fn paint_charms(h: HWND, ps: &PAINTSTRUCT, bar_h: i32, scale: f32, hot: Option<CharmAction>) {
    let hdc = ps.hdc;
    fill(hdc, &ps.rcPaint, BG);
    let mut r: RECT = zeroed();
    GetClientRect(h, &mut r);
    // The window's own size decides where the buttons sit, so the paint and the hit test agree.
    let rects = charm_rects(bar_h, scale);
    for (a, br) in rects {
        let rc = RECT { left: br.0, top: br.1, right: br.2, bottom: br.3 };
        if hot == Some(a) {
            fill(hdc, &rc, HOVER);
        }
        glyph(hdc, a, &br, INK);
        label(hdc, a, &br);
    }
}

/// Paints the clock toast: dark plate, big light time, small date line under it.
pub(super) unsafe fn paint_toast(h: HWND, ps: &PAINTSTRUCT, t: &SYSTEMTIME) {
    let hdc = ps.hdc;
    fill(hdc, &ps.rcPaint, BG);
    let mut r: RECT = zeroed();
    GetClientRect(h, &mut r);
    let time = time_text(t);
    let date = date_text(t);
    set_bk_transparent(hdc);
    let ink = color(INK);
    SetTextColor(hdc, ink);
    let big = (r.right - r.left) / 5;
    let mut f: HFONT = zeroed();
    let of: HFONT = text_font(hdc, big.max(24), 700, &mut f);
    draw_text(hdc, &(r.left, r.top, r.right, r.bottom), &time, DT_CENTER | DT_TOP | DT_SINGLELINE, 0);
    SetTextColor(hdc, color(0x00B0B0B0));
    let _ = text_font(hdc, (big / 3).max(14), 400, &mut f);
    let dr = (r.left, r.top + big + big / 4, r.right, r.bottom);
    draw_text(hdc, &dr, &date, DT_CENTER | DT_TOP | DT_SINGLELINE, 0);
    SelectObject(hdc, of);
}

/// A small vector glyph per charm, drawn with lines and arcs on the button's box.
unsafe fn glyph(hdc: HDC, a: CharmAction, r: &(i32, i32, i32, i32), ink: u32) {
    let cx = (r.0 + r.2) / 2;
    let cy = (r.1 + r.3) / 2;
    let s = (r.2 - r.0) / 4; // glyph box
    let pen = CreatePen(PS_SOLID, 2, color(ink));
    let old = SelectObject(hdc, pen);
    match a {
        CharmAction::Search => {
            // A circle and its handle.
            let rad = s / 2;
            Arc(hdc, cx - rad - s / 4, cy - rad, cx + rad - s / 4, cy + rad, 0, 0, 0, 0);
            MoveToEx(hdc, cx, cy, null_mut());
            LineTo(hdc, cx + s / 2, cy + s / 2);
        }
        CharmAction::Share => {
            // Two dots and the line between them.
            Ellipse(hdc, cx - s / 2, cy - s / 2 - s / 3, cx - s / 2 + 6, cy - s / 2 - s / 3 + 6);
            Ellipse(hdc, cx + s / 2 - 6, cy - 3, cx + s / 2, cy + 3);
            Ellipse(hdc, cx - s / 2, cy + s / 2 + s / 3 - 6, cx - s / 2 + 6, cy + s / 2 + s / 3);
            MoveToEx(hdc, cx - s / 2 + 6, cy - s / 2 - s / 3 + 3, null_mut());
            LineTo(hdc, cx + s / 2 - 6, cy);
            MoveToEx(hdc, cx - s / 2 + 6, cy + s / 2 + s / 3 - 3, null_mut());
            LineTo(hdc, cx + s / 2 - 6, cy);
        }
        CharmAction::Start => {
            // The Windows flag: four panes.
            let (w, hh) = (s / 2, s / 3);
            Rectangle(hdc, cx - w, cy - hh, cx - 2, cy - 2);
            Rectangle(hdc, cx + 2, cy - hh, cx + w, cy - 2);
            Rectangle(hdc, cx - w, cy + 2, cx - 2, cy + hh);
            Rectangle(hdc, cx + 2, cy + 2, cx + w, cy + hh);
        }
        CharmAction::Devices => {
            // A screen on a stand.
            Rectangle(hdc, cx - s / 2, cy - s / 3, cx + s / 2, cy + s / 6);
            MoveToEx(hdc, cx, cy + s / 6, null_mut());
            LineTo(hdc, cx, cy + s / 3);
            MoveToEx(hdc, cx - s / 4, cy + s / 3, null_mut());
            LineTo(hdc, cx + s / 4, cy + s / 3);
        }
        CharmAction::Settings => {
            // A gear: a circle with teeth.
            let rad = s / 2;
            Ellipse(hdc, cx - rad, cy - rad, cx + rad, cy + rad);
            for i in 0..4 {
                let ang = i as f32 * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
                let (dx, dy) = (ang.cos(), ang.sin());
                MoveToEx(hdc, cx + (rad as f32 * dx) as i32, cy + (rad as f32 * dy) as i32, null_mut());
                LineTo(hdc, cx + (rad as f32 * dx * 1.4) as i32, cy + (rad as f32 * dy * 1.4) as i32);
            }
        }
    }
    SelectObject(hdc, old);
    DeleteObject(pen);
}

/// The localized label under the glyph.
unsafe fn label(hdc: HDC, a: CharmAction, r: &(i32, i32, i32, i32)) {
    let txt = match a {
        CharmAction::Search => t!("Поиск", "Search", ja: "検索", pt: "Pesquisa", zh: "搜索", es: "Buscar", tw: "搜尋", uk: "Пошук", fr: "Rechercher", de: "Suchen", tr: "Ara", ar: "بحث", pl: "Szukaj"),
        CharmAction::Share => t!("Общий доступ", "Share", ja: "共有", pt: "Compartilhar", zh: "共享", es: "Compartir", tw: "共用", uk: "Спільний доступ", fr: "Partager", de: "Freigeben", tr: "Paylaş", ar: "مشاركة", pl: "Udostępnij"),
        CharmAction::Start => t!("Пуск", "Start", ja: "スタート", pt: "Iniciar", zh: "开始", es: "Inicio", tw: "開始", uk: "Пуск", fr: "Démarrer", de: "Start", tr: "Başlat", ar: "ابدأ", pl: "Start"),
        CharmAction::Devices => t!("Устройства", "Devices", ja: "デバイス", pt: "Dispositivos", zh: "设备", es: "Dispositivos", tw: "裝置", uk: "Пристрої", fr: "Appareils", de: "Geräte", tr: "Aygıtlar", ar: "أجهزة", pl: "Urządzenia"),
        CharmAction::Settings => t!("Параметры", "Settings", ja: "設定", pt: "Configurações", zh: "设置", es: "Configuración", tw: "設定", uk: "Параметри", fr: "Paramètres", de: "Einstellungen", tr: "Ayarlar", ar: "إعدادات", pl: "Ustawienia"),
    };
    let lr = (r.0, r.3 - 18, r.2, r.3);
    set_bk_transparent(hdc);
    SetTextColor(hdc, color(INK));
    draw_text(hdc, &lr, &txt.to_string(), DT_CENTER | DT_BOTTOM | DT_SINGLELINE, 0);
}

// ---- small GDI helpers shared by both panes ----

fn color(rgb: u32) -> COLORREF {
    // 0x00RRGGBB -> COLORREF 0x00BBGGRR
    ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | (rgb >> 16 & 0xFF)
}

unsafe fn fill(hdc: HDC, r: &RECT, rgb: u32) {
    let b = CreateSolidBrush(color(rgb));
    FillRect(hdc, r, b);
    DeleteObject(b);
}

unsafe fn text_font(hdc: HDC, h: i32, weight: i32, prev: &mut HFONT) -> HFONT {
    let f = CreateFontW(-h, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32, CLEARTYPE_QUALITY as u32, DEFAULT_PITCH as u32, null());
    *prev = SelectObject(hdc, f);
    f
}

unsafe fn draw_text(hdc: HDC, r: &(i32, i32, i32, i32), s: &str, flags: u32, _pad: i32) {
    let mut w: Vec<u16> = s.encode_utf16().collect();
    w.push(0);
    let mut rect = RECT { left: r.0, top: r.1, right: r.2, bottom: r.3 };
    DrawTextW(hdc, w.as_ptr(), -1, &mut rect, flags | DT_NOPREFIX);
}

unsafe fn set_bk_transparent(hdc: HDC) {
    SetBkMode(hdc, TRANSPARENT as i32);
}
