//! Zero-snapback horizontal scrollbar thumb dragging for `SysListView32` Details view.
//!
//! Windows' legacy `user32!SBTrackLoop` snaps the horizontal thumb back to its drag-start
//! position whenever the pointer drifts slightly above or below the scrollbar strip (including
//! hitting the bottom-right edge of the monitor or moving over the list/sidebar), causing rapid
//! left-right jumping ("ping-pong") during normal drags. Intercepting thumb presses on
//! `WM_NCLBUTTONDOWN(HTHSCROLL)` and tracking purely by signed 32-bit screen X eliminates
//! snap-back and coordinate wrap-around while keeping arrow clicks and track paging native.
#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use windows_sys::Win32::UI::{
    Controls::LVM_SCROLL,
    Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, VK_LBUTTON, VK_RBUTTON},
    WindowsAndMessaging::{
        GetCursorPos, GetScrollBarInfo, GetScrollInfo, GetSystemMetrics, HTHSCROLL, OBJID_HSCROLL,
        SB_HORZ, SCROLLBARINFO, SCROLLINFO, SIF_ALL, SIF_POS, SM_SWAPBUTTON,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HScrollDrag {
    hwnd: isize,
    grab: i32,
    track_left: i32,
    track_len: i32,
    thumb_len: i32,
    min_pos: i32,
    max_scroll: i32,
}

thread_local! {
    static HSCROLL_DRAG: Cell<Option<HScrollDrag>> = const { Cell::new(None) };
}

impl HScrollDrag {
    /// Checks whether a screen-X click lands inside the horizontal scrollbar thumb and builds
    /// the drag state. Returns `None` for arrow buttons, track page regions, or non-scrollable bars.
    pub(crate) fn hit_thumb(
        hwnd: isize,
        screen_x: i32,
        thumb_left: i32,
        thumb_right: i32,
        track_left: i32,
        track_right: i32,
        min_pos: i32,
        max_scroll: i32,
    ) -> Option<Self> {
        let track_len = track_right - track_left;
        let thumb_len = thumb_right - thumb_left;
        if max_scroll <= 0 || track_len <= 0 || thumb_len <= 0 || track_len <= thumb_len {
            return None;
        }
        if screen_x < thumb_left || screen_x >= thumb_right {
            return None;
        }
        Some(Self {
            hwnd,
            grab: screen_x - thumb_left,
            track_left,
            track_len,
            thumb_len,
            min_pos,
            max_scroll,
        })
    }

    /// Maps any signed 32-bit screen X coordinate (ignoring Y completely) to the clamped scroll
    /// position in `[min_pos, min_pos + max_scroll]`. Never snaps back and never wraps around.
    pub(crate) fn target_pos(&self, screen_x: i32) -> i32 {
        let travel = i64::from((self.track_len - self.thumb_len).max(1));
        let offset = i64::from(screen_x) - i64::from(self.grab) - i64::from(self.track_left);
        let delta = ((offset * i64::from(self.max_scroll) + travel / 2).div_euclid(travel))
            .clamp(0, i64::from(self.max_scroll)) as i32;
        self.min_pos.saturating_add(delta)
    }
}

/// Returns the current horizontal scroll offset in pixels (`SB_HORZ`).
pub(crate) unsafe fn scroll_pos_x(h: HWND) -> i32 {
    let mut si: SCROLLINFO = std::mem::zeroed();
    si.cbSize = size_of::<SCROLLINFO>() as u32;
    si.fMask = SIF_POS;
    if GetScrollInfo(h, SB_HORZ, &mut si) != 0 { si.nPos } else { 0 }
}

/// True while any browser list is actively dragging its horizontal scrollbar thumb.
pub(crate) fn active() -> bool {
    HSCROLL_DRAG.get().is_some()
}

/// True while `h` is actively dragging its horizontal scrollbar thumb.
pub(crate) fn active_for(h: HWND) -> bool {
    HSCROLL_DRAG.get().is_some_and(|d| d.hwnd == h as isize)
}

/// Intercepts `WM_NCLBUTTONDOWN` on `HTHSCROLL` when the pointer hits the thumb.
/// Returns `true` when consumed (caller must return `0`).
pub(crate) unsafe fn on_nc_lbutton_down(h: HWND, wp: WPARAM, lp: LPARAM) -> bool {
    if wp != HTHSCROLL as usize || !custom_rows(h) {
        return false;
    }
    let mut sbi: SCROLLBARINFO = std::mem::zeroed();
    sbi.cbSize = size_of::<SCROLLBARINFO>() as u32;
    if GetScrollBarInfo(h, OBJID_HSCROLL, &mut sbi) == 0 {
        return false;
    }
    let mut si: SCROLLINFO = std::mem::zeroed();
    si.cbSize = size_of::<SCROLLINFO>() as u32;
    si.fMask = SIF_ALL;
    if GetScrollInfo(h, SB_HORZ, &mut si) == 0 {
        return false;
    }
    let max_scroll = (si.nMax - si.nMin + 1 - si.nPage as i32).max(0);
    let screen_x = (lp & 0xFFFF) as i16 as i32;
    let track_left = sbi.rcScrollBar.left + sbi.dxyLineButton;
    let track_right = sbi.rcScrollBar.right - sbi.dxyLineButton;
    let thumb_left = sbi.rcScrollBar.left + sbi.xyThumbTop;
    let thumb_right = sbi.rcScrollBar.left + sbi.xyThumbBottom;
    let Some(drag) = HScrollDrag::hit_thumb(
        h as isize,
        screen_x,
        thumb_left,
        thumb_right,
        track_left,
        track_right,
        si.nMin,
        max_scroll,
    ) else {
        return false;
    };
    HSCROLL_DRAG.set(Some(drag));
    SetCapture(h);
    true
}

/// Updates horizontal scroll smoothly during a captured thumb drag using true screen coordinates.
pub(crate) unsafe fn on_mouse_move(h: HWND) -> bool {
    let Some(drag) = HSCROLL_DRAG.get().filter(|d| d.hwnd == h as isize) else {
        return false;
    };
    let primary_vk = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
    if GetKeyState(primary_vk as i32) >= 0 {
        end_drag(h, true);
        return true;
    }
    let mut pt: POINT = std::mem::zeroed();
    if GetCursorPos(&mut pt) == 0 {
        return true;
    }
    let target = drag.target_pos(pt.x);
    let mut si: SCROLLINFO = std::mem::zeroed();
    si.cbSize = size_of::<SCROLLINFO>() as u32;
    si.fMask = SIF_POS;
    if GetScrollInfo(h, SB_HORZ, &mut si) == 0 {
        return true;
    }
    let dx = target - si.nPos;
    if dx != 0 {
        SendMessageW(h, LVM_SCROLL, dx as isize as usize, 0);
        InvalidateRect(h, ptr::null(), 0);
        let hdr = SendMessageW(h, LVM_GETHEADER, 0, 0) as HWND;
        if !hdr.is_null() {
            InvalidateRect(hdr, ptr::null(), 0);
        }
        UpdateWindow(h);
        if !hdr.is_null() {
            UpdateWindow(hdr);
        }
    }
    true
}

/// Finishes an active horizontal scrollbar thumb drag.
pub(crate) unsafe fn end_drag(h: HWND, release_capture: bool) -> bool {
    if !active_for(h) {
        return false;
    }
    HSCROLL_DRAG.set(None);
    if release_capture {
        ReleaseCapture();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_drag_clamps_without_snapback_or_wraparound() {
        let drag = HScrollDrag::hit_thumb(1, 270, 220, 420, 220, 1020, 0, 1200).unwrap();
        assert_eq!(drag.target_pos(270), 0, "pressing without moving stays at start");
        assert_eq!(drag.target_pos(570), 600, "midpoint maps to half scroll");
        assert_eq!(drag.target_pos(870), 1200, "right end maps to max scroll");
        assert_eq!(drag.target_pos(5000), 1200);
        assert_eq!(drag.target_pos(35000), 1200);
        assert_eq!(drag.target_pos(0), 0);
        assert_eq!(drag.target_pos(-500), 0);
        assert_eq!(drag.target_pos(-4000), 0);
    }

    #[test]
    fn arrow_and_track_clicks_are_not_captured_as_thumb_drags() {
        assert!(HScrollDrag::hit_thumb(1, 210, 300, 500, 220, 1020, 0, 1200).is_none());
        assert!(HScrollDrag::hit_thumb(1, 260, 300, 500, 220, 1020, 0, 1200).is_none());
        assert!(HScrollDrag::hit_thumb(1, 700, 300, 500, 220, 1020, 0, 1200).is_none());
        assert!(HScrollDrag::hit_thumb(1, 350, 220, 1020, 220, 1020, 0, 0).is_none());
    }

    #[test]
    fn live_listview_hscroll_bar_metrics_and_lvm_scroll_roundtrip() {
        let _lock = crate::wm::LISTING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_LISTVIEW_CLASSES,
            });
            let host = CreateWindowExW(
                0,
                w("STATIC").as_ptr(),
                ptr::null(),
                WS_POPUP | WS_VISIBLE,
                -2000,
                -2000,
                500,
                300,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            let list = CreateWindowExW(
                0,
                w("SysListView32").as_ptr(),
                ptr::null(),
                WS_CHILD | WS_VISIBLE | WS_HSCROLL | LVS_REPORT | LVS_OWNERDATA,
                0,
                0,
                480,
                260,
                host,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            crate::col(list, 0, "Name", 1200);
            crate::col(list, 1, "Date", 220);
            crate::col(list, 2, "Size", 160);
            SendMessageW(list, LVM_SETITEMCOUNT, 5, 0);

            let mut sbi: SCROLLBARINFO = std::mem::zeroed();
            sbi.cbSize = size_of::<SCROLLBARINFO>() as u32;
            assert_ne!(GetScrollBarInfo(list, OBJID_HSCROLL, &mut sbi), 0);
            let mut si: SCROLLINFO = std::mem::zeroed();
            si.cbSize = size_of::<SCROLLINFO>() as u32;
            si.fMask = SIF_ALL;
            assert_ne!(GetScrollInfo(list, SB_HORZ, &mut si), 0);
            let max_scroll = (si.nMax - si.nMin + 1 - si.nPage as i32).max(0);
            assert!(max_scroll > 500, "wide columns must create horizontal scroll range: max_scroll={max_scroll}");

            let track_left = sbi.rcScrollBar.left + sbi.dxyLineButton;
            let track_right = sbi.rcScrollBar.right - sbi.dxyLineButton;
            let thumb_left = sbi.rcScrollBar.left + sbi.xyThumbTop;
            let thumb_right = sbi.rcScrollBar.left + sbi.xyThumbBottom;
            let drag = HScrollDrag::hit_thumb(
                list as isize,
                thumb_left + 4,
                thumb_left,
                thumb_right,
                track_left,
                track_right,
                si.nMin,
                max_scroll,
            )
            .expect("clicking inside live SysListView32 horizontal thumb must start drag");

            let target_right = drag.target_pos(sbi.rcScrollBar.right + 4000);
            assert_eq!(target_right, si.nMin + max_scroll);
            SendMessageW(list, LVM_SCROLL, (target_right - si.nPos) as isize as usize, 0);
            si.fMask = SIF_POS;
            GetScrollInfo(list, SB_HORZ, &mut si);
            assert_eq!(si.nPos, target_right, "positive LVM_SCROLL must reach rightmost end");

            let target_left = drag.target_pos(sbi.rcScrollBar.left - 4000);
            assert_eq!(target_left, 0);
            SendMessageW(list, LVM_SCROLL, (target_left - si.nPos) as isize as usize, 0);
            si.fMask = SIF_POS;
            GetScrollInfo(list, SB_HORZ, &mut si);
            assert_eq!(si.nPos, 0, "negative LVM_SCROLL must return cleanly to 0");

            DestroyWindow(host);
        }
    }
}
