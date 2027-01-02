#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};

// ---------- window frame ----------

/// Dark title bar in the bar's colours, rounded corners (Chrome Lite: DWM 19/20, 33, 34, 35, 36)
/// plus Mica Alt (`DWMSBT_TABBEDWINDOW`) on Win11 22H2+ when Fluent 2 is active.
pub fn dark_title(h: HWND) {
    apply_frame_backdrop(h, true);
}

/// Applies Chrome Lite and updates Mica Alt / inactive fallback on `WM_ACTIVATE` or theme reload.
/// Keeps `rust-explorer` strictly in Chrome Lite (never sets `WS_EX_NOREDIRECTIONBITMAP` over GDI child HWNDs).
pub fn apply_frame_backdrop(h: HWND, active: bool) {
    let theme = super::theme_bridge::resolve_theme();
    winrust_common::chrome::lite::apply_chrome_lite(h as isize, &theme);
    let tier = winrust_common::style::effective_tier(
        &winrust_common::style::system_theme_context(),
        theme.material_tier,
        false,
        false,
    );
    let act = super::theme_bridge::explorer_backdrop_action(&theme, active, winrust_common::windows_build(), tier);
    let _ = winrust_common::materials::apply_os_backdrop(h as isize, act);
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

/// While it lives nothing of window `h` is painted; then all of it at once. Opening a folder moves, shows and refills several
/// child windows, and each step was seen on its own.
pub(crate) struct Frozen(HWND);

/// None for a window that is not on screen: the message that ends the freeze would show it.
pub(crate) fn freeze(h: HWND) -> Option<Frozen> {
    unsafe { (IsWindowVisible(h) != 0).then(|| { SendMessageW(h, WM_SETREDRAW, 0, 0); Frozen(h) }) }
}

impl Drop for Frozen {
    fn drop(&mut self) {
        unsafe {
            SendMessageW(self.0, WM_SETREDRAW, 1, 0);
            RedrawWindow(self.0, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW);
        }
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
    let ul = FONT_NAME_UL.replace(0);
    let (list, glist, edit) = ST.with_borrow(|s| (s.main_list, s.glist, s.edit));
    if list.is_null() { EnumChildWindows(h, Some(each), 0); } // Recycle Bin owns its controls
    else {
        let _gm = overlays::layout_guard(list);
        let _gg = overlays::layout_guard(glist);
        style_browser_list(list, edit);
        measure_columns(list, false);
        if ST.with_borrow(|s| s.thumbs && !s.grouped_icons) { if !viewmode::list() { thumb_spacing(list); } InvalidateRect(list, ptr::null(), 1); }
        if !glist.is_null() {
            style_browser_list(glist, edit);
            // a new style or DPI changes the row height (and the border's colour): re-fit the date group boxes
            resize_group_images();
            if ST.with_borrow(|s| s.grouped_icons) { thumb_spacing(glist); fit_group_metrics(glist); InvalidateRect(glist, ptr::null(), 0); }
        }
        invalidate_heading_cache();
    }
    for f in [a, b, ul].into_iter().filter(|&f| f != 0) {
        DeleteObject(f as HGDIOBJ);
    }
    dark_title(h);
    dark_mode();
    // the window class was registered with the old background brush (shows while a pane resizes)
    let r = super::theme_bridge::resolve_theme();
    let old = SetClassLongPtrW(h, GCLP_HBRBACKGROUND, CreateSolidBrush(super::theme_bridge::window_bg(&r)) as isize);
    DeleteObject(old as HGDIOBJ);
    if !list.is_null() {
        let mut cr = RECT::default();
        GetClientRect(h, &mut cr);
        if cr.right > 0 && cr.bottom > 0 { layout_children(cr.right, cr.bottom); }
        let chrome = ST.with_borrow(|s| s.tab);
        if !chrome.is_null() { place_edit(chrome); }
    }
    RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME);
}

/// Dark list: themed scrollbars and header, own colours and font, taller rows.
pub fn style_list(list: HWND) {
    style_list_with_font(list, font(14, 400, ui_face()));
}

pub fn style_browser_list(list: HWND, edit: HWND) {
    let (body, _) = list_fonts();
    style_list_with_font(list, body);
    unsafe {
        // The address bar has a fixed-height edit box, independent of the file list.
        SendMessageW(edit, WM_SETFONT, kept_font(14, 400, ui_face()) as usize, 1);
        let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
        if !hdr.is_null() { SetWindowSubclass(hdr, Some(hdr_sub), 2, 0); } // divider drags go through `resize_column`
    }
}

pub(crate) fn style_list_with_font(list: HWND, body: isize) {
    unsafe {
        let r = super::theme_bridge::resolve_theme();
        let light = r.light; // the dark scrollbar theme on a light list was #547
        let bg = super::theme_bridge::listbg_resolved(&r);
        let fg = super::theme_bridge::text_primary(&r);
        SetWindowTheme(list, w(if light { "Explorer" } else { "DarkMode_Explorer" }).as_ptr(), ptr::null());
        let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
        SetWindowTheme(hdr, w(if light { "ItemsView" } else { "DarkMode_ItemsView" }).as_ptr(), ptr::null());
        for (m, c) in [(LVM_SETBKCOLOR, bg), (LVM_SETTEXTBKCOLOR, bg), (LVM_SETTEXTCOLOR, fg)] { SendMessageW(list, m, 0, c as isize); }
        SendMessageW(list, WM_SETFONT, body as usize, 1);
        let details = SendMessageW(list, LVM_GETVIEW, 0, 0) == LV_VIEW_DETAILS as isize;
        if details { crate::navigate::repitch_details(list); } else { row_height(list, false); }
        SetWindowSubclass(list, Some(list_sub), 1, 0); // paints the column header (the theme alone leaves it dim)
    }
}
