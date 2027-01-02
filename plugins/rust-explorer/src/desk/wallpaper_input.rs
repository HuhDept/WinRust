//! `SHELLDLL_DefView` ULW hit-surface cache for live web wallpapers when desktop icons are hidden.
//! Always uses `UpdateLayeredWindow` (never `SetLayeredWindowAttributes`) so `SHELLDLL_DefView` never
//! mixes the two Win32 layered-window modes across icon-visibility toggles.

use crate::*;
use super::wallpaper_we::defview_hwnd;
use std::cell::RefCell;
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetLayeredWindowAttributes, ULW_ALPHA, UpdateLayeredWindow};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct WallInputKey {
    pub(super) view: isize,
    pub(super) cw: i32,
    pub(super) ch: i32,
    pub(super) screens: Vec<[i32; 4]>,
    pub(super) widgets: Vec<[i32; 4]>,
}

thread_local! {
    static WALL_INPUT_CACHE: RefCell<Option<WallInputKey>> = const { RefCell::new(None) };
}

fn rect_key(r: &RECT) -> [i32; 4] { [r.left, r.top, r.right, r.bottom] }

pub(super) fn wall_input_changed(cache: &Option<WallInputKey>, next: &WallInputKey, visible: bool, style_ok: bool) -> bool {
    !visible || !style_ok || cache.as_ref() != Some(next)
}

/// Fills a 32-bit top-down premultiplied ARGB buffer: `alpha = 1` (hit-testable, visually invisible) on
/// `screens`, then `alpha = 0` (click-through) on `widgets` and uncovered areas.
pub(super) fn fill_input_alpha(buf: &mut [u32], cw: i32, ch: i32, screens: &[RECT], widgets: &[RECT]) {
    if cw <= 0 || ch <= 0 || buf.len() < (cw as usize) * (ch as usize) { return; }
    buf[..(cw as usize) * (ch as usize)].fill(0);
    let paint = |buf: &mut [u32], rects: &[RECT], px: u32| {
        for r in rects {
            let (x0, x1) = (r.left.clamp(0, cw), r.right.clamp(0, cw));
            let (y0, y1) = (r.top.clamp(0, ch), r.bottom.clamp(0, ch));
            if x1 <= x0 || y1 <= y0 { continue; }
            for y in y0..y1 {
                let row = (y * cw) as usize;
                buf[row + x0 as usize..row + x1 as usize].fill(px);
            }
        }
    };
    paint(buf, screens, 0x0100_0000);
    paint(buf, widgets, 0);
}

unsafe fn is_ulw_layered(view: HWND) -> bool {
    let ex = GetWindowLongW(view, GWL_EXSTYLE) as u32;
    (ex & WS_EX_LAYERED) != 0
        && GetLayeredWindowAttributes(view, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) == 0
}

unsafe fn upload_input_ulw(view: HWND, cw: i32, ch: i32, screens: &[RECT], widgets: &[RECT]) -> bool {
    if cw <= 0 || ch <= 0 { return false; }
    let ex = GetWindowLongW(view, GWL_EXSTYLE) as u32;
    let has_lwa = (ex & WS_EX_LAYERED) != 0
        && GetLayeredWindowAttributes(view, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) != 0;
    if has_lwa {
        SetWindowLongW(view, GWL_EXSTYLE, (ex & !WS_EX_LAYERED) as i32);
    }
    if has_lwa || (ex & WS_EX_LAYERED) == 0 {
        SetWindowLongW(view, GWL_EXSTYLE, (ex | WS_EX_LAYERED) as i32);
    }
    let scr = GetDC(ptr::null_mut());
    let dc = CreateCompatibleDC(scr);
    let mut bits: *mut core::ffi::c_void = ptr::null_mut();
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: cw,
        biHeight: -ch,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..std::mem::zeroed()
    };
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    let mut ok = false;
    if !bmp.is_null() && !bits.is_null() {
        let slice = std::slice::from_raw_parts_mut(bits as *mut u32, (cw as usize) * (ch as usize));
        fill_input_alpha(slice, cw, ch, screens, widgets);
        let old = SelectObject(dc, bmp as _);
        let dst = POINT { x: 0, y: 0 };
        let sz = windows_sys::Win32::Foundation::SIZE { cx: cw, cy: ch };
        let src = POINT { x: 0, y: 0 };
        let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        ok = UpdateLayeredWindow(view, ptr::null_mut(), &dst, &sz, dc, &src, 0, &bf, ULW_ALPHA) != 0;
        SelectObject(dc, old);
        DeleteObject(bmp as _);
    } else if !bmp.is_null() {
        DeleteObject(bmp as _);
    }
    DeleteDC(dc);
    ReleaseDC(ptr::null_mut(), scr);
    ok
}

