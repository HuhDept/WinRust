//! Keys on the left, values on the right. Every change asks or takes explicit input; every delete is backed up to .reg first.
//! HKLM needs "run as administrator" (the File menu restarts elevated).
use crate::{gui::*, regsearch::Search};
use std::sync::atomic::{AtomicBool, Ordering};
use std::cell::{Cell, RefCell};
use windows_sys::Win32::System::Registry::KEY_QUERY_VALUE;
use winrust_common::{reg, tr};

mod address;
mod context;
mod last;
mod multi;
mod ops;
mod order;
mod refresh;
mod split;
mod value;

use ops::{delete, edit_value, export, import, new_key, new_value, rename};
use value::{ROOTS, UNSET, kind, listed, readable, same_name, show};

thread_local! {
    pub(super) static TREE: Cell<isize> = const { Cell::new(0) };
    pub(super) static LIST: Cell<isize> = const { Cell::new(0) };
    pub(super) static PATH: Cell<isize> = const { Cell::new(0) };
    pub(super) static SHOWN: RefCell<Vec<order::Value>> = const { RefCell::new(Vec::new()) };
    pub(super) static SEARCH: RefCell<Option<Search>> = const { RefCell::new(None) };
    pub(super) static NEEDLE: RefCell<String> = const { RefCell::new(String::new()) };
    pub(super) static BUSY: Cell<bool> = const { Cell::new(false) };
}

pub(super) static STOP: AtomicBool = AtomicBool::new(false);
pub(super) const FOUND: u32 = WM_APP + 1;

pub(super) fn tree_h() -> HWND {
    TREE.get() as HWND
}
pub(super) fn list_h() -> HWND {
    LIST.get() as HWND
}

/// The full path of a tree node; the labels are the key names, so no side table is kept.
pub(super) fn path_of(mut item: HTREEITEM) -> String {
    let mut parts = vec![];
    while item != 0 {
        let mut b = [0u16; 260];
        let mut it: TVITEMW = unsafe { std::mem::zeroed() };
        it.mask = TVIF_TEXT;
        it.hItem = item;
        it.pszText = b.as_mut_ptr();
        it.cchTextMax = b.len() as i32;
        send(tree_h(), TVM_GETITEMW, 0, &mut it as *mut _ as isize);
        parts.push(from_w(&b));
        item = tree_next(tree_h(), TVGN_PARENT, item);
    }
    parts.reverse();
    parts.join("\\")
}

pub(super) fn current() -> (HTREEITEM, String) {
    let item = tree_next(tree_h(), TVGN_CARET, 0);
    (item, path_of(item))
}


pub(super) fn fill_children(item: HTREEITEM) {
    if tree_next(tree_h(), TVGN_CHILD, item) != 0 {
        return;
    }
    let mut names = reg::subkeys(&readable(&path_of(item)));
    names.sort_by_key(|n| n.to_lowercase());
    for n in names {
        node(tree_h(), item, &n, 0, I_CHILDRENCALLBACK);
    }
}

pub(super) fn show_values() {
    let (item, path) = current();
    set_text(PATH.get() as HWND, &path);
    let mut v = if item == 0 { vec![] } else { reg::values(&readable(&path)) };
    v.sort_by_key(|v| v.0.to_lowercase());
    if item != 0 && v.first().is_none_or(|v| !v.0.is_empty()) && value::open(&path, KEY_QUERY_VALUE).is_ok() {
        v.insert(0, (String::new(), UNSET, vec![])); // every key has a default value, set or not
    }
    fill(v);
}

/// The rows and `SHOWN` have one order: a command takes the value at the place of the selected row.
fn fill(mut v: Vec<order::Value>) {
    order::sort(&mut v);
    clear(list_h());
    for (name, ty, data) in &v {
        let shown = if *ty == UNSET { tr!("wintools.value_not_set").to_string() } else { listed(*ty, data) };
        row(list_h(), &[if name.is_empty() { tr!("wintools.default") } else { name }, kind(*ty), &shown]);
    }
    SHOWN.set(v);
}

