#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use super::columns::commit_column_width;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};

// ---------- window frame ----------

/// Dark title bar in the bar's colours, rounded corners.
pub fn dark_title(h: HWND) {
    unsafe {
        let set = |attr: u32, v: i32| { DwmSetWindowAttribute(h, attr, &v as *const _ as _, 4); };
        set(20, !winrust_common::style::style().light() as i32); // immersive dark mode, except on the light style
        set(33, if winrust_common::style::style().square() { 1 } else { 2 }); // round corners, square in the terminal and tiling styles
        set(35, pal().bg as i32); // caption
        set(36, pal().text as i32); // caption text
        set(34, pal().line as i32); // border
    }
}

/// Shows a new window with `show`, but on screen only once it is painted: Windows puts a window up at once, and until its
/// first WM_PAINT what it had at its first size is plain white (#2552). Painting right after `show` is still too late now and
/// then; a cloaked window counts as visible, so it can paint before anyone sees it. The price is Windows' opening animation.
pub fn show_painted(h: HWND, show: impl FnOnce()) {
    unsafe {
        let cloak = |on: i32| { DwmSetWindowAttribute(h, DWMWA_CLOAK as u32, &on as *const _ as _, 4); };
        cloak(1);
        show();
        RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW);
        cloak(0);
    }
}

/// Dark context menus / scrollbars for the whole process (uxtheme's unnamed exports 135 and 136). Missing = stays light.
pub fn dark_mode() {
    winrust_common::style::menus();
}

/// The WinRust style changed (the topbar's broadcast): the lists take the new colours and font, everything repaints.
pub unsafe fn restyle(h: HWND) {
    unsafe extern "system" fn each(c: HWND, _: LPARAM) -> i32 {
        let mut cls = [0u16; 32];
        let n = GetClassNameW(c, cls.as_mut_ptr(), 32).max(0) as usize;
        if String::from_utf16_lossy(&cls[..n]) == "SysListView32" {
            style_list(c);
        }
        1
    }
    NEW_W.set(0); // the New button is measured again with the new style's font
    let old_brush = BRUSH.replace(0);
    if old_brush != 0 { DeleteObject(old_brush as HGDIOBJ); }
    let (a, b) = FONTS.replace((0, 0)); // keep old fonts alive until the controls switch to their replacements
    let (list, glist, edit) = ST.with_borrow(|s| (s.main_list, s.glist, s.edit));
    if list.is_null() { EnumChildWindows(h, Some(each), 0); } // Recycle Bin owns its controls
    else {
        style_browser_list(list, edit);
        measure_columns(list, false);
        if ST.with_borrow(|s| s.thumbs && !s.grouped_icons) { thumb_spacing(list); InvalidateRect(list, ptr::null(), 1); }
        if !glist.is_null() {
            style_browser_list(glist, edit);
            // a new style or DPI changes the row height (and the border's colour): re-fit the date group boxes
            resize_group_images();
            if ST.with_borrow(|s| s.grouped_icons) { thumb_spacing(glist); fit_group_metrics(glist); InvalidateRect(glist, ptr::null(), 0); }
        }
    }
    for f in [a, b].into_iter().filter(|&f| f != 0) {
        DeleteObject(f as HGDIOBJ);
    }
    dark_title(h);
    dark_mode();
    // the window class was registered with the old background brush (shows while a pane resizes)
    let old = SetClassLongPtrW(h, GCLP_HBRBACKGROUND, CreateSolidBrush(pal().bg) as isize);
    DeleteObject(old as HGDIOBJ);
    RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
}

/// Dark list: themed scrollbars and header, own colours and font, taller rows.
pub fn style_list(list: HWND) {
    style_list_with_font(list, font(14, 400, ui_face()));
}

pub fn style_browser_list(list: HWND, edit: HWND) {
    let (body, _) = list_fonts();
    style_list_with_font(list, body);
    unsafe {
        SendMessageW(edit, WM_SETFONT, body as usize, 1);
        let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
        if !hdr.is_null() { SetWindowSubclass(hdr, Some(hdr_sub), 2, 0); } // divider drags go through `resize_column`
    }
}

thread_local! {
    static COLDIM: Cell<Option<(usize, i32)>> = const { Cell::new(None) };
    static COLUMN_GUIDE: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
}

unsafe fn end_column_drag() -> Option<(usize, i32)> {
    let guide = COLUMN_GUIDE.replace(ptr::null_mut());
    if !guide.is_null() { DestroyWindow(guide); }
    COLDIM.replace(None)
}

