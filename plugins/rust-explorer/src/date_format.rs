//! File Explorer's date display preference. Sorting and grouping use the original timestamps.
use super::*;
use std::sync::{OnceLock, atomic::AtomicU8};
pub(crate) use winrust_common::file_text::DateFormat as Format;
use winrust_common::file_text::ABSOLUTE;

pub(super) const FIRST: usize = viewmode::CHECKS + 1;
pub(super) const LAST: usize = FIRST + 3; // toggle Today / Yesterday separately from the order
static FORMAT: AtomicU8 = AtomicU8::new(0);

fn picked(now: Format, id: usize) -> Option<Format> {
    match id {
        LAST => Some(Format(now.0 ^ ABSOLUTE)),
        FIRST..LAST => Some(Format((now.0 & ABSOLUTE) | (id - FIRST) as u8)),
        _ => None,
    }
}

pub(crate) fn current() -> Format { Format(FORMAT.load(Relaxed)) }

pub(super) fn reload() -> bool {
    let v = Format::load();
    FORMAT.swap(v.0, Relaxed) != v.0
}

fn msg() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w("WinRustExplorerDateFormat").as_ptr()) })
}

pub(super) fn changed(m: u32) -> bool { m >= 0xc000 && m == msg() && reload() }

pub(super) fn repaint() {
    let list = ST.with_borrow(|st| st.list);
    if !list.is_null() && !desk() {
        unsafe {
            ui::measure_columns(list, true);
            InvalidateRect(list, ptr::null(), 0);
        }
        details::refresh();
    }
}

pub(super) fn pick(h: HWND, id: usize) {
    let Some(next) = picked(current(), id) else { return };
    if next == current() { return; }
    if let Err(e) = Format::file().and_then(|path| winrust_common::style::write_atomic_bytes(&path, next.text().as_bytes())) {
        warn(h, &e.to_string());
        return;
    }
    FORMAT.store(next.0, Relaxed);
    repaint();
    let m = msg();
    if m != 0 { unsafe { PostMessageW(HWND_BROADCAST, m, 0, 0); } }
}

pub(super) unsafe fn append(m: HMENU) {
    let now = current();
    unsafe {
        let sub = CreatePopupMenu();
        if sub.is_null() { return; }
        for (i, label) in ["2026-12-27", "27.12.2026", "12/27/2026"].iter().enumerate() {
            menu::item(sub, FIRST + i, "", label, now.index() == i);
        }
        menu::sep(sub);
        menu::item(sub, LAST, "", tr!("rust_explorer.today_yesterday"), now.relative());
        menu::submenu(m, "\u{E787}", tr!("rust_explorer.date_format"), sub);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::SYSTEMTIME;

    #[test]
    fn each_menu_order_retains_time_and_relative_choice() {
        let stamp = SYSTEMTIME { wYear: 2026, wMonth: 11, wDay: 8, wHour: 3, wMinute: 7, ..Default::default() };
        const { assert!(FIRST > viewmode::CHECKS && LAST < ownstyle::FIRST); }
        for (i, expected) in ["2026-11-08 03:07", "08.11.2026 03:07", "11/08/2026 03:07"].iter().enumerate() {
            let f = picked(Format::default(), FIRST + i).unwrap();
            let abs = picked(f, LAST).unwrap();
            for choice in [f, abs] {
                assert_eq!(choice.display(&stamp), *expected);
                assert_eq!(Format::parse(&choice.text()), choice);
            }
            assert!(f.relative() && !abs.relative());
            assert_eq!(picked(abs, LAST), Some(f));
            assert!(!picked(abs, FIRST).unwrap().relative());
        }
    }

    #[test]
    fn other_menu_items_pick_no_format() {
        assert_eq!(picked(Format::default(), viewmode::CHECKS), None);
        assert_eq!(picked(Format::default(), ownstyle::FIRST), None);
    }
}