/// The keys after and below the selected one, in the order the search visits them (next one last).
pub(super) fn rest_of_registry() -> Vec<String> {
    let mut item = current().0;
    if item == 0 {
        return ROOTS.iter().rev().map(|r| r.0.to_string()).collect();
    }
    let mut ahead = vec![path_of(item)];
    loop {
        let parent = tree_next(tree_h(), TVGN_PARENT, item);
        let mut c = tree_next(tree_h(), TVGN_NEXT, item);
        while c != 0 {
            ahead.push(path_of(c));
            c = tree_next(tree_h(), TVGN_NEXT, c);
        }
        if parent == 0 {
            break;
        }
        item = parent;
    }
    ahead.reverse();
    ahead
}

pub(super) fn find(h: HWND, ask: bool) {
    if BUSY.get() {
        return;
    }
    if ask || SEARCH.with_borrow(Option::is_none) {
        let last = NEEDLE.with_borrow(Clone::clone);
        let Some(needle) = prompt(h, tr!("wintools.find_in_the_registry"), &last).filter(|s| !s.is_empty()) else { return };
        NEEDLE.set(needle.clone());
        SEARCH.set(Some(Search::new(&needle, rest_of_registry())));
    }
    let Some(mut search) = SEARCH.take() else { return };
    BUSY.set(true);
    STOP.store(false, Ordering::Relaxed);
    set_text(PATH.get() as HWND, tr!("wintools.searching_esc_stops"));
    let window = h as isize;
    std::thread::spawn(move || {
        let values = |p: &str| reg::values(&readable(p)).into_iter().map(|(n, ty, d)| (n, show(ty, &d))).collect();
        let hit = search.step(|p| reg::subkeys(&readable(p)), values, &STOP);
        let done = Box::into_raw(Box::new((search, hit)));
        unsafe { PostMessageW(window as HWND, FOUND, 0, done as isize) };
    });
}

/// Opens the tree down to `path` and selects the value in the list.
pub(super) fn go_to(path: &str, value: Option<&str>) {
    let (mut item, mut reached) = (0, true);
    for part in path.split('\\') {
        if item != 0 {
            fill_children(item);
            expand(tree_h(), item);
        }
        let mut c = tree_next(tree_h(), if item == 0 { TVGN_ROOT } else { TVGN_CHILD }, item);
        while c != 0 && !path_of(c).rsplit('\\').next().is_some_and(|n| same_name(n, part)) {
            c = tree_next(tree_h(), TVGN_NEXT, c);
        }
        if c == 0 && item != 0 && let Some(actual) = reg::subkeys(&readable(&path_of(item))).into_iter().find(|n| same_name(n, part)) {
            c = node(tree_h(), item, &actual, 0, I_CHILDRENCALLBACK); // made after its parent was opened here
        }
        if c == 0 {
            reached = false; // the value belongs to another key than the one selected now
            break;
        }
        item = c;
    }
    send(tree_h(), TVM_SELECTITEM, TVGN_CARET as usize, item);
    show_values();
    if value.filter(|_| reached).is_some_and(select_value) {
        unsafe { SetFocus(list_h()) };
    } else {
        unsafe { SetFocus(tree_h()) };
    }
}

