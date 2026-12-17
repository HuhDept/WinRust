//! rust-explorer: the subclassed edit boxes.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

/// F4 / Ctrl+L / Alt+D: the address box, its text selected.
pub(super) fn address_focus() {
    let edit = ST.with_borrow(|st| st.edit);
    unsafe {
        ShowWindow(edit, SW_SHOW);
        SetFocus(edit);
    }
    put(edit, EM_SETSEL, 0, -1);
}

/// Address box in search mode: empty, a grey hint says what typing does (a "?" in front still works, for those used to it).
pub(super) fn search_focus() {
    let edit = ST.with_borrow(|st| st.edit);
    ui::set_asking(true);
    let hint = w(t!("Поиск файлов на всех дисках", "Search files on every drive", ja: "すべてのドライブのファイルを検索", pt: "Pesquisar arquivos em todas as unidades", zh: "在所有驱动器中搜索文件", es: "Buscar archivos en todas las unidades", fr: "Rechercher des fichiers sur tous les lecteurs"));
    unsafe {
        SetWindowTextW(edit, w("").as_ptr());
        SendMessageW(edit, 0x1501, 1, hint.as_ptr() as isize); // EM_SETCUEBANNER, shown while focused too
        SetFocus(edit);
    }
    ui::set_asking(true); // SetFocus ran the focus handlers; the box is still taking a search
    unsafe { InvalidateRect(ST.with_borrow(|st| st.tab), ptr::null(), 0) }; // the pill's magnifier
}

/// Trace of the icon drags (%TEMP%\rx-drag.log), to find out where one stops working. Cheap: a few lines per drag.
pub(super) fn drag_log(s: &str) {
    use std::io::Write;
    let p = std::env::temp_dir().join("rx-drag.log");
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{s}"); }
}

/// Ctrl+Backspace in an edit box (it arrives as WM_CHAR 0x7F): deletes back to the start of the previous word.
pub(super) unsafe fn delete_word(h: HWND) {
    unsafe {
        let (mut a, mut b) = (0u32, 0u32);
        SendMessageW(h, EM_GETSEL, &mut a as *mut u32 as usize, &mut b as *mut u32 as isize);
        if a == b {
            let n = GetWindowTextLengthW(h) as usize;
            let mut buf = vec![0u16; n + 1];
            GetWindowTextW(h, buf.as_mut_ptr(), n as i32 + 1);
            let mut i = a as usize;
            while i > 0 && buf[i - 1] == b' ' as u16 { i -= 1; }
            while i > 0 && buf[i - 1] != b' ' as u16 { i -= 1; }
            SendMessageW(h, EM_SETSEL, i, a as isize);
        }
        SendMessageW(h, EM_REPLACESEL, 1, w("").as_ptr() as isize);
    }
}

