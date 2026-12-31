//! The same non-client buttons and resize handling as Settings.
use super::*;
use tok::{diameter, nav, surface};
use winrust_common::ui::chrome;
use winapi::shared::windef::HWND;

thread_local! { static DPI: Cell<i32> = const { Cell::new(96) }; }

/// Кнопка-гамбургер живёт в верхней части панели навигации под капшеном: центр (31, 71), зона 36×36 (y52–88).
pub(super) fn toggle(dpi: i32) -> R {
    let p = |n: i32| n * dpi / 96;
    R::new(p(6), p(55), p(6 + nav::ICON_SLOT), p(55 + nav::ICON_SLOT))
}

fn hit(x: i32, y: i32, width: i32, zoomed: bool) -> u32 {
    let dpi = DPI.get();
    if let Some(edge) = chrome::edge(dpi, x, y, width, zoomed) { return edge; }
    // Капшен — верхние 48 DIP по всей ширине окна; ниже начинается клиентская область (гамбургер, поиск, навигация).
    if y < 48 * dpi / 96 { HTCAPTION as u32 } else { HTCLIENT as u32 }
}

pub(crate) unsafe fn message(hwnd: HWND, msg: u32, w: usize, l: isize) -> Option<isize> {
    unsafe { chrome::message(hwnd.cast(), msg, w, l, (860, 560), hit) }
}

/// NWG creates the window with a native caption. Recalculate after subclassing
/// and preserve the requested client height across restarts.
pub(crate) fn attach(hwnd: HWND, scale: f64) {
    DPI.set((scale * 96.0).round() as i32);
    unsafe {
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        let mut before = std::mem::zeroed();
        let mut after = std::mem::zeroed();
        let mut outer = std::mem::zeroed();
        GetClientRect(hwnd, &mut before);
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, flags | SWP_NOSIZE | SWP_FRAMECHANGED);
        GetClientRect(hwnd, &mut after);
        if after.bottom > before.bottom && GetWindowRect(hwnd, &mut outer) != 0 {
            let h = outer.bottom - outer.top - (after.bottom - before.bottom);
            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, outer.right - outer.left, h, flags);
        }
    }
}

/// Поиск в капшене: постоянное поле 353×32, заливка `#2D2D2D`, радиус 4, без рамки и подчёркивания
/// (спецификация §2.3). Слева значок лупы 12–13 px, подставка 14 Regular `#CFCFCF` с x+46; при открытом
/// вводе поверх поля лежит настоящее поле EDIT, а справа появляется крестик очистки.
fn draw_search(g: &G, ui: &Ui, r: R) {
    let th = g.th;
    let dark = th.dark && !th.contrast;
    let hovered = ui.hit == Hit::Search && !ui.search_open;
    let fill = if hovered { th.field.lerp(th.text, 0.04) } else { th.field };
    g.round(r, g.dp(diameter::SMALL_BUTTON), fill, None);
    let icon_ink = if dark { Rgb(0xB7, 0xB7, 0xB7) } else { th.dim };
    g.glyph(R::new(r.l + g.px(10.0), r.t, r.l + g.px(32.0), r.b), '\u{E721}', icon_ink, true);
    if ui.search_open {
        let close = R::new(r.r - g.px(32.0), r.t + g.px(2.0), r.r - g.px(2.0), r.b - g.px(2.0));
        if ui.hit == Hit::CloseSearch {
            g.round(close, g.dp(diameter::SMALL_BUTTON), fill.lerp(th.text, 0.07), None);
        }
        g.glyph(close, '\u{E711}', th.dim, true);
    } else {
        let ink = if dark { WIN11_PLACEHOLDER } else { th.dim };
        g.text(R::new(r.l + g.px(46.0), r.t, r.r - g.px(12.0), r.b), search_placeholder(), Font::Ui, ink);
    }
}