/// Selects the value `name` of the list and scrolls to it; false when it is not there.
pub(super) fn select_value(name: &str) -> bool {
    let at = SHOWN.with_borrow(|v| v.iter().position(|v| v.0.eq_ignore_ascii_case(name)));
    if let Some(i) = at {
        let mut state: LVITEMW = unsafe { std::mem::zeroed() };
        (state.state, state.stateMask) = (LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
        send(list_h(), LVM_SETITEMSTATE, i, &state as *const _ as isize);
        send(list_h(), LVM_ENSUREVISIBLE, i, 0);
    }
    at.is_some()
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            TREE.set(tree(h, 2) as isize);
            LIST.set(list(h, 3, &[(tr!("wintools.name"), 200), (tr!("wintools.type"), 130), (tr!("wintools.data_2"), 420)]) as isize);
            PATH.set(address::create(h) as isize); // after the tree: that one has the focus at the start
            for (name, _) in ROOTS {
                node(tree_h(), 0, name, 0, true); // keep the five hive entry points available without probing them on every repaint
            }
            menu(h, &[
                (tr!("wintools.file_2"), &[(1, tr!("wintools.restart_as_administrator")), (2, tr!("wintools.refresh_f5")), (3, tr!("wintools.import_reg")), (4, tr!("wintools.export_key"))]),
                (tr!("wintools.edit_2"), &[(10, tr!("wintools.modify_enter")), (11, tr!("wintools.delete_del_2")), (19, tr!("wintools.rename_f2")), (20, tr!("wintools.permissions")), (25, tr!("wintools.copy_key_name")), (26, tr!("wintools.copy_data_ctrl_c")), (0, ""), (21, tr!("wintools.find_ctrl_f_2")), (22, tr!("wintools.find_next_f3_2")), (0, ""), (12, tr!("wintools.new_key")), (13, tr!("wintools.new_string")), (14, "DWORD…"), (15, "QWORD…"), (16, tr!("wintools.new_multi_string")), (17, tr!("wintools.new_expandable_string")), (18, tr!("wintools.new_binary"))]),
            ]);
            order::mark();
        }
        WM_SIZE => {
            let (cx, cy) = client(h);
            let (top, left) = (px(26), split::left(cx));
            place(PATH.get() as HWND, 0, 0, cx, top);
            place(tree_h(), 0, top, left, cy - top);
            place(list_h(), left + split::gap(), top, cx - left - split::gap(), cy - top);
        }
        WM_NOTIFY => {
            let (id, code) = notification(lp);
            if id == 2 && code == TVN_GETDISPINFOW {
                let item = unsafe { &mut (*(lp as *mut NMTVDISPINFOW)).item };
                if item.mask & TVIF_CHILDREN != 0 {
                    item.cChildren = reg::has_subkeys(&readable(&path_of(item.hItem))) as i32;
                }
            } else if id == 2 && (code == TVN_SELCHANGEDW || code == TVN_ITEMEXPANDINGW) {
                let n = unsafe { &*(lp as *const NMTREEVIEWW) };
                if code == TVN_SELCHANGEDW {
                    show_values();
                } else if n.action == TVE_EXPAND {
                    fill_children(n.itemNew.hItem);
                }
            } else if id == 3 && code == NM_DBLCLK {
                edit_value(h);
            } else if id == 3 && code == LVN_KEYDOWN {
                let key = unsafe { (*(lp as *const NMLVKEYDOWN)).wVKey };
                match key {
                    VK_DELETE => delete(h),
                    VK_RETURN => edit_value(h),
                    _ => {}
                }
            } else if id == 3 && code == LVN_COLUMNCLICK {
                order::clicked(unsafe { (*(lp as *const NMLISTVIEW)).iSubItem } as usize);
            } else if id == 2 && code == TVN_KEYDOWN && unsafe { (*(lp as *const NMTVKEYDOWN)).wVKey } == VK_DELETE {
                delete(h);
            }
        }
        _ if split::mouse(h, msg, wp, lp) => return 1,
        WM_CONTEXTMENU if [tree_h(), list_h()].contains(&(wp as HWND)) => context::open(h, wp as HWND, lp),
        // menu and keys only: a control with the same id (the path field, the details box) sends WM_COMMAND too
        WM_COMMAND if lp == 0 => match wp & 0xffff {
            1 => last::elevate(h),
            2 => refresh::all(),
            10 => edit_value(h),
            11 => delete(h),
            12 => new_key(h),
            13 => new_value(h, 1),
            14 => new_value(h, 4),
            15 => new_value(h, 11),
            16 => new_value(h, 7),
            17 => new_value(h, 2),
            18 => new_value(h, 3),
            3 => import(h),
            4 => export(h),
            19 => rename(h),
            20 => {
                let (item, path) = current();
                if item != 0 {
                    crate::regperm::dialog(h, &path);
                }
            }
            21 => find(h, true),
            22 => find(h, false),
            23 => {
                STOP.store(true, Ordering::Relaxed);
                address::restore();
            }
            24 => address::focus(),
            25 => context::copy_name(),
            26 => context::copy_data(h),
            27 => context::copy(h),
            _ => {}
        },
        FOUND => {
            let (search, hit) = *unsafe { Box::from_raw(lp as *mut (Search, Option<crate::regsearch::Hit>)) };
            BUSY.set(false);
            match hit {
                Some((path, value)) => {
                    SEARCH.set(Some(search));
                    go_to(&path, value.as_deref());
                }
                None => {
                    // stopped: keep the place for "find next"; finished: forget it
                    let stopped = STOP.load(Ordering::Relaxed);
                    SEARCH.set(stopped.then_some(search));
                    show_values();
                    if !stopped {
                        info(h, tr!("wintools.finished_searching_the_registry"));
                    }
                }
            }
        }
        WM_DESTROY => {
            last::keep();
            unsafe { PostQuitMessage(0) }
        }
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

pub fn run() {
    let h = window("wintools-regedit", tr!("wintools.registry_editor"), 960, 600, proc, MAIN, 0);
    keep_focus(h);
    last::open();
    crate::gui::run(h, &[(false, VK_F5, 2), (true, b'F' as u16, 21), (true, b'L' as u16, 24), (true, b'C' as u16, 27), (false, VK_F3, 22), (false, VK_ESCAPE, 23), (false, VK_F2, 19)]);
}

#[cfg(test)]
mod tests {
    use super::value::{listed, parse, preview, show};

    #[test]
    fn typed_values_round_trip() {
        for (ty, s) in [(1, "a b"), (2, "%TEMP%\\x"), (7, "a"), (7, ""), (4, "0x1f"), (11, "0xffffffffff"), (3, "00 ff 10")] {
            assert_eq!(show(ty, &parse(ty, s).unwrap()), s);
        }
        assert_eq!(show(7, &parse(7, "a\r\nb").unwrap()), "a|b");
        assert_eq!(parse(4, "10"), Some(vec![10, 0, 0, 0]));
        assert_eq!(parse(4, "0x100000000"), None);
        assert_eq!(parse(3, "abc"), None);
        assert_eq!(parse(3, "ёё"), None);
    }

    #[test]
    fn the_list_tells_numbers_in_decimal_too() {
        assert_eq!(listed(4, &4_294_967_295u32.to_le_bytes()), "0xffffffff (4294967295)");
        assert_eq!(listed(11, &90u64.to_le_bytes()), "0x5a (90)");
        assert_eq!(listed(4, &[1, 2]), "01 02"); // damaged: not a number
        assert_eq!(listed(1, &parse(1, "0x10|a").unwrap()), "0x10|a");
        assert_eq!(listed(7, &parse(7, "a\r\nb").unwrap()), "a b");
    }

    #[test]
    fn preview_is_the_start_of_show() {
        let bytes: Vec<u8> = (0..5000u32).map(|i| (i * 37) as u8).collect();
        let text: Vec<u8> = "aé😀|b\0c\0\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        for n in [0, 1, 2, 4, 8, 99, 100, 101, 102, 300, 5000] {
            for ty in [0, 3, 4, 8, 11] {
                for max in [0, 1, 2, 3, 299, 300, 301] {
                    assert_eq!(preview(ty, &bytes[..n], max), show(ty, &bytes[..n]).chars().take(max).collect::<String>(), "{ty} {n} {max}");
                }
            }
        }
        for ty in [1, 2, 7] {
            assert_eq!(preview(ty, &text, 3), show(ty, &text).chars().take(3).collect::<String>());
        }
        assert_eq!(show(3, &[0x0a, 0xff, 0x10]), "0a ff 10");
        assert_eq!(preview(3, &vec![0xab; 1 << 20], 300).len(), 300);
    }
}
