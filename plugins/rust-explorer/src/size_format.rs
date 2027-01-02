//! The Details Size column can show rounded-up kilobytes instead of auto-scaled units.
//! File sizes, sorting, the Details pane, tooltips, status bar and drive capacity remain unchanged.
use super::*;
use std::sync::OnceLock;

static KB: AtomicBool = AtomicBool::new(false);

pub(crate) fn on() -> bool { KB.load(Relaxed) }

fn parse(value: &str) -> bool { value.trim() == "kb" }

fn formatted(bytes: u64, kb: bool) -> String {
    if kb { format!("{} KB", bytes.div_ceil(1024)) } else { size_text(bytes) }
}

pub(crate) fn details(bytes: u64) -> String { formatted(bytes, on()) }

fn file() -> std::io::Result<PathBuf> {
    env::var_os("APPDATA").map(PathBuf::from).filter(|p| p.is_absolute())
        .map(|p| p.join("rust-explorer").join("size-format.txt"))
        .ok_or_else(|| std::io::ErrorKind::NotFound.into())
}

pub(super) fn reload() -> bool {
    let kb = file().and_then(fs::read_to_string).is_ok_and(|s| parse(&s));
    KB.swap(kb, Relaxed) != kb
}

fn msg() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w("WinRustExplorerSizeFormat").as_ptr()) })
}

pub(super) fn changed(m: u32) -> bool { m >= 0xc000 && m == msg() && reload() }

pub(super) fn repaint() {
    let list = ST.with_borrow(|st| st.main_list);
    if !list.is_null() && !desk() {
        unsafe {
            ui::measure_columns(list, true);
            InvalidateRect(list, ptr::null(), 0);
        }
    }
}

pub(super) fn toggle(h: HWND) {
    let next = !on();
    let value = if next { b"kb\n".as_slice() } else { b"auto\n".as_slice() };
    if let Err(e) = file().and_then(|path| winrust_common::style::write_atomic_bytes(&path, value)) {
        warn(h, &e.to_string());
        return;
    }
    KB.store(next, Relaxed);
    repaint();
    let m = msg();
    if m != 0 { unsafe { PostMessageW(HWND_BROADCAST, m, 0, 0); } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kb_is_opt_in_and_unknown_settings_use_auto() {
        for s in ["", "auto", "invalid"] { assert!(!parse(s)); }
        assert!(parse("kb\r\n"));
        for b in [0, 1, 1024, 1025, 29 << 20, 3 << 30, u64::MAX] {
            assert_eq!(formatted(b, false), size_text(b));
        }
    }

    #[test]
    fn kb_distinguishes_sizes_that_auto_rounds_together() {
        let a = 29 << 20;
        let b = a + 1024;
        assert_eq!(formatted(a, false), formatted(b, false));
        assert_eq!(formatted(a, true), "29696 KB");
        assert_eq!(formatted(b, true), "29697 KB");
        assert_eq!(formatted(0, true), "0 KB");
        assert_eq!(formatted(1, true), "1 KB");
        assert_eq!(formatted(1024, true), "1 KB");
        assert_eq!(formatted(1025, true), "2 KB");
        assert_eq!(formatted(u64::MAX, true), "18014398509481984 KB");
    }
}