pub(crate) fn caption(g: &G, ui: &Ui, lay: &Lay, zoomed: bool, hwnd: HWND, icon: isize) {
    let (hot, held) = chrome::button_state(hwnd.cast());
    let th = g.th;
    let cap_h = g.px(crate::draw::CAPTION_H);
    // Капшен занимает всю ширину окна (фон `#202020`, как у панели навигации).
    g.fill(R::new(0, 0, lay.client.r, cap_h), th.sidebar);
    // Значок приложения 16×16 в x22..38 и заголовок «Task Manager» 12 Regular с x64 (спецификация §2.2).
    if icon != 0 {
        g.icon(icon, g.dp(16), g.dp(16), g.dp(16));
    }
    let cap_btns = chrome::buttons(lay.client.r, g.dpi());
    let title_r = if lay.search.w() > 0 {
        lay.search.l - g.dp(8)
    } else {
        cap_btns.iter().map(|(_, r)| r.left).min().unwrap_or(lay.client.r) - g.dp(8)
    };
    let title_ink = if th.dark && !th.contrast { Rgb(0xB4, 0xB4, 0xB4) } else { th.dim };
    // В свёрнутой панели (60 DIP) заголовок не заходит на её колонку.
    let title_x = if lay.nav.r <= g.dp(120) { g.dp(56).max(lay.nav.r + g.dp(8)) } else { g.dp(56) };
    g.text(R::new(title_x, 0, title_r, cap_h), title_text(), Font::AppTitle, title_ink);
    if lay.search.w() > 0 {
        draw_search(g, ui, lay.search);
    }
    for (code, rc) in cap_btns {
        let r = R::new(rc.left, rc.top, rc.right, rc.bottom);
        let mut ink = th.text;
        if hot == code {
            let k = if held == code { surface::CAPTION_PRESSED } else { 1.0 };
            let bg = if code == HTCLOSE as u32 {
                ink = Rgb::from_color(surface::ON_CLOSE);
                th.sidebar.lerp(Rgb::from_color(surface::CLOSE_HOVER), k)
            } else {
                th.sidebar.lerp(th.text, 0.07 * k)
            };
            g.fill(r, bg);
            ink = ink.readable_on(bg);
        }
        g.text_center(r, chrome::glyph(code, zoomed), Font::CaptionIcon, ink);
    }
}

pub(crate) fn title_text() -> &'static str {
    tr!("rtaskmgr.task_manager")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_window_keeps_its_client_size_and_reports_the_new_caption() {
        use std::ptr::{null, null_mut};
        unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
            unsafe {
                if GetWindowLongPtrW(h, GWLP_USERDATA) != 0 {
                    if let Some(result) = message(h, m, w, l) { return result; }
                }
                DefWindowProcW(h, m, w, l)
            }
        }
        unsafe {
            let name = wide("rtaskmgr-frame-test");
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(proc);
            wc.lpszClassName = name.as_ptr();
            assert_ne!(RegisterClassW(&wc), 0);
            let hwnd = CreateWindowExW(0, name.as_ptr(), null(), WS_OVERLAPPEDWINDOW,
                0, 0, 2400, 1600, null_mut(), null_mut(), null_mut(), null_mut());
            assert!(!hwnd.is_null());
            let size = || {
                let mut r = std::mem::zeroed();
                GetClientRect(hwnd, &mut r);
                (r.right, r.bottom)
            };
            let before = size();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 1);
            attach(hwnd, 1.0);
            assert_eq!(size(), before);
            let mut p = winapi::shared::windef::POINT { x: before.0 - 20, y: 16 };
            ClientToScreen(hwnd, &mut p);
            let code = SendMessageW(hwnd, WM_NCHITTEST, 0, ((p.y << 16) | (p.x & 0xffff)) as isize);
            assert_eq!(code, HTCLOSE);
            DestroyWindow(hwnd);
            UnregisterClassW(name.as_ptr(), null_mut());
        }
    }

    #[test]
    fn caption_keeps_dragging_separate_from_client_controls() {
        for dpi in [96, 120, 132, 144, 168, 192] {
            DPI.set(dpi);
            let width = 1200 * dpi / 96;
            for zoomed in [true, false] {
                for (code, r) in chrome::buttons(width, dpi) {
                    assert_eq!(hit((r.left + r.right) / 2, r.bottom / 2, width, zoomed), code);
                }
                // Гамбургер лежит ниже капшена (y52–88): его углы — клиентская область, а верхние 48 DIP — капшен.
                let r = toggle(dpi);
                assert_eq!(hit(r.l, r.t, width, zoomed), HTCLIENT as u32);
                assert_eq!(hit(r.r - 1, r.b - 1, width, zoomed), HTCLIENT as u32);
                let cap = 48 * dpi / 96;
                assert_eq!(hit(r.l, cap - 1, width, zoomed), HTCAPTION as u32);
                assert_eq!(hit(r.r, cap, width, zoomed), HTCLIENT as u32);
                assert_eq!(hit(width / 2, cap - 1, width, zoomed), HTCAPTION as u32);
            }
        }
    }
}