unsafe fn view_matches_host_rect(view: HWND, host: HWND, cw: i32, ch: i32) -> bool {
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    let mut wr = RECT::default();
    if GetWindowRect(view, &mut wr) == 0 { return false; }
    let (mut tl, mut br) = (POINT { x: wr.left, y: wr.top }, POINT { x: wr.right, y: wr.bottom });
    ScreenToClient(host, &mut tl);
    ScreenToClient(host, &mut br);
    tl.x == 0 && tl.y == 0 && br.x == cw && br.y == ch
}

/// A web wallpaper can consume right-clicks when hiding the desktop list exposes `WorkerW`.
/// Reuse `SHELLDLL_DefView` as a ULW alpha-1 hit surface over web-wallpaper monitors only, leaving
/// DX11/video scenes, smaller interactive widgets, and uncovered monitors directly clickable.
pub(super) unsafe fn wallpaper_input(h: HWND, list: HWND, screens: &[RECT], widgets: &[RECT]) {
    let mut view = defview_hwnd();
    if view.is_null() || IsWindow(view) == 0 {
        view = FindWindowExW(h, ptr::null_mut(), w("SHELLDLL_DefView").as_ptr(), ptr::null());
    }
    if view.is_null() { return; }
    let list_visible = !list.is_null() && (GetWindowLongW(list, GWL_STYLE) as u32 & WS_VISIBLE) != 0;
    if list_visible {
        WALL_INPUT_CACHE.with_borrow_mut(|c| *c = None);
        return;
    }
    if screens.is_empty() {
        WALL_INPUT_CACHE.with_borrow_mut(|c| *c = None);
        if IsWindowVisible(view) != 0 { ShowWindow(view, SW_HIDE); }
        return;
    }
    let host = GetParent(view);
    let host = if !host.is_null() { host } else { h };
    let mut rc = RECT::default();
    GetClientRect(host, &mut rc);
    let key = WallInputKey {
        view: view as isize,
        cw: rc.right,
        ch: rc.bottom,
        screens: screens.iter().map(rect_key).collect(),
        widgets: widgets.iter().map(rect_key).collect(),
    };
    let visible = (GetWindowLongW(view, GWL_STYLE) as u32 & WS_VISIBLE) != 0;
    let style_ok = is_ulw_layered(view);
    let rect_ok = view_matches_host_rect(view, host, rc.right, rc.bottom);
    if !WALL_INPUT_CACHE.with_borrow(|c| wall_input_changed(c, &key, visible, style_ok && rect_ok)) { return; }
    if upload_input_ulw(view, rc.right, rc.bottom, screens, widgets) {
        SetWindowPos(view, HWND_TOP, 0, 0, rc.right, rc.bottom, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOREDRAW);
        WALL_INPUT_CACHE.with_borrow_mut(|c| *c = Some(key));
    }
}

