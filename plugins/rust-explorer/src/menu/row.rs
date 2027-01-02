//! Buttons side by side in one row of a menu, an icon with its name below, as at the top of Windows 11's own menu.
//! For Windows the row is a single item: which button is meant is kept here while the menu is open, from the pointer or ← and →.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::{System::Threading::GetCurrentThreadId, UI::Input::KeyboardAndMouse::{VK_LEFT, VK_RETURN, VK_RIGHT}};

/// The row's own command; `follow` gives the one of the button instead.
const ID: usize = 0x8FF0;

/// One button; `key` picks it while the menu is open, `off` greys it out.
pub struct Button { pub id: u32, pub glyph: &'static str, pub label: &'static str, pub key: Option<char>, pub off: bool }

thread_local! {
    static HOT: Cell<Option<usize>> = const { Cell::new(None) }; // the button under the pointer or reached with the keys
    static OPEN: Cell<HMENU> = const { Cell::new(ptr::null_mut()) };
}

/// Adds the row to `m`.
pub unsafe fn buttons(m: HMENU, buttons: Vec<Button>) {
    let names: Vec<&str> = buttons.iter().map(|b| b.label).collect();
    insert(m, ID, &names.join(", "), "", false, false, ptr::null_mut());
    ITEMS.with_borrow_mut(|v| if let Some(e) = v.last_mut() { e.buttons = buttons; });
}

/// The place of button `i` of `n` in the row `r`.
pub(super) fn cell(r: RECT, i: usize, n: usize) -> RECT {
    let edge = |i: usize| r.left + (r.right - r.left) * i as i32 / n.max(1) as i32;
    RECT { left: edge(i), right: edge(i + 1), ..r }
}

fn inside(r: &RECT, p: POINT) -> bool { p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom }

/// The button that is lit in a selected row: the hot one, or the first that can be used when the keys have just come to the row.
pub(super) fn lit(e: &Entry) -> Option<usize> { HOT.get().or_else(|| next(&e.buttons, None, true)).filter(|&i| e.buttons.get(i).is_some_and(|b| !b.off)) }

/// The next button that can be used, to the right or to the left of `hot`; it stays at the ends.
fn next(buttons: &[Button], hot: Option<usize>, right: bool) -> Option<usize> {
    let usable = |i: &usize| !buttons[*i].off;
    let found = match hot {
        None => (0..buttons.len()).find(usable),
        Some(h) if right => (h + 1..buttons.len()).find(usable),
        Some(h) => (0..h.min(buttons.len())).rev().find(usable),
    };
    found.or(hot)
}

/// The button a letter picks; it is the hot one from then on.
pub(super) fn by_key(e: &Entry, key: char) -> bool {
    let i = e.buttons.iter().position(|b| !b.off && b.key.and_then(|k| k.to_lowercase().next()) == Some(key));
    if i.is_some() { HOT.set(i); }
    i.is_some()
}

/// The row of `m` and its position.
unsafe fn find<'a>(m: HMENU) -> Option<(u32, &'a Entry)> {
    (0..GetMenuItemCount(m).max(0) as u32).find_map(|pos| {
        let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_DATA, ..Default::default() };
        if GetMenuItemInfoW(m, pos, 1, &mut mi) == 0 { return None; }
        ours(ODT_MENU, mi.dwItemData).filter(|e| !e.buttons.is_empty()).map(|e| (pos, e))
    })
}

/// Shows the menu with `track`, and returns what was picked: for the row, the command of its button.
pub(super) unsafe fn follow(m: HMENU, track: impl FnOnce() -> i32) -> i32 {
    if find(m).is_none() { return track(); }
    HOT.set(None);
    OPEN.set(m);
    let hook = SetWindowsHookExW(WH_MSGFILTER, Some(filter), ptr::null_mut(), GetCurrentThreadId());
    let id = track();
    if !hook.is_null() { UnhookWindowsHookEx(hook); }
    OPEN.set(ptr::null_mut());
    if id != ID as i32 { return id; }
    find(m).zip(HOT.get()).and_then(|((_, e), i)| e.buttons.get(i)).filter(|b| !b.off).map_or(0, |b| b.id as i32)
}

unsafe extern "system" fn filter(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == MSGF_MENU as i32 && message(&*(lp as *const MSG)) { return 1; }
    CallNextHookEx(ptr::null_mut(), code, wp, lp)
}

