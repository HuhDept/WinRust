//! The same non-client buttons and resize handling as Settings.
use super::*;
use tok::{nav, space, surface};
use winrust_common::ui::chrome;
use winapi::shared::windef::HWND;

thread_local! { static DPI: Cell<i32> = const { Cell::new(96) }; }

pub(super) fn toggle(dpi: i32) -> R {
    let p = |n: i32| n * dpi / 96;
    R::new(p(space::CONTROL), p(space::COMPACT), p(space::CONTROL + nav::ICON_SLOT), p(space::COMPACT + nav::ITEM_H))
}

fn hit(x: i32, y: i32, width: i32, zoomed: bool) -> u32 {
    let dpi = DPI.get();
    if let Some(edge) = chrome::edge(dpi, x, y, width, zoomed) { return edge; }
    if y < toggle(dpi).b && !toggle(dpi).contains(x, y) { HTCAPTION as u32 } else { HTCLIENT as u32 }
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

pub(crate) fn caption(g: &G, lay: &Lay, zoomed: bool, hwnd: HWND) {
    let (hot, held) = chrome::button_state(hwnd.cast());
    let th = g.th;
    // Keep the caption on one side of the divider, even in compact navigation.
    let title = if lay.nav.w() == g.dp(tok::SIDE) {
        R::new(lay.nav_toggle.r, lay.nav_toggle.t, lay.nav.r - g.dp(space::CONTROL), lay.nav_toggle.b)
    } else {
        R::new(lay.band.l + g.dp(space::PAGE), lay.nav_toggle.t, chrome::title_right(lay.client.r, g.dpi()), lay.nav_toggle.b)
    };
    g.text(title, title_text(), Font::AppTitle, th.text);
    for (code, rc) in chrome::buttons(lay.client.r, g.dpi()) {
        let r = R::new(rc.left, rc.top, rc.right, rc.bottom);
        let mut ink = th.text;
        if hot == code {
            let k = if held == code { surface::CAPTION_PRESSED } else { 1.0 };
            let bg = if code == HTCLOSE as u32 {
                ink = Rgb::from_color(surface::ON_CLOSE);
                th.bg.lerp(Rgb::from_color(surface::CLOSE_HOVER), k)
            } else {
                th.bg.lerp(th.text, surface::CAPTION_HOVER * k)
            };
            g.fill(r, bg);
            ink = ink.readable_on(bg);
        }
        g.text_center(r, chrome::glyph(code, zoomed), Font::CaptionIcon, ink);
    }
}

pub(crate) fn title_text() -> &'static str {
    t!("Диспетчер задач", "Task Manager", ar: "إدارة المهام", ja: "タスク マネージャー", pt: "Gerenciador de Tarefas", zh: "任务管理器", es: "Administrador de tareas", de: "Task-Manager", fr: "Gestionnaire des tâches", tr: "Görev Yöneticisi", tw: "工作管理員", uk: "Диспетчер завдань", pl: "Menedżer zadań")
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
                let r = toggle(dpi);
                assert_eq!(hit(r.l, r.t, width, zoomed), HTCLIENT as u32);
                assert_eq!(hit(r.r, r.t, width, zoomed), HTCAPTION as u32);
                assert_eq!(hit(width / 2, r.b, width, zoomed), HTCLIENT as u32);
            }
        }
    }
}