thread_local! {
    /// The desktop's rename box: where it goes (over the drawn label, no wider than the tile), and the font made for it on
    /// a monitor with another scale, freed with the box.
    pub(super) static RENAME_FIT: std::cell::Cell<Option<desk_alpha::RenameFit>> = const { std::cell::Cell::new(None) };
    pub(super) static RENAME_FONT: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

/// The rename box's left, top and width for comctl32's proposed width: no wider than the tile, centred on it, its top at
/// the drawn label. comctl32 sizes the box for its own, wider label box and puts it under its own icon box.
fn fit_rename_rect(fit: desk_alpha::RenameFit, w: i32) -> (i32, i32, i32) {
    let w = w.min(fit.max_w).max(1);
    (fit.cx - w / 2, fit.top, w)
}

/// A rename box's height for `lines` lines of `line_h` pixels and `chrome` pixels of border and inner space.
fn rename_height(lines: i32, line_h: i32, chrome: i32) -> i32 { lines.max(1) * line_h + chrome }

/// Makes the desktop's rename box `e` as tall as its text, wrapped at the width it has now (comctl32 sized it for its own,
/// wider box); the first line back in view.
unsafe fn fit_rename_height(e: HWND) {
    unsafe {
        use windows_sys::Win32::Graphics::Gdi::{GetDC, GetTextMetricsW, ReleaseDC, SelectObject, TEXTMETRICW};
        let (mut wr, mut fr) = (RECT::default(), RECT::default());
        GetWindowRect(e, &mut wr);
        SendMessageW(e, EM_GETRECT, 0, &mut fr as *mut _ as isize);
        let dc = GetDC(e);
        let old = SelectObject(dc, SendMessageW(e, WM_GETFONT, 0, 0) as _);
        let mut tm: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(dc, &mut tm);
        SelectObject(dc, old);
        ReleaseDC(e, dc);
        // border and the edit's inner space: the box around its text rectangle
        let chrome = (wr.bottom - wr.top) - (fr.bottom - fr.top);
        let want = rename_height(SendMessageW(e, EM_GETLINECOUNT, 0, 0) as i32, tm.tmHeight.max(1), chrome);
        if want != wr.bottom - wr.top {
            SetWindowPos(e, ptr::null_mut(), 0, 0, wr.right - wr.left, want, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        let first = SendMessageW(e, EM_GETFIRSTVISIBLELINE, 0, 0);
        if first > 0 { SendMessageW(e, EM_LINESCROLL, 0, -first); }
    }
}

/// The desktop's rename box `e` for item `i` is up: its item's drawn label hides under it, and it is placed over that
/// label (label_proc keeps it there while comctl32 resizes it), with a font of that monitor's size. `base_px`: the list's
/// own font size (desk_alpha::label_font_px).
pub(super) unsafe fn begin_desk_rename(list: HWND, e: HWND, i: usize, fit: Option<desk_alpha::RenameFit>, base_px: f32) {
    unsafe {
        desk_alpha::set_editing(list, Some(i));
        RENAME_FIT.set(fit);
        if let Some(fit) = fit.filter(|f| (f.font_px - base_px).abs() >= 0.5) {
            let font = desk_alpha::label_hfont(fit.font_px);
            SendMessageW(e, WM_SETFONT, font as usize, 0);
            let old = RENAME_FONT.replace(font as isize);
            if old != 0 { windows_sys::Win32::Graphics::Gdi::DeleteObject(old as _); }
        }
        // comctl32 sized the box before telling us about it: size it again, through label_proc's fit
        let mut r = RECT::default();
        GetWindowRect(e, &mut r);
        let mut tl = POINT { x: r.left, y: r.top };
        ScreenToClient(GetParent(e), &mut tl);
        SetWindowPos(e, ptr::null_mut(), tl.x, tl.y, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Rename box subclass: Ctrl+Backspace plus layered-desktop refresh while typing.
pub(super) unsafe extern "system" fn label_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let old = || std::mem::transmute::<isize, WNDPROC>(LABEL_OLD.load(std::sync::atomic::Ordering::Relaxed));
        let fit = RENAME_FIT.get();
        if m == WM_WINDOWPOSCHANGING && !desk() {
            ui::clamp_rename_pos(lp);
        }
        // the desktop's box: over the drawn label, no wider than its tile, whatever comctl32 asks for
        if m == WM_WINDOWPOSCHANGING && let Some(fit) = fit {
            let pos = &mut *(lp as *mut WINDOWPOS);
            if pos.flags & (SWP_NOSIZE | SWP_NOMOVE) != (SWP_NOSIZE | SWP_NOMOVE) {
                let mut r = RECT::default();
                GetWindowRect(h, &mut r);
                if pos.flags & SWP_NOSIZE != 0 { (pos.cx, pos.cy) = (r.right - r.left, r.bottom - r.top); }
                (pos.x, pos.y, pos.cx) = fit_rename_rect(fit, pos.cx);
                pos.flags &= !(SWP_NOSIZE | SWP_NOMOVE);
            }
        }
        if m == WM_NCDESTROY {
            RENAME_FIT.set(None);
            let font = RENAME_FONT.replace(0);
            let r = CallWindowProcW(old(), h, m, wp, lp);
            if font != 0 { windows_sys::Win32::Graphics::Gdi::DeleteObject(font as _); } // the box is gone: nothing uses it now
            return r;
        }
        if m == WM_CHAR && wp == 0x7F {
            delete_word(h);
            if fit.is_some() { fit_rename_height(h); }
            if desk() { desk_alpha::request_render(ST.with_borrow(|st| st.list)); }
            return 0;
        }
        if m == WM_LABEL_FULL {
            // the thumbnail view shows a shortened label: replace what the list put in the box with the whole name
            let (name, sel) = *Box::from_raw(lp as *mut (Vec<u16>, usize));
            SetWindowTextW(h, name.as_ptr());
            SendMessageW(h, EM_SETSEL, 0, sel as isize);
            return 1;
        }
        let r = CallWindowProcW(old(), h, m, wp, lp);
        // a new width or new text: as many lines as the text takes now
        if fit.is_some() && matches!(m, WM_WINDOWPOSCHANGED | WM_CHAR | WM_KEYDOWN | WM_PASTE | WM_CUT | WM_CLEAR | WM_UNDO | WM_SETTEXT | WM_SETFONT) { fit_rename_height(h); }
        if desk() && matches!(m, WM_CHAR | WM_KEYDOWN | WM_KEYUP | WM_PASTE | WM_CUT) { desk_alpha::request_render(ST.with_borrow(|st| st.list)); }
        r
    }
}

/// Address bar subclass: Enter / Esc go to the main window, everything else is the normal edit control.
pub(super) unsafe extern "system" fn edit_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if matches!(wp, 13 | 27) && matches!(m, WM_KEYDOWN | WM_CHAR) {
            if m == WM_KEYDOWN { PostMessageW(GetAncestor(h, GA_ROOT), WM_GO, wp, 0); }
            return 0; // WM_CHAR swallowed so there is no beep
        }
        if m == WM_CHAR && wp == 0x7F { delete_word(h); return 0; }
        CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(EDIT_OLD.load(std::sync::atomic::Ordering::Relaxed)), h, m, wp, lp)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_desktop_rename_box_keeps_to_its_tile() {
        let fit = super::desk_alpha::RenameFit { max_w: 107, cx: 358, top: 287, font_px: 16.2 };
        assert_eq!(super::fit_rename_rect(fit, 150), (305, 287, 107)); // comctl32's wider box: the tile's width, centred
        assert_eq!(super::fit_rename_rect(fit, 60), (328, 287, 60)); // a short name keeps its narrow box
        assert_eq!(super::rename_height(0, 22, 4), 26); // an empty box still has a line
        assert_eq!(super::rename_height(6, 22, 4), 136);
    }
}
