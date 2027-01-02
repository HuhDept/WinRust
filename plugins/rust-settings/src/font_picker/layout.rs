//! The resource declares native controls and tab order. Compute all bounds in
//! logical pixels here, including the space occupied by the non-client frame.
use super::*;
use tokens::font_picker as size;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};

pub(super) struct Layout {
    pub search: RECT,
    pub group: RECT,
    pub list: RECT,
    pub sample: RECT,
    pub ok: RECT,
    pub cancel: RECT,
    pub label: RECT,
    pub width: i32,
    pub height: i32,
}

pub(super) fn bounds(dpi: i32, rows: i32) -> Layout {
    let p = |v: i32| v * dpi / 96;
    let width = p(size::WIDTH);
    let pad = p(space::PAGE);
    let band = |top: i32, height: i32| RECT { left: pad, right: width-pad, top, bottom: top+height };
    let label = band(p(space::PANEL), p(space::PAGE));
    let search = band(label.bottom + p(space::SMALL), p(FIELD_H));
    let edge = p(popup::PAD);
    let group = band(search.bottom + p(space::CONTROL), rows * p(PICK_ROW) + 2*edge);
    let list = RECT { right: group.right - p(scrollbar::HIT_WIDTH), ..inset(group, edge) };
    let sample = band(group.bottom + p(space::PANEL), p(size::PREVIEW));
    let buttons = band(sample.bottom + p(space::PANEL), p(FIELD_H));
    let cancel = RECT { left: buttons.right - p(size::BUTTON), ..buttons };
    let right = cancel.left - p(space::COMPACT);
    let ok = RECT { left: right - p(size::BUTTON), right, ..buttons };
    Layout { search, group, list, sample, ok, cancel, label, width, height: buttons.bottom + pad }
}

pub(super) unsafe fn place(h: HWND, picker: &Picker, suggested: Option<(&RECT, i32)>) {
    unsafe {
        let base = suggested.map_or_else(|| GetDpiForWindow(h) as i32, |(_, d)| d).max(96);
        let mut win = RECT::default();
        let mut client = RECT::default();
        GetWindowRect(h, &mut win);
        GetClientRect(h, &mut client);
        let (dx, dy) = (win.right-win.left-client.right, win.bottom-win.top-client.bottom);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as _, ..Default::default() };
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
        let area = mi.rcWork;
        let limit = ((area.right-area.left-dx) * 96 / size::WIDTH)
            .min((area.bottom-area.top-dy) * 96 / bounds(96, 3).height);
        let dpi = ((base as f64 * accessibility::text_scale()).round() as i32).clamp(base, limit.max(base));
        let matches = SendDlgItemMessageW(h, LIST, LB_GETCOUNT, 0, 0) as i32;
        let rows = (2..=size::ROWS).rev().find(|&n| bounds(dpi, n).height + dy <= area.bottom-area.top).unwrap_or(2).min(if matches == 0 { 2 } else { matches.max(2) });
        picker.rows.set(rows);
        picker.dpi.set(dpi);
        let l = bounds(dpi, rows);
        let (w, height) = (l.width+dx, l.height+dy);
        let initial = picker.fonts.get()[0] == 0;
        let center = suggested.map_or(win, |(r, _)| *r);
        let x = ((center.left + center.right - w)/2).clamp(area.left, (area.right-w).max(area.left));
        let y = if initial { (center.top + center.bottom - height)/2 } else { center.top };
        let y = y.clamp(area.top, (area.bottom-height).max(area.top));
        SetWindowPos(h, null_mut(), x, y, w, height, SWP_NOZORDER | SWP_NOACTIVATE);
        let t = picker.theme;
        let border = frame_color(&t);
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(h, 34, (&raw const border).cast(), 4);
        let fonts = winrust_common::ui::fonts(dpi, winrust_common::style::ui_face());
        let old = picker.fonts.replace(fonts);
        let p = |v: i32| v * dpi / 96;
        let title = l.label;
        let field = RECT { left: l.search.left + p(nav::SEARCH_ICON), right: l.search.right - p(space::CONTROL), ..l.search };
        for (id, r) in [(10, title), (SEARCH, field), (LIST, l.list), (SAMPLE, l.sample), (IDOK, l.ok), (IDCANCEL, l.cancel)] {
            let control = if id == SEARCH { winrust_common::ui::edit_field(h,id) } else { GetDlgItem(h,id) };
            SendMessageW(control, WM_SETFONT, fonts[if id == 10 { 4 } else { 0 }] as usize, 0);
            if id == SEARCH {
                winrust_common::ui::place_edit(h, control, r, fonts[0], dpi);
            } else {
                MoveWindow(control, r.left, r.top, r.right-r.left, r.bottom-r.top, 1);
            }
        }
        for f in old { if f != 0 { DeleteObject(f as _); } }
        ShowWindow(GetDlgItem(h, LIST), if matches == 0 { SW_HIDE } else { SW_SHOWNA });
        SendDlgItemMessageW(h, LIST, LB_SETITEMHEIGHT, 0, p(PICK_ROW) as isize);
        InvalidateRect(h, null(), 1);
    }
}

