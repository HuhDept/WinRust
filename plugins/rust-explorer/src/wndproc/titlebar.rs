//! Borderless Windows 11 merged title bar handling for the main `RustExplorer` window:
//! removes the redundant standard caption row via `WM_NCCALCSIZE`, preserves native drag/Snap/resize
//! hit-testing via `WM_NCHITTEST`, repaints caption buttons on activation, and keeps a 1 px reveal
//! edge when maximized on a monitor with an auto-hide taskbar.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

pub(crate) unsafe fn message(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match m {
        WM_NCCALCSIZE if wp != 0 => Some(on_nccalcsize(h, wp, lp)),
        WM_NCACTIVATE => Some(on_ncactivate(h, wp, lp)),
        WM_NCHITTEST => Some(on_nchittest(h, wp, lp)),
        _ => None,
    }
}

unsafe fn on_nccalcsize(h: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let style = GetWindowLongW(h, GWL_STYLE) as u32;
    if style & WS_CAPTION != 0 {
        let ncc = &mut *(lp as *mut NCCALCSIZE_PARAMS);
        let r = &mut ncc.rgrc[0];
        let dpi = GetDpiForWindow(h).max(96);
        let pad = windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        let fx = windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi(SM_CXFRAME, dpi) + pad;
        let fy = windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi(SM_CYFRAME, dpi) + pad;
        inset_client_rect(r, fx, fy, IsZoomed(h) != 0);
        if IsZoomed(h) != 0 {
            adjust_maximized_autohide_taskbar(h, r);
        }
        return 0;
    }
    DefWindowProcW(h, WM_NCCALCSIZE, wp, lp)
}

unsafe fn on_ncactivate(h: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let chrome = ST.with_borrow(|st| st.tab);
    if !chrome.is_null() { InvalidateRect(chrome, ptr::null(), 0); }
    if IsIconic(h) != 0 { DefWindowProcW(h, WM_NCACTIVATE, wp, lp) } else { DefWindowProcW(h, WM_NCACTIVATE, wp, -1) }
}

unsafe fn on_nchittest(h: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let res = DefWindowProcW(h, WM_NCHITTEST, wp, lp);
    if res != HTCLIENT as isize { return res; }
    let mut pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
    ScreenToClient(h, &mut pt);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    client_top_hit(pt.x, pt.y, cr.right, IsZoomed(h) != 0, ui::sc(4).max(4), ui::sc(ui::TAB_BAR_H)) as isize
}

fn inset_client_rect(r: &mut RECT, fx: i32, fy: i32, zoomed: bool) {
    r.left += fx;
    r.right -= fx;
    r.bottom -= fy;
    if zoomed { r.top += fy; }
}

fn client_top_hit(x: i32, y: i32, width: i32, zoomed: bool, border: i32, tab_bar_h: i32) -> u32 {
    if !zoomed && y < border {
        if x < border * 2 { return HTTOPLEFT; }
        if x >= width - border * 2 { return HTTOPRIGHT; }
        return HTTOP;
    }
    if y < tab_bar_h { return HTCAPTION; }
    HTCLIENT
}

/// When a borderless `WM_NCCALCSIZE` window is maximized, leave a 1 px gap along any monitor edge
/// carrying an auto-hide Windows taskbar so moving the pointer to that edge still reveals it.
unsafe fn adjust_maximized_autohide_taskbar(h: HWND, r: &mut RECT) {
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITORINFO, MONITOR_DEFAULTTONEAREST, MonitorFromWindow,
    };
    use windows_sys::Win32::UI::Shell::{
        ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, ABM_GETSTATE,
        ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
    };
    let mut abd: APPBARDATA = std::mem::zeroed();
    abd.cbSize = size_of::<APPBARDATA>() as u32;
    if (SHAppBarMessage(ABM_GETSTATE, &mut abd) & (ABS_AUTOHIDE as usize)) == 0 {
        return;
    }
    let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(mon, &mut mi) == 0 { return; }
    for edge in [ABE_BOTTOM, ABE_TOP, ABE_LEFT, ABE_RIGHT] {
        let mut bar: APPBARDATA = std::mem::zeroed();
        bar.cbSize = size_of::<APPBARDATA>() as u32;
        bar.uEdge = edge;
        bar.rc = mi.rcMonitor;
        if SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut bar) != 0 {
            apply_autohide_edge(r, edge);
            break;
        }
    }
}

fn apply_autohide_edge(r: &mut RECT, edge: u32) {
    use windows_sys::Win32::UI::Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP};
    match edge {
        ABE_BOTTOM => r.bottom -= 1,
        ABE_TOP => r.top += 1,
        ABE_LEFT => r.left += 1,
        ABE_RIGHT => r.right -= 1,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP};

    #[test]
    fn nccalcsize_keeps_top_edge_when_restored_and_insets_all_edges_when_maximized() {
        let mut normal = RECT { left: 100, top: 50, right: 1100, bottom: 710 };
        inset_client_rect(&mut normal, 8, 8, false);
        assert_eq!((normal.left, normal.top, normal.right, normal.bottom), (108, 50, 1092, 702));

        let mut max = RECT { left: -8, top: -8, right: 1928, bottom: 1048 };
        inset_client_rect(&mut max, 8, 8, true);
        assert_eq!((max.left, max.top, max.right, max.bottom), (0, 0, 1920, 1040));
    }

    #[test]
    fn autohide_taskbar_leaves_one_pixel_gap_on_matching_edge() {
        let base = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let (mut b, mut t, mut l, mut r) = (base, base, base, base);
        apply_autohide_edge(&mut b, ABE_BOTTOM);
        apply_autohide_edge(&mut t, ABE_TOP);
        apply_autohide_edge(&mut l, ABE_LEFT);
        apply_autohide_edge(&mut r, ABE_RIGHT);
        assert_eq!(b.bottom, 1079);
        assert_eq!(t.top, 1);
        assert_eq!(l.left, 1);
        assert_eq!(r.right, 1919);
    }

    #[test]
    fn client_top_hit_distinguishes_resize_corners_top_edge_caption_and_body() {
        assert_eq!(client_top_hit(3, 1, 1000, false, 4, 36), HTTOPLEFT);
        assert_eq!(client_top_hit(995, 2, 1000, false, 4, 36), HTTOPRIGHT);
        assert_eq!(client_top_hit(500, 2, 1000, false, 4, 36), HTTOP);
        assert_eq!(client_top_hit(500, 20, 1000, false, 4, 36), HTCAPTION);
        assert_eq!(client_top_hit(500, 2, 1000, true, 4, 36), HTCAPTION);
        assert_eq!(client_top_hit(500, 36, 1000, false, 4, 36), HTCLIENT);
    }
}
