//! Stand-in DefView hit-surface region and self-healing layered-attribute cache for live web wallpapers.

use crate::*;
use std::cell::RefCell;
use windows_sys::Win32::UI::WindowsAndMessaging::GetLayeredWindowAttributes;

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

unsafe fn layered_alpha_is_one(view: HWND) -> bool {
    let ex = GetWindowLongW(view, GWL_EXSTYLE) as u32;
    if ex & WS_EX_LAYERED == 0 { return false; }
    let (mut alpha, mut flags) = (0u8, 0u32);
    GetLayeredWindowAttributes(view, ptr::null_mut(), &mut alpha, &mut flags) != 0 && (flags & LWA_ALPHA) != 0 && alpha == 1
}

/// A web wallpaper can consume right clicks when hiding the desktop list exposes WorkerW.
/// Use our otherwise empty DefView as a nearly transparent hit surface, like the live icon list.
/// Only cover wallpaper monitors, leaving smaller interactive widgets and uncovered screens alone.
pub(super) unsafe fn wallpaper_input(h: HWND, list: HWND, screens: &[RECT], widgets: &[RECT]) {
    use windows_sys::Win32::Graphics::Gdi::{DeleteObject, SetWindowRgn};
    let view = FindWindowExW(h, ptr::null_mut(), w("SHELLDLL_DefView").as_ptr(), ptr::null());
    if view.is_null() { return; }
    if screens.is_empty() || GetWindowLongW(list, GWL_STYLE) as u32 & WS_VISIBLE != 0 {
        WALL_INPUT_CACHE.with_borrow_mut(|c| *c = None);
        if IsWindowVisible(view) != 0 { ShowWindow(view, SW_HIDE); }
        return;
    }
    let mut rc = RECT::default();
    GetClientRect(h, &mut rc);
    let key = WallInputKey {
        view: view as isize,
        cw: rc.right,
        ch: rc.bottom,
        screens: screens.iter().map(rect_key).collect(),
        widgets: widgets.iter().map(rect_key).collect(),
    };
    let visible = IsWindowVisible(view) != 0;
    let style_ok = layered_alpha_is_one(view);
    if !WALL_INPUT_CACHE.with_borrow(|c| wall_input_changed(c, &key, visible, style_ok)) { return; }
    let region = wallpaper_region(screens, widgets);
    if region.is_null() { return; }
    if SetWindowRgn(view, region, 0) == 0 { DeleteObject(region); return; }
    let ex = GetWindowLongW(view, GWL_EXSTYLE) as u32;
    if ex & WS_EX_LAYERED == 0 {
        SetWindowLongW(view, GWL_EXSTYLE, (ex | WS_EX_LAYERED) as i32);
    }
    if SetLayeredWindowAttributes(view, 0, 1, LWA_ALPHA) != 0 {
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
