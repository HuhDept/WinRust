//! The context menu: Windows' own, so that it works with the keyboard and screen readers. It is the way to sort without a mouse.
use super::*;
use winrust_common::{style, tr};

// what is chosen: these, the id of a control, or 1 + a column
const OPEN: i32 = 10;
const ASCENDING: i32 = 11;
const DESCENDING: i32 = 12;

/// The context menu at the screen point, or at the keyboard's row.
pub(crate) unsafe fn menu(v: &View, at: Option<POINT>) {
    let (l, list) = (v.look(), v.control(LIST));
    let row = next(v, LVNI_SELECTED).or_else(|| next(v, LVNI_FOCUSED).filter(|_| at.is_none()));
    let at = at.unwrap_or_else(|| {
        let mut p = POINT { x: l.px(draw::NAME), y: l.px(34) };
        if let Some(i) = row {
            choose(v, i); // "Open" means this one
            if let Some(r) = draw::bounds(list, i) { p.y = r.bottom; }
        }
        ClientToScreen(list, &mut p);
        p
    });
    let (column, down) = order(v);
    let (m, by) = (CreatePopupMenu(), CreatePopupMenu());
    let add = |m: HMENU, id: i32, text: &str, flags: u32| { AppendMenuW(m, flags, id as usize, w(text).as_ptr()); };
    if row.is_some() {
        add(m, OPEN, strings::accept(false), 0);
        SetMenuDefaultItem(m, OPEN as u32, 0);
    }
    add(m, REFRESH, strings::refresh(), 0);
    if v.folders && !v.list.drives.get() { add(m, NEW, strings::new_folder(), 0); }
    add(m, 0, "", MF_SEPARATOR);
    for k in 0..columns::count(v) { add(by, 1+k as i32, columns::label(v, k), 0); }
    CheckMenuRadioItem(by, 1, 4, 1+column as u32, MF_BYCOMMAND);
    add(by, 0, "", MF_SEPARATOR);
    add(by, ASCENDING, tr!("rust_explorer.ascending"), 0);
    add(by, DESCENDING, tr!("rust_explorer.descending"), 0);
    CheckMenuRadioItem(by, ASCENDING as u32, DESCENDING as u32, if down { DESCENDING } else { ASCENDING } as u32, MF_BYCOMMAND);
    AppendMenuW(m, MF_POPUP, by as usize, w(tr!("rust_explorer.sort_by")).as_ptr());
    add(m, 0, "", MF_SEPARATOR);
    add(m, HIDDEN, strings::hidden_files(), if v.list.hidden.get().0 { MF_CHECKED } else { 0 });
    style::menus();
    let picked = TrackPopupMenuEx(m, TPM_RETURNCMD|TPM_RIGHTBUTTON, at.x, at.y, v.hwnd.get(), null()) as usize;
    DestroyMenu(m); // and its submenu
    match picked as i32 {
        0 => {}
        id @ (REFRESH | NEW | HIDDEN) => v.act(id, 0, 0),
        OPEN => v.act(LIST, OPENED, 0),
        ASCENDING | DESCENDING => sort(v, (column, picked as i32 == DESCENDING)),
        k => sort(v, (k as usize-1, down)),
    }
}