/// Tracks a divider with a guide and commits the layout when the pointer is released.
unsafe extern "system" fn hdr_sub(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    match m {
        HDM_LAYOUT if lp != 0 => {
            let result = DefSubclassProc(h, m, wp, lp);
            let layout = &*(lp as *const HDLAYOUT);
            if result != 0 && !layout.pwpos.is_null() && !layout.prc.is_null() {
                let pos = &mut *layout.pwpos;
                let height = sc(if compact::cur().details_row_h < 32 { 30 } else { 39 });
                (*layout.prc).top += height - pos.cy;
                pos.cy = height;
            }
            return result;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let mut ht: HDHITTESTINFO = std::mem::zeroed();
            ht.pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
            SendMessageW(h, HDM_HITTEST, 0, &mut ht as *mut _ as isize);
            if ht.flags & HHT_ONDIVIDER != 0 {
                let list = GetParent(h);
                let k = ht.iItem;
                if m == WM_LBUTTONDBLCLK && (0..3).contains(&k) && columns_resizable(list) {
                    let width = if k == 0 {
                        let dc = GetDC(list);
                        let prev = SelectObject(dc, list_fonts().0 as HFONT);
                        let measured = ST.with_borrow(|st| st.rows.iter().filter(|r| !r.hdr).take(2000)
                            .map(|r| label_width(dc, &viewmode::label(&r.name, r.dir))).max().unwrap_or(0));
                        SelectObject(dc, prev);
                        ReleaseDC(list, dc);
                        measured + sc(if viewmode::checks() { 82 } else { 60 })
                    } else { COL_MIN.get()[k as usize - 1] };
                    commit_column_width(list, k as usize, width);
                }
                if m == WM_LBUTTONDOWN && (0..3).contains(&k) && columns_resizable(list) {
                    let kleft: i32 = (0..k).map(|j| SendMessageW(list, LVM_GETCOLUMNWIDTH, j as usize, 0) as i32).sum();
                    COLDIM.set(Some((k as usize, kleft)));
                    SetCapture(h);
                    // SS_GRAYRECT paints a narrow guide. Only the guide moves until the mouse is released.
                    let guide = CreateWindowExW(WS_EX_NOPARENTNOTIFY, w("STATIC").as_ptr(), ptr::null(),
                        WS_CHILD | WS_DISABLED | 5, 0, 0, 0, 0, list, ptr::null_mut(),
                        windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(ptr::null()), ptr::null());
                    COLUMN_GUIDE.set(guide);
                }
                return 0; // a divider: the header itself must not start a drag
            }
        }
        WM_MOUSEMOVE => {
            if let Some((k, kleft)) = COLDIM.get() {
                let list = GetParent(h);
                let target = (lp & 0xFFFF) as i16 as i32 - kleft;
                let x = super::columns::column_resize(list, k, target)
                    .map_or_else(|| kleft + SendMessageW(list, LVM_GETCOLUMNWIDTH, k, 0) as i32,
                        |widths| widths[..=k].iter().sum());
                let mut client: RECT = std::mem::zeroed();
                GetClientRect(list, &mut client);
                let guide = COLUMN_GUIDE.get();
                if !guide.is_null() {
                    SetWindowPos(guide, HWND_TOP, x, 0, sc(2).max(1), client.bottom, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                }
                SetCursor(LoadCursorW(ptr::null_mut(), IDC_SIZEWE));
                return 0;
            }
        }
        WM_LBUTTONUP => {
            if let Some((k, kleft)) = end_column_drag() {
                ReleaseCapture();
                commit_column_width(GetParent(h), k, (lp & 0xFFFF) as i16 as i32 - kleft);
                return 0;
            }
        }
        WM_CAPTURECHANGED | WM_DESTROY => { end_column_drag(); }
        WM_SETCURSOR if COLDIM.get().is_some() => {
            SetCursor(LoadCursorW(ptr::null_mut(), IDC_SIZEWE));
            return 1;
        }
        _ => {}
    }
    DefSubclassProc(h, m, wp, lp)
}

pub(crate) fn style_list_with_font(list: HWND, body: isize) {
    unsafe {
        let light = winrust_common::style::style().light(); // the dark scrollbar theme on a light list was #547
        SetWindowTheme(list, w(if light { "Explorer" } else { "DarkMode_Explorer" }).as_ptr(), ptr::null());
        let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
        SetWindowTheme(hdr, w(if light { "ItemsView" } else { "DarkMode_ItemsView" }).as_ptr(), ptr::null());
        for (m, c) in [(LVM_SETBKCOLOR, listbg()), (LVM_SETTEXTBKCOLOR, listbg()), (LVM_SETTEXTCOLOR, pal().text)] { SendMessageW(list, m, 0, c as isize); }
        SendMessageW(list, WM_SETFONT, body as usize, 1);
        row_height(list, SendMessageW(list, LVM_GETVIEW, 0, 0) == LV_VIEW_DETAILS as isize);
        SetWindowSubclass(list, Some(list_sub), 1, 0); // paints the column header (the theme alone leaves it dim)
    }
}

/// Comctl32 can reset its colours after changing list views or the OS theme.
pub(super) unsafe fn native_label(lp: LPARAM) -> LRESULT {
    let cd = unsafe { &mut *(lp as *mut NMLVCUSTOMDRAW) };
    let bg = listbg();
    let ink = pal().text;
    let luma = |c: u32| (c & 255) * 299 + ((c >> 8) & 255) * 587 + ((c >> 16) & 255) * 114;
    let fg = if luma(ink).abs_diff(luma(bg)) >= 105_000 { ink }
        else if luma(bg) < 128_000 { 0xffffff } else { 0 };
    cd.clrText = fg;
    cd.clrTextBk = CLR_NONE as u32;
    unsafe { SetTextColor(cd.nmcd.hdc, fg); SetBkMode(cd.nmcd.hdc, TRANSPARENT as i32); }
    CDRF_NEWFONT as isize
}