pub(super) unsafe fn wallpaper_region(screens: &[RECT], widgets: &[RECT]) -> windows_sys::Win32::Graphics::Gdi::HRGN {
    use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRectRgnIndirect, DeleteObject, RGN_DIFF, RGN_OR};
    let region = CreateRectRgn(0, 0, 0, 0);
    if region.is_null() { return ptr::null_mut(); }
    for (rects, op) in [(screens, RGN_OR), (widgets, RGN_DIFF)] {
        for r in rects {
            let part = CreateRectRgnIndirect(r);
            if part.is_null() { DeleteObject(region); return ptr::null_mut(); }
            let ok = CombineRgn(region, region, part, op);
            DeleteObject(part);
            if ok == 0 { DeleteObject(region); return ptr::null_mut(); }
        }
    }
    region
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wallpaper_input_cache_skips_unchanged_geometry_and_heals_style_drift() {
        let key = WallInputKey { view: 42, cw: 1920, ch: 1080, screens: vec![[0, 0, 1920, 1080]], widgets: vec![] };
        assert!(wall_input_changed(&None, &key, true, true));
        let cached = Some(key.clone());
        assert!(!wall_input_changed(&cached, &key, true, true));
        assert!(wall_input_changed(&cached, &key, false, true));
        assert!(wall_input_changed(&cached, &key, true, false));
        let moved = WallInputKey { widgets: vec![[10, 10, 100, 100]], ..key };
        assert!(wall_input_changed(&cached, &moved, true, true));
    }

    #[test]
    fn fill_input_alpha_marks_screens_hit_testable_and_carves_widget_cutouts() {
        let mut buf = vec![0xFFFF_FFFFu32; 20 * 10];
        let screens = [RECT { left: 2, top: 1, right: 18, bottom: 9 }];
        let widgets = [RECT { left: 5, top: 3, right: 10, bottom: 7 }];
        fill_input_alpha(&mut buf, 20, 10, &screens, &widgets);
        assert_eq!(buf[0], 0); // outside screen
        assert_eq!(buf[2 * 20 + 3], 0x0100_0000); // inside screen, outside widget
        assert_eq!(buf[4 * 20 + 6], 0); // inside widget cutout
        assert_eq!(buf[8 * 20 + 17], 0x0100_0000); // inside screen bottom-right
    }

    #[test]
    fn upload_input_ulw_never_sets_lwa_and_recovers_from_prior_lwa() {
        unsafe {
            let inst = GetModuleHandleW(ptr::null());
            let host = CreateWindowExW(WS_EX_TOOLWINDOW, w("STATIC").as_ptr(), ptr::null(), WS_POPUP, -32000, -32000, 64, 64, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let view = CreateWindowExW(WS_EX_LAYERED, w("STATIC").as_ptr(), ptr::null(), WS_CHILD, 0, 0, 64, 64, host, ptr::null_mut(), inst, ptr::null());
            assert!(!view.is_null());
            assert_ne!(SetLayeredWindowAttributes(view, 0, 1, LWA_ALPHA), 0);
            assert!(!is_ulw_layered(view));
            let screens = [RECT { left: 0, top: 0, right: 64, bottom: 64 }];
            assert!(upload_input_ulw(view, 64, 64, &screens, &[]));
            assert!(is_ulw_layered(view), "SHELLDLL_DefView must stay in pure ULW mode without LWA");
            DestroyWindow(host);
        }
    }

    #[test]
    fn wallpaper_input_self_heals_displaced_defview_while_icons_are_hidden() {
        unsafe {
            let inst = GetModuleHandleW(ptr::null());
            let dv_cls = w("SHELLDLL_DefView");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: inst, lpszClassName: dv_cls.as_ptr(), ..std::mem::zeroed() });
            let host = CreateWindowExW(WS_EX_TOOLWINDOW, w("STATIC").as_ptr(), ptr::null(), WS_POPUP, -32000, -32000, 200, 120, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let view = CreateWindowExW(0, dv_cls.as_ptr(), ptr::null(), WS_CHILD, 0, 0, 200, 120, host, ptr::null_mut(), inst, ptr::null());
            let list = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), WS_CHILD, 0, 0, 200, 120, view, ptr::null_mut(), inst, ptr::null());
            assert!(!host.is_null() && !view.is_null() && !list.is_null());

            WALL_INPUT_CACHE.with_borrow_mut(|c| *c = None);
            super::super::wallpaper_we::set_defview_hwnd(view);
            let screens = [RECT { left: 0, top: 0, right: 200, bottom: 120 }];

            wallpaper_input(host, list, &screens, &[]);
            assert!(view_matches_host_rect(view, host, 200, 120));
            assert!(is_ulw_layered(view));

            // Simulate place_list displacing SHELLDLL_DefView by a top-bar work-area inset while icons are hidden.
            MoveWindow(view, 0, 32, 200, 88, 0);
            assert!(!view_matches_host_rect(view, host, 200, 120));

            // Even with identical screens/widgets and cached WallInputKey, wallpaper_input must heal the rect.
            wallpaper_input(host, list, &screens, &[]);
            assert!(view_matches_host_rect(view, host, 200, 120), "displaced SHELLDLL_DefView must heal back to (0, 0, host_w, host_h)");

            WALL_INPUT_CACHE.with_borrow_mut(|c| *c = None);
            super::super::wallpaper_we::set_defview_hwnd(ptr::null_mut());
            DestroyWindow(host);
        }
    }
}
