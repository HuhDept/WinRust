//! Keep the full terms in a native edit. Only the adjacent scroll thumb is painted here.
use super::*;
use windows_sys::Win32::UI::{Controls::{EM_GETFIRSTVISIBLELINE, EM_LINESCROLL}, Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass}};

#[derive(Clone, Copy)]
pub(super) struct Track {
    pub rect: RECT,
    pub visible: i32,
    pub lines: i32,
}

pub(super) unsafe fn watch(edit: HWND) {
    unsafe { SetWindowSubclass(edit, Some(child), 11, 0); }
}

unsafe extern "system" fn child(edit: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY { RemoveWindowSubclass(edit, Some(child), id); }
        let parent = GetParent(edit);
        if msg == WM_MOUSEWHEEL { return SendMessageW(parent, msg, wp, lp); }
        let result = DefSubclassProc(edit, msg, wp, lp);
        if matches!(msg, WM_KEYDOWN | WM_VSCROLL | EM_LINESCROLL | WM_LBUTTONUP | WM_TIMER) {
            InvalidateRect(parent, null(), 0);
        }
        result
    }
}

fn thumb(t: Track, first: i32, dpi: i32) -> RECT {
    let extent = t.rect.bottom-t.rect.top;
    let size = ((extent as i64*t.visible as i64/t.lines.max(1) as i64) as i32).max(FIELD_H*dpi/96).min(extent);
    let max = (t.lines-t.visible).max(1);
    let y = t.rect.top + ((extent-size) as i64 * first.clamp(0,max) as i64/max as i64) as i32;
    chrome::scroll_indicator(t.rect.right, y, y+size, dpi)
}

pub(super) unsafe fn paint(h: HWND, d: &Data) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        FillRect(dc, &ps.rcPaint, d.brush);
        if let Some(track) = d.scroll.get() {
            let first = SendDlgItemMessageW(h, 11, EM_GETFIRSTVISIBLELINE, 0, 0) as i32;
            let r = thumb(track, first, d.dpi.get());
            shape(dc, r, d.theme.track(), if d.theme.square { 0 } else { r.right-r.left });
        }
        EndPaint(h, &ps);
    }
}

pub(super) unsafe fn pointer(h: HWND, d: &Data, msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
    unsafe {
        if matches!(msg, WM_CAPTURECHANGED | WM_LBUTTONUP) {
            if d.drag.take().is_some() && GetCapture() == h { ReleaseCapture(); }
            return false;
        }
        let Some(track) = d.scroll.get() else { return false };
        if msg == WM_MOUSEWHEEL {
            let delta = (wp >> 16) as i16 as isize;
            SendDlgItemMessageW(h, 11, EM_LINESCROLL, 0, -delta.signum()*(delta.abs()/40).max(1));
            return true;
        }
        if msg == WM_MOUSEMOVE && d.drag.get().is_none() { return false; }
        let first = SendDlgItemMessageW(h, 11, EM_GETFIRSTVISIBLELINE, 0, 0) as i32;
        let r = thumb(track, first, d.dpi.get());
        let len = r.bottom-r.top;
        let (x,y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
        if msg == WM_LBUTTONDOWN && winrust_common::ui::chrome::within(&track.rect,x,y) {
            d.drag.set(Some(if y >= r.top && y < r.bottom { y-r.top } else { len/2 }));
            SetCapture(h);
        }
        let Some(grab) = d.drag.get() else { return false };
        let max = (track.lines-track.visible).max(0);
        let run = (track.rect.bottom-track.rect.top-len).max(1);
        let top = ((y-grab-track.rect.top).clamp(0,run) as i64 * max as i64 / run as i64) as i32;
        SendDlgItemMessageW(h, 11, EM_LINESCROLL, 0, (top-first) as isize);
        true
    }
}

#[test]
fn long_terms_scroll_to_both_ends_even_at_high_dpi() {
    let track = Track { rect: RECT { top: 100, bottom: 730, left: 80, right: 100 }, visible: 20, lines: 8_000_000 };
    assert_eq!(thumb(track, 0, 192).top, 100);
    assert_eq!(thumb(track, track.lines-track.visible, 192).bottom, 730);
}
