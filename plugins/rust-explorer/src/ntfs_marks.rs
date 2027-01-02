//! rust-explorer: the NTFS marks of an item — compressed and encrypted — that colour its name.
//!
//! Windows Explorer paints compressed files and folders in blue and encrypted ones in green. The marks are
//! bits of the attribute word every listing already reads (`FILE_ATTRIBUTE_COMPRESSED`, `FILE_ATTRIBUTE_ENCRYPTED`),
//! so filling them into a row costs no extra call. Only NTFS sets these bits: FAT, exFAT and shares that
//! do not report them simply carry no mark and keep their usual colour.
//!
//! The properties dialog is the one place that changes the marks without touching the file's time or size,
//! so the poll never catches it: the paths whose properties were asked are remembered in `WATCHED`, and when
//! the window gets focus back `take_marks` reads exactly those rows again and repaints the ones that changed.
//!
//! The colouring is a View menu switch, off by default like the fitted columns and the coloured pane icons:
//! the marks stay in the rows, only the painting asks `shown()`.

use crate::*;
use std::cell::RefCell;
use std::sync::OnceLock;

thread_local! {
    static WATCHED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// The properties of these paths were just asked: re-read their marks when the window gets focus back.
pub(crate) fn watch(paths: &[PathBuf]) { WATCHED.set(paths.to_vec()); }

/// Re-reads the marks of the watched rows where the window shows them and repaints the ones that changed.
/// A small batch on the UI thread: the properties dialog leaves at most a screenful of paths behind.
pub(crate) unsafe fn take_marks() { unsafe {
    let paths = WATCHED.take();
    let list = ST.with_borrow(|st| st.list);
    if paths.is_empty() || list.is_null() || in_use(list) { return; } // not the moment to change rows
    let changed = ST.with_borrow_mut(|st| {
        let dir = st.dir.clone();
        let watched = |p: &PathBuf| paths.iter().any(|w| pins::same_path(w, p));
        for r in st.hidden.iter_mut().flatten() {
            let p = exact::row_path(&dir, &r.name);
            if watched(&p) { r.ntfs = state(exact::metadata(&p).map_or(0, |m| m.file_attributes())); }
        }
        let mut changed = Vec::new();
        for (i, r) in st.rows.iter_mut().enumerate() {
            let p = exact::row_path(&dir, &r.name);
            if r.hdr || !watched(&p) { continue; }
            let mark = state(exact::metadata(&p).map_or(0, |m| m.file_attributes()));
            if r.ntfs != mark { r.ntfs = mark; changed.push(i); }
        }
        changed
    });
    for &i in &changed { put(list, LVM_REDRAWITEMS, i, i as isize); }
}}

/// `FILE_ATTRIBUTE_COMPRESSED` (0x800): the file or folder is compressed on disk.
pub(crate) const ATTR_COMPRESSED: u32 = 0x0000_0800;
/// `FILE_ATTRIBUTE_ENCRYPTED` (0x4000): the file or folder is encrypted (EFS).
pub(crate) const ATTR_ENCRYPTED: u32 = 0x0000_4000;

pub(crate) const NONE: u8 = 0; // no mark: the name keeps its usual colour
pub(crate) const COMPRESSED: u8 = 1; // painted blue, as Explorer does
pub(crate) const ENCRYPTED: u8 = 2; // painted green, as Explorer does; wins when both marks are set

/// The mark of the bits of `std::os::windows::fs::MetadataExt::file_attributes`: an item that is compressed
/// and encrypted at once shows as encrypted, the way Explorer colours it.
pub(crate) fn state(attrs: u32) -> u8 {
    if attrs & ATTR_ENCRYPTED != 0 { ENCRYPTED } else if attrs & ATTR_COMPRESSED != 0 { COMPRESSED } else { NONE }
}

/// The name colour of a marked row, as Explorer colours it: blue for compressed, green for encrypted,
/// deep on light surfaces and bright on dark ones so every style stays readable. None: keep the usual colour.
pub(crate) fn ink(st: u8, light: bool) -> Option<u32> {
    use winrust_common::style::rgb;
    Some(match st {
        COMPRESSED => if light { rgb(0, 96, 176) } else { rgb(96, 165, 250) },
        ENCRYPTED => if light { rgb(0, 112, 52) } else { rgb(96, 200, 128) },
        _ => return None,
    })
}

// The View menu switch ("Compressed and encrypted files in color"), off by default: the marker file of
// %APPDATA%\rust-explorer, the same pattern as ui/fitted.rs and ui/nav_icons.rs keep.

const FILE: &str = "ntfs-marks";

static ON: AtomicBool = AtomicBool::new(false);
static INIT: OnceLock<()> = OnceLock::new();

fn dir() -> PathBuf { PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join("rust-explorer") }

fn load_in(dir: &Path) -> bool { dir.join(FILE).exists() }

fn set_in(dir: &Path, on: bool) {
    let p = dir.join(FILE);
    if on {
        let _ = fs::create_dir_all(dir);
        let _ = fs::write(p, "1");
    } else {
        let _ = fs::remove_file(p);
    }
}

/// The View menu switch is on: the marks of compressed and encrypted names are painted.
pub(crate) fn shown() -> bool {
    INIT.get_or_init(|| ON.store(load_in(&dir()), Relaxed));
    ON.load(Relaxed)
}

/// The name colour of a row marked `st` with the switch honoured: while it is off the row keeps its usual colour.
pub(crate) fn shown_ink(st: u8, light: bool) -> Option<u32> { ink_checked(shown(), st, light) }

fn ink_checked(on: bool, st: u8, light: bool) -> Option<u32> { on.then_some(st).and_then(|s| ink(s, light)) }

/// Flips the switch, persists it and repaints the main list, so the colours appear or disappear at once.
pub(crate) fn toggle() {
    let next = !shown();
    ON.store(next, Relaxed);
    set_in(&dir(), next);
    let main = ST.with_borrow(|st| st.main_list);
    unsafe { InvalidateRect(main, ptr::null(), 0) };
}

pub(crate) fn label() -> &'static str {
    tr!("rust_explorer.compressed_and_encrypted_files_in_color")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_items_carry_no_mark() {
        // plain, archive, archive+directory, archive+reparse point
        for attrs in [0, 0x20, 0x20 | 0x10, 0x20 | 0x400] {
            assert_eq!(state(attrs), NONE);
        }
    }

    #[test]
    fn the_two_marks_are_told_apart() {
        assert_eq!(state(ATTR_COMPRESSED), COMPRESSED);
        assert_eq!(state(ATTR_ENCRYPTED), ENCRYPTED);
        // the marks sit among the other bits of a real attribute word: Archive | Compressed, Archive | Encrypted
        assert_eq!(state(0x20 | ATTR_COMPRESSED), COMPRESSED);
        assert_eq!(state(0x20 | ATTR_ENCRYPTED), ENCRYPTED);
    }

    #[test]
    fn encrypted_wins_when_an_item_is_both() {
        assert_eq!(state(ATTR_COMPRESSED | ATTR_ENCRYPTED), ENCRYPTED);
    }

    #[test]
    fn the_inks_follow_the_mark_and_the_surface() {
        use winrust_common::style::rgb;
        assert_eq!(ink(COMPRESSED, true), Some(rgb(0, 96, 176)));
        assert_eq!(ink(ENCRYPTED, true), Some(rgb(0, 112, 52)));
        assert_eq!(ink(COMPRESSED, false), Some(rgb(96, 165, 250)));
        assert_eq!(ink(ENCRYPTED, false), Some(rgb(96, 200, 128)));
        assert_eq!(ink(NONE, true), None);
        assert_eq!(ink(NONE, false), None);
    }

    #[test]
    fn the_switch_hides_the_marks_while_it_is_off() {
        assert_eq!(ink_checked(false, COMPRESSED, true), None);
        assert_eq!(ink_checked(false, ENCRYPTED, false), None);
        assert_eq!(ink_checked(true, COMPRESSED, true), ink(COMPRESSED, true));
        assert_eq!(ink_checked(true, ENCRYPTED, false), ink(ENCRYPTED, false));
    }
}
