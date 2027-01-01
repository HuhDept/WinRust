#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

/// Shows the Details column options at a screen point from the header's right click.
pub(crate) unsafe fn show(hdr: HWND, pt: POINT) {
    let list = GetParent(hdr);
    let root = GetAncestor(list, GA_ROOT);
    let m = CreatePopupMenu();
    if m.is_null() { return; }
    for k in 1..=4 {
        let mut buf = [0u16; 128];
        let mut item: HDITEMW = std::mem::zeroed();
        item.mask = HDI_TEXT;
        item.pszText = buf.as_mut_ptr();
        item.cchTextMax = buf.len() as i32;
        SendMessageW(hdr, HDM_GETITEMW, k, &mut item as *mut _ as isize);
        // Check the saved preference, not the width: narrow lists can also collapse columns.
        crate::menu::item(m, k, "", &wstr(buf.as_ptr()), !hidden(k));
    }
    crate::menu::sep(m);
    crate::menu::item(m, 5, "\u{E72C}", tr!("common.reset"), false);
    match crate::menu::track_at(root, m, Some(pt)) {
        k @ 1..=4 => toggle_column(k as usize),
        5 => reset_columns(),
        _ => return,
    }
    measure_columns(list, false);
}
