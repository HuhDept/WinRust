//! The desktop's rename box in a real list control: a hidden list of the test's own, set up like the desktop's (icon view
//! that never scrolls, the labels' font), renamed the way comctl32 does it.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::Graphics::Gdi::{GetObjectW, LOGFONTW};

/// A 150 % display at the default desktop size: 117 x 147 cells, 72 px icons, 16.2 px labels (icon title font 18 px).
const CELL: (i32, i32) = (117, 147);
const PX: i32 = 72;
const LABEL_PX: f32 = 18.0 * 0.9;

unsafe fn comctl32_path() -> String {
    let m = GetModuleHandleW(w("comctl32.dll").as_ptr());
    let mut buf = [0u16; 520];
    let n = windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(m, buf.as_mut_ptr(), buf.len() as u32) as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// Starts a rename of item 0, typing `typed` at the end of `name`; returns the box (comctl32 only edits in a list with the
/// focus, so a hidden one gets it, or one far off-screen that never activates).
unsafe fn rename(list: HWND, name: &str, typed: &str, fit: desk_alpha::RenameFit) -> HWND {
    SetFocus(list);
    let mut e = put(list, LVM_EDITLABELW, 0, 0) as HWND;
    if e.is_null() {
        SetWindowPos(list, ptr::null_mut(), -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        SetFocus(list);
        e = put(list, LVM_EDITLABELW, 0, 0) as HWND;
    }
    assert!(!e.is_null(), "comctl32 opened no rename box");
    // what LVN_BEGINLABELEDITW does on the desktop
    LABEL_OLD.store(SetWindowLongPtrW(e, GWLP_WNDPROC, label_proc as *const () as isize), std::sync::atomic::Ordering::Relaxed);
    begin_desk_rename(list, e, 0, Some(fit), LABEL_PX);
    SendMessageW(e, WM_SETTEXT, 0, w(name).as_ptr() as isize);
    SendMessageW(e, EM_SETSEL, usize::MAX, -1);
    for c in typed.encode_utf16() { SendMessageW(e, WM_CHAR, c as usize, 1); } // each key: EN_UPDATE, comctl32 resizes the box
    e
}

/// The height of a line of the edit's font.
unsafe fn line_px(e: HWND) -> i32 {
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetTextMetricsW, ReleaseDC, SelectObject, TEXTMETRICW};
    let dc = GetDC(e);
    let old = SelectObject(dc, SendMessageW(e, WM_GETFONT, 0, 0) as _);
    let mut tm: TEXTMETRICW = std::mem::zeroed();
    GetTextMetricsW(dc, &mut tm);
    SelectObject(dc, old);
    ReleaseDC(e, dc);
    tm.tmHeight
}

#[test]
fn the_rename_box_has_the_labels_font_and_stays_inside_the_tile() {
    unsafe {
        InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
        let dll = comctl32_path();
        println!("comctl32: {dll}");
        assert!(dll.to_ascii_lowercase().contains("common-controls_6595b64144ccf1df_6."), "the test runs on comctl32 v6, like the app");
        // the window's own monitor, and a monitor at 125 % next to the window's 150 %: smaller tiles, a smaller font
        for f in [1.0f32, 120.0 / 144.0] {
            let s = |v: i32| ((v as f32 * f).round() as i32).max(1);
            let (px, cell_w, cell_h, font_px) = (s(PX), s(CELL.0), s(CELL.1), if f == 1.0 { LABEL_PX } else { LABEL_PX * f });
            let list = CreateWindowExW(WS_EX_TOOLWINDOW, w("SysListView32").as_ptr(), ptr::null(), WS_POPUP | LVS_ICON | LVS_NOSCROLL | LVS_EDITLABELS | LVS_SHAREIMAGELISTS, 0, 0, 1200, 900, ptr::null_mut(), ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
            let il = ImageList_Create(PX, PX, ILC_COLOR32 | ILC_MASK, 4, 4);
            put(list, LVM_SETIMAGELIST, LVSIL_NORMAL as usize, il as isize);
            put(list, LVM_SETICONSPACING, 0, ((CELL.1 as isize) << 16) | CELL.0 as isize);
            let font = desk_alpha::label_hfont(LABEL_PX); // what apply_icon_size gives the desktop's list
            put(list, WM_SETFONT, font as usize, 1);
            let name = w("Report for the quarterly meeting with suppliers.docx");
            let it = LVITEMW { mask: LVIF_TEXT, iItem: 0, pszText: name.as_ptr() as *mut u16, ..std::mem::zeroed() };
            put(list, LVM_INSERTITEMW, 0, &it as *const _ as isize);
            // the tile of a cell at (300, 200), as desk_alpha draws it
            let (pad_top, gap, pad_bot, _) = desk_alpha::tile_pads(|v| (v as f32 * 1.5 * f).round() as i32);
            let (cx, iy) = (300 + cell_w / 2, 200 + pad_top);
            let (tile, tw, lbl_top) = desk_alpha::compute_tile_rect(cx, iy, px, cell_w, cell_h, 2 * desk_alpha::line_height(font_px), pad_top, gap, pad_bot, 1200, 900);
            let fit = desk_alpha::RenameFit { max_w: tile.right - tile.left, cx, top: lbl_top - 2, font_px };
            let e = rename(list, "Report for the quarterly meeting", " with suppliers and the new prices.docx", fit);
            let (mut r, mut lf) = (RECT::default(), std::mem::zeroed::<LOGFONTW>());
            GetWindowRect(e, &mut r);
            let mut tl = POINT { x: r.left, y: r.top };
            ScreenToClient(list, &mut tl);
            GetObjectW(SendMessageW(e, WM_GETFONT, 0, 0) as _, size_of::<LOGFONTW>() as i32, &mut lf as *mut _ as _);
            let (bw, bh) = (r.right - r.left, r.bottom - r.top);
            println!("monitor factor {f:.3}: tile {tw} px wide, label font {font_px:.2} px; box at ({}, {}) {bw} x {bh}, font {} px", tl.x, tl.y, -lf.lfHeight);
            assert!((-lf.lfHeight - font_px.round() as i32).abs() <= 1, "the box uses the labels' font size");
            assert!(bw <= tw, "the box ({bw} px) is no wider than the tile ({tw} px)");
            assert!((tl.x + bw / 2 - cx).abs() <= 1 && tl.y == lbl_top - 2, "the box sits over the drawn label");
            // every line of the text in view: the box is as tall as the text wrapped at its width
            let (n, line, mut fr) = (SendMessageW(e, EM_GETLINECOUNT, 0, 0) as i32, line_px(e), RECT::default());
            SendMessageW(e, EM_GETRECT, 0, &mut fr as *mut _ as isize);
            println!("  {n} lines of {line} px in a {} px text area, first line in view: {}", fr.bottom - fr.top, SendMessageW(e, EM_GETFIRSTVISIBLELINE, 0, 0));
            assert!(n >= 4 && fr.bottom - fr.top >= n * line && fr.bottom - fr.top < (n + 1) * line, "the box ({bh} px) fits its {n} lines");
            assert_eq!(SendMessageW(e, EM_GETFIRSTVISIBLELINE, 0, 0), 0);
            put(list, LVM_CANCELEDITLABEL, 0, 0);
            DestroyWindow(list);
            assert_eq!(RENAME_FONT.get(), 0, "the box's own font went with it");
            assert!(RENAME_FIT.get().is_none());
            windows_sys::Win32::Graphics::Gdi::DeleteObject(font as _);
            ImageList_Destroy(il);
        }
    }
}