pub(super) unsafe fn thumb(h: HWND, picker: &Picker) -> Option<RECT> {
    let dpi = picker.dpi.get();
    let rows = picker.rows.get();
    let l = bounds(dpi, rows);
    let count = unsafe { SendDlgItemMessageW(h, LIST, LB_GETCOUNT, 0, 0) } as i32;
    if count <= rows { return None; }
    let first = unsafe { SendDlgItemMessageW(h, LIST, LB_GETTOPINDEX, 0, 0) } as i32;
    let size = l.list.bottom - l.list.top;
    let len = (size*rows/count).max(FIELD_H*dpi/96);
    let top = l.list.top + (size-len)*first/(count-rows);
    Some(chrome::scroll_indicator(l.group.right, top, top+len, dpi))
}

pub(super) unsafe fn pointer(h: HWND, picker: &Picker, msg: u32, lp: LPARAM) -> bool {
    unsafe {
        if msg == WM_CAPTURECHANGED || msg == WM_LBUTTONUP {
            if picker.drag.take().is_some() && GetCapture() == h { ReleaseCapture(); }
            return false;
        }
        let (x,y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
        let l = bounds(picker.dpi.get(), picker.rows.get());
        if msg == WM_LBUTTONDOWN && winrust_common::ui::chrome::within(&l.search, x, y) {
            SetFocus(winrust_common::ui::edit_field(h, SEARCH));
            return true;
        }
        let Some(bar) = thumb(h, picker) else { return false };
        let len = bar.bottom-bar.top;
        if msg == WM_LBUTTONDOWN && x >= l.list.right && x < l.group.right && y >= l.list.top && y < l.list.bottom {
            picker.drag.set(Some(if y >= bar.top && y < bar.bottom { y-bar.top } else { len/2 }));
            SetCapture(h);
        }
        let Some(grab) = picker.drag.get() else { return false };
        let max = SendDlgItemMessageW(h, LIST, LB_GETCOUNT, 0, 0) as i32 - picker.rows.get();
        let run = (l.list.bottom-l.list.top-len).max(1);
        let top = ((y-grab-l.list.top)*max/run).clamp(0,max);
        SendDlgItemMessageW(h, LIST, LB_SETTOPINDEX, top as usize, 0);
        InvalidateRect(h, null(), 0);
        true
    }
}

pub(super) unsafe fn subclass(h: HWND) {
    unsafe {
        for id in [SEARCH, LIST] { SetWindowSubclass(GetDlgItem(h, id), Some(child), id as _, 0); }
    }
}

unsafe extern "system" fn child(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY { RemoveWindowSubclass(w, Some(child), id); }
        let h = GetAncestor(w, GA_ROOT);
        if id == SEARCH as usize && msg == WM_KEYDOWN && matches!(wp as u16, VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT) {
            return SendDlgItemMessageW(h, LIST, msg, wp, lp);
        }
        if msg == WM_MOUSEWHEEL {
            let top = SendDlgItemMessageW(h, LIST, LB_GETTOPINDEX, 0, 0);
            let delta = (wp >> 16) as i16 as isize;
            SendDlgItemMessageW(h, LIST, LB_SETTOPINDEX, (top - delta.signum() * (delta.abs()/40).max(1)).max(0) as _, 0);
            InvalidateRect(h, null(), 0);
            return 0;
        }
        DefSubclassProc(w, msg, wp, lp)
    }
}

#[test]
fn list_fits_whole_rows_and_buttons_match_the_search_field() {
    for dpi in [96, 120, 144, 168, 192, 240] {
        for n in 2..=size::ROWS {
            let l = bounds(dpi,n);
            assert_eq!(l.list.bottom-l.list.top, n*(PICK_ROW*dpi/96));
            assert_eq!(l.search.bottom-l.search.top, l.ok.bottom-l.ok.top);
            assert_eq!(l.search.right,l.cancel.right);
            assert!(l.list.right < l.group.right && l.sample.bottom < l.ok.top);
        }
    }
}