/// A message on its way to the open menu; true: the menu does not get it.
unsafe fn message(msg: &MSG) -> bool {
    let m = OPEN.get();
    let Some((pos, e)) = find(m) else { return false };
    match msg.message {
        WM_MOUSEMOVE => { point(m, pos, e, msg.pt); false }
        // a click on a greyed button does nothing, as on a greyed item: the menu stays open
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONUP => point(m, pos, e, msg.pt).is_some_and(|i| e.buttons[i].off),
        WM_KEYDOWN => {
            if GetMenuState(m, pos, MF_BYPOSITION) & MF_HILITE == 0 { HOT.set(None); return false; }
            let (key, hot) = (msg.wParam as u16, lit(e));
            if key == VK_RETURN { HOT.set(hot); }
            if key != VK_LEFT && key != VK_RIGHT { return false; }
            HOT.set(next(&e.buttons, hot, key == VK_RIGHT));
            repaint(m, pos);
            true
        }
        _ => false,
    }
}

/// Takes the button at the screen point `p` as the hot one; None: the pointer is not on the row.
unsafe fn point(m: HMENU, pos: u32, e: &Entry, p: POINT) -> Option<usize> {
    let mut r = RECT::default();
    let on = GetMenuItemRect(ptr::null_mut(), m, pos, &mut r) != 0 && inside(&r, p) && window(m) == Some(WindowFromPoint(p));
    let margin = metrics().outer_margin;
    let row = RECT { left: r.left + margin, right: r.right - margin, ..r };
    let n = e.buttons.len();
    let hot = if on { (0..n).find(|&i| inside(&cell(row, i, n), p)) } else { None };
    if HOT.replace(hot) != hot && on { repaint(m, pos); }
    hot
}

/// The open window of the menu `m`.
unsafe fn window(m: HMENU) -> Option<HWND> {
    const MN_GETHMENU: u32 = 0x01E1;
    draw::popups().into_iter().find(|&h| SendMessageW(h, MN_GETHMENU, 0, 0) == m as isize)
}

/// Windows draws an item anew only when it gets or loses the selection, not when another button of the row does.
unsafe fn repaint(m: HMENU, pos: u32) {
    let (Some(h), mut r) = (window(m), RECT::default()) else { return };
    if GetMenuItemRect(ptr::null_mut(), m, pos, &mut r) == 0 { return; }
    MapWindowPoints(ptr::null_mut(), h, (&raw mut r).cast(), 2);
    InvalidateRect(h, &r, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(off: &[bool]) -> Vec<Button> {
        off.iter().enumerate().map(|(i, &off)| Button { id: 100 + i as u32, glyph: "", label: "Name", key: (i == 2).then_some('D'), off }).collect()
    }

    #[test]
    fn the_cells_fill_the_row_without_gaps() {
        let r = RECT { left: 10, top: 0, right: 343, bottom: 58 };
        let cells: Vec<RECT> = (0..5).map(|i| cell(r, i, 5)).collect();
        assert_eq!((cells[0].left, cells[4].right), (10, 343));
        assert!(cells.windows(2).all(|w| w[0].right == w[1].left));
    }

    #[test]
    fn the_keys_skip_greyed_buttons_and_stay_at_the_ends() {
        let b = row(&[true, false, true, false]);
        assert_eq!(next(&b, None, true), Some(1));
        assert_eq!(next(&b, Some(1), true), Some(3));
        assert_eq!(next(&b, Some(3), true), Some(3));
        assert_eq!(next(&b, Some(3), false), Some(1));
        assert_eq!(next(&b, Some(1), false), Some(1));
        assert_eq!(next(&row(&[true]), None, true), None);
    }

    #[test]
    fn the_row_gives_the_command_of_its_button() {
        unsafe {
            let m = CreatePopupMenu();
            buttons(m, row(&[false, true, false]));
            item(m, 7, "", "Open", false);
            assert_eq!(follow(m, || 7), 7);
            assert_eq!(follow(m, || 0), 0);
            assert_eq!(follow(m, || ID as i32), 0); // no button was meant
            assert_eq!(follow(m, || { HOT.set(Some(2)); ID as i32 }), 102);
            assert_eq!(follow(m, || { HOT.set(Some(1)); ID as i32 }), 0); // greyed out
            assert_eq!(follow(m, || { assert_eq!(menu_char(m, b'd' as u16), Some((MNC_EXECUTE << 16) as isize)); ID as i32 }), 102);
            DestroyMenu(m);
            ITEMS.with_borrow_mut(Vec::clear);
        }
    }
}
