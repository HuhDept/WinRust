//! Typing over the name of a row, in the list's own field where the name is drawn.
use super::*;
use winrust_common::edits::{CTRL_BACKSPACE, delete_word};

/// Lets the user type over the name of the selected row. RENAMED is posted when they did, `renamed` then has the folder, the old and the new name.
pub(crate) unsafe fn rename(v: &View) {
    let list = v.control(LIST);
    let Some(i) = next(v, LVNI_SELECTED).filter(|_| !v.list.drives.get()) else { return };
    SetFocus(list);
    allow(list, true);
    SendMessageW(list, LVM_EDITLABELW, i, 0);
}

/// Only for as long as it takes: else a slow second click on a name begins it, too, and selects the row again although the pointer went on.
unsafe fn allow(list: HWND, on: bool) {
    let style = GetWindowLongPtrW(list, GWL_STYLE) as u32;
    SetWindowLongPtrW(list, GWL_STYLE, (style & !LVS_EDITLABELS | if on { LVS_EDITLABELS } else { 0 }) as isize);
}

pub(crate) fn renamed(v: &View) -> Option<(PathBuf, String, String)> { v.list.renamed.take() }

/// The text field over a row being renamed, or null.
pub(crate) unsafe fn editing(v: &View) -> HWND { v.list.edit.get().map_or(null_mut(), |e| e.0) }

pub(super) unsafe fn begin(v: &View, list: HWND, it: &LVITEMW) -> isize {
    let (l, i, edit) = (v.look(), it.iItem as usize, SendMessageW(list, LVM_GETEDITCONTROL, 0, 0) as HWND);
    let (Some(r), Some((name, _))) = (draw::bounds(list, i).filter(|_| !edit.is_null()), named(v, i)) else { return 1 };
    v.list.old.replace((v.list.dir.borrow().clone(), name));
    let (left, tall) = (l.px(draw::NAME), l.px(20));
    let top = (r.top+r.bottom-tall)/2;
    let at = RECT { left, top, right: (v.list.widths.get()[0]-l.px(14)).max(left+l.px(48)), bottom: top+tall };
    v.list.edit.set(Some((edit, i, at)));
    subclass(edit, edit_proc);
    controls::tell(edit, Some(columns::label(v, 0)));
    SetWindowPos(edit, null_mut(), 0, 0, 0, 0, SWP_NOZORDER|SWP_NOACTIVATE); // to `at`, as always
    SetWindowRgn(edit, CreateRectRgn(1, 1, at.right-at.left-1, tall-1), 0); // without its own border, which it paints itself: the row has a rounded one
    SendMessageW(edit, EM_SETMARGINS, (EC_LEFTMARGIN|EC_RIGHTMARGIN) as usize, 0);
    redraw(list, it.iItem);
    0
}

/// The row keeps its old name until the folder is read again.
pub(super) unsafe fn end(v: &View, list: HWND, it: &LVITEMW) {
    allow(list, false);
    let Some((_, i, _)) = v.list.edit.take() else { return };
    redraw(list, i as i32);
    if it.pszText.is_null() { return; } // Esc
    let len = (0..).take_while(|&k| *it.pszText.add(k) != 0).count();
    let new = String::from_utf16_lossy(std::slice::from_raw_parts(it.pszText, len)).trim().to_owned();
    let (dir, old) = v.list.old.take();
    if !new.is_empty() && old != new {
        v.list.renamed.replace(Some((dir, old, new)));
        v.act(LIST, RENAMED, 0);
    }
}

unsafe extern "system" fn edit_proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    match m {
        // the list moves its field after every key, to where it would draw the name
        WM_WINDOWPOSCHANGING => if let Some((_, _, r)) = view(GetParent(GetParent(h))).and_then(|v| v.list.edit.get()) {
            let p = &mut *(lp as *mut WINDOWPOS);
            p.flags &= !(SWP_NOMOVE|SWP_NOSIZE);
            (p.x, p.y, p.cx, p.cy) = (r.left, r.top, r.right-r.left, r.bottom-r.top);
        },
        WM_CHAR if wp == CTRL_BACKSPACE => { delete_word(h); return 0; }
        _ => {}
    }
    below(h, m, wp, lp)
}
