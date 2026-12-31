#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use super::nav_pins::NAV;
use std::cell::{Cell, RefCell};
pub(crate) use winrust_common::drives::{Drive, capacity, inventory_fast as drive_inventory_fast, own_icon, stock_icon};

/// The installed Linux distributions, from the registry: asking the \\wsl.localhost share would start them.
pub(crate) fn wsl_distros() -> Vec<String> {
    use windows_sys::Win32::System::Registry::*;
    const LXSS: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";
    let (mut out, mut k) = (vec![], ptr::null_mut());
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, w(LXSS).as_ptr(), 0, KEY_READ, &mut k) != 0 { return out; }
        for i in 0.. {
            let (mut name, mut n) = ([0u16; 64], 64u32);
            if RegEnumKeyExW(k, i, name.as_mut_ptr(), &mut n, ptr::null(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) != 0 { break; }
            let key = format!(r"HKCU\{LXSS}\{}", String::from_utf16_lossy(&name[..n as usize]));
            out.extend(winrust_common::reg::get_text(&key, "DistributionName").filter(|d| !d.starts_with("docker-desktop")));
        }
        RegCloseKey(k);
    }
    out
}

thread_local! {
    pub(crate) static DRIVES: RefCell<Vec<Drive>> = const { RefCell::new(Vec::new()) };
    pub(crate) static DEVICES: RefCell<Vec<crate::sh::PortableDevice>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn devices_label() -> &'static str {
    tr!("rust_explorer.devices")
}

pub(crate) fn portable_kind_label() -> &'static str {
    tr!("rust_explorer.portable_device")
}

pub(crate) fn device_icon(path: &Path) -> Option<i32> {
    DEVICES.with_borrow(|devs| devs.iter().find(|d| d.path == path).map(|d| d.icon))
}

pub(crate) fn has_device(path: &Path) -> bool {
    path.as_os_str() == crate::sh::PORTABLE || DEVICES.with_borrow(|devs| devs.iter().any(|d| path.starts_with(&d.path)))
}

pub(crate) fn portable_crumbs(dir: &Path) -> Option<Vec<(String, PathBuf)>> {
    let rest = dir.strip_prefix(crate::sh::PORTABLE).ok()?;
    let mut out = vec![(crate::pc_label().into(), PathBuf::from(THIS_PC))];
    if rest.as_os_str().is_empty() {
        out.push((devices_label().into(), PathBuf::from(crate::sh::PORTABLE)));
        return Some(out);
    }
    let mut acc = PathBuf::from(crate::sh::PORTABLE);
    for c in rest.components() {
        acc.push(c.as_os_str());
        out.push((c.as_os_str().to_string_lossy().into_owned(), acc.clone()));
    }
    Some(out)
}

/// Runs off the UI thread: besides the drives it reads which of them can be ejected, for the menu.
pub(crate) fn drive_inventory() -> Vec<Drive> {
    let (mut probed_mask, mut eject_mask) = (0u32, 0u32);
    let drives = winrust_common::drives::inventory(true);
    for letter in drives.iter().map(|d| d.root.as_bytes()[0]) {
        let bit = 1u32 << (letter - b'A');
        probed_mask |= bit;
        if crate::context_menus::eject::probe_drive_ejectable(letter as char) { eject_mask |= bit; }
    }
    crate::context_menus::eject::set_cached_masks(probed_mask, eject_mask);
    drives
}

/// What a drive's capacity looks like: the sizes in words, and the bar. Every program that writes anything moves the free
/// space, and most of the time none of this changes.
fn shown(cap: (u64, u64)) -> (String, String, String, u128) {
    (size_text(cap.0), size_text(cap.1), free_text(cap), cap.0 as u128 * 1000 / cap.1.max(1) as u128)
}

/// Takes the new capacity of each drive that had one, if it looks different; true if any does. A drive without one is not
/// asked: a network share can stall the UI, and an empty reader gets its own refresh when a card goes in. A failed read keeps
/// the old value.
fn update_capacity(drives: &mut [Drive], read: impl Fn(&str) -> Option<(u64, u64)>) -> bool {
    let mut changed = false;
    for d in drives.iter_mut().filter(|d| d.cap.is_some()) {
        if let Some(cap) = read(&d.root).filter(|&c| d.cap != Some(c) && d.cap.map(shown) != Some(shown(c))) {
            d.cap = Some(cap);
            changed = true;
        }
    }
    changed
}

/// Free space moves while the window is open (#1746): reads it again for the drive rows and the left pane.
/// True if something changed, so that the caller repaints the list.
pub(crate) fn refresh_capacity() -> bool {
    if !DRIVES.with_borrow_mut(|drives| update_capacity(drives, capacity)) { return false; }
    NAV.with_borrow_mut(|nav| {
        for it in nav.iter_mut().filter(|it| it.cap.is_some()) {
            if let Some((_, _, cap)) = it.path.to_str().and_then(drive_info) { it.cap = cap; }
        }
    });
    nav_dirty();
    true
}

/// The icon a drive row shows: its own, else the stock icon of its kind (both looked up once, in drive_inventory).
pub(crate) fn drive_icon(d: &Drive) -> i32 { d.sys }

/// Cached system image-list index for a drive or portable device row in This PC; -1 when unknown.
pub(crate) fn drive_row_icon(root: &str) -> i32 {
    DRIVES.with_borrow(|drives| drives.iter().find(|d| d.root == root).map(drive_icon))
        .or_else(|| DEVICES.with_borrow(|devs| devs.iter().find(|d| d.path.to_str() == Some(root)).map(|d| d.icon)))
        .unwrap_or(-1)
}

/// Re-resolves cached drive icon indices in `DRIVES` after a Shell association/image-list update
/// without querying network shares (which could stall on an offline server).
pub(crate) fn refresh_drive_icons() {
    let mut changed = false;
    DRIVES.with_borrow_mut(|drives| {
        for d in drives.iter_mut() {
            let sys = if d.icon == SIID_DRIVENET {
                stock_icon(d.icon)
            } else {
                let own = own_icon(&w(&d.root));
                if own >= 0 { own } else { stock_icon(d.icon) }
            };
            if sys >= 0 && d.sys != sys {
                d.sys = sys;
                changed = true;
            }
        }
    });
    if changed { nav_dirty(); }
}

/// The system image list's small icons (the same list the file list draws from).
pub(crate) fn small_icons() -> isize {
    thread_local! { static IL: Cell<isize> = const { Cell::new(0) }; }
    if IL.get() == 0 {
        let mut fi: SHFILEINFOW = unsafe { std::mem::zeroed() };
        IL.set(unsafe { SHGetFileInfoW(w("C:\\").as_ptr(), 0, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_SMALLICON) } as isize);
    }
    IL.get()
}

pub fn drive_rows() -> Vec<Row> {
    let mut out: Vec<Row> = DRIVES.with_borrow(|drives| drives.iter().map(|d| {
        Row { avail: 0, display_date: None, name: d.root.clone(), dir: true, size: 0, time: 0, created: 0, duration: None, icon: drive_icon(d), thumb: -1, hdr: false, grp: -1 }
    }).collect());
    DEVICES.with_borrow(|devs| {
        for d in devs {
            out.push(Row { avail: 0, display_date: None, name: d.path.to_string_lossy().into_owned(), dir: true, size: 0, time: 0, created: 0, duration: None, icon: d.icon, thumb: -1, hdr: false, grp: -1 });
        }
    });
    out
}

/// Title, kind and (free, total) bytes of the drive or portable device `root`, from the last inventory.
pub(crate) fn drive_info(root: &str) -> Option<(String, &'static str, Option<(u64, u64)>)> {
    DRIVES.with_borrow(|drives| drives.iter().find(|d| d.root == root).map(|d| (d.title.clone(), d.kind, d.cap)))
        .or_else(|| DEVICES.with_borrow(|devs| devs.iter().find(|d| d.path.to_str() == Some(root)).map(|d| (d.name.clone(), portable_kind_label(), None))))
}

/// Classify from the sidebar's inventory without asking the filesystem again.
pub(crate) fn known_local_drive(letter: u8) -> bool {
    DRIVES.with_borrow(|drives| drives.iter().any(|d| d.root.as_bytes()[0].eq_ignore_ascii_case(&letter) && d.icon != SIID_DRIVENET))
}

pub fn drive_text(root: &str, column: i32) -> String {
    if let Some(s) = DRIVES.with_borrow(|drives| drives.iter().find(|d| d.root == root).map(|d| match column {
        0 => d.title.clone(),
        1 => d.cap.map_or_else(String::new, |(free, _)| size_text(free)),
        2 => d.kind.into(),
        3 => d.cap.map_or_else(String::new, |(_, total)| size_text(total)),
        _ => String::new(),
    })) {
        return s;
    }
    DEVICES.with_borrow(|devs| devs.iter().find(|d| d.path.to_str() == Some(root)).map_or_else(String::new, |d| match column {
        0 => d.name.clone(),
        2 => portable_kind_label().into(),
        _ => String::new(),
    }))
}

/// Not a folder: the left-pane row that opens the "Map network drive" dialog.
pub const MAPDRIVE: &str = "::mapdrive";
/// Not a folder either: the row that folds and unfolds the labelled folders below it.
pub const FAVORITES: &str = "::favorites";
/// Rows below "Favorites"; no other row has this glyph.
pub(crate) const FAVORITE_GLYPH: &str = "\u{E735}";
/// A row of the pane that is no folder: nothing can be dropped on it and it has no menu.
pub fn command_row(p: &Path) -> bool { p.as_os_str() == MAPDRIVE || p.as_os_str() == SAVENET || p.as_os_str() == RECENT || p.as_os_str() == FAVORITES }

/// Whether a left-pane row can be opened in a new tab (middle click): section headings, command rows and Recycle Bin cannot.
pub(crate) fn can_open_nav_in_tab(p: &Path) -> bool {
    !p.as_os_str().is_empty() && !command_row(p) && !crate::is_bin(p)
}

pub fn nav_path(i: usize) -> Option<PathBuf> {
    NAV.with_borrow(|n| n.get(i).map(|x| x.path.clone()).filter(|p| !p.as_os_str().is_empty()))
}

pub fn nav_dirty() {
    let h = NAVWND.get() as HWND;
    if !h.is_null() { unsafe { InvalidateRect(h, ptr::null(), 0) }; }
}

#[cfg(test)]
mod capacity_tests {
    use super::{Drive, update_capacity};

    fn drive(root: &str, cap: Option<(u64, u64)>) -> Drive {
        Drive { root: root.into(), title: String::new(), kind: "", cap, icon: 0, sys: -1 }
    }

    #[test]
    fn only_drives_with_a_capacity_are_read_again() {
        let mut drives = vec![drive("C:\\", Some((50, 100))), drive("N:\\", None)];
        assert!(update_capacity(&mut drives, |root| { assert_eq!(root, "C:\\"); Some((40, 100)) }));
        assert_eq!((drives[0].cap, drives[1].cap), (Some((40, 100)), None));
        assert!(!update_capacity(&mut drives, |_| Some((40, 100)))); // the same: nothing to repaint
        assert!(!update_capacity(&mut drives, |_| None)); // a failed read keeps what is shown
        assert_eq!(drives[0].cap, Some((40, 100)));
    }

    #[test]
    fn a_few_bytes_that_no_text_shows_are_no_change() {
        const GB: u64 = 1 << 30;
        let mut drives = vec![drive("C:\\", Some((50 * GB, 100 * GB)))];
        assert!(!update_capacity(&mut drives, |_| Some((50 * GB + 4096, 100 * GB))));
        assert!(update_capacity(&mut drives, |_| Some((49 * GB, 100 * GB))));
    }
}

#[cfg(test)]
mod nav_tab_tests {
    use super::{FAVORITES, MAPDRIVE, can_open_nav_in_tab};
    use std::path::{Path, PathBuf};

    #[test]
    fn navigable_sidebar_rows_can_open_in_a_new_tab() {
        for p in [
            r"C:\Users\me",
            r"C:\Users\me\Desktop",
            r"C:\Users\me\OneDrive",
            r"C:\",
            r"Z:\",
            r"\\wsl.localhost\Ubuntu\",
            r"\\server\share",
            crate::THIS_PC,
            crate::HOME,
            crate::sh::PORTABLE,
        ] {
            assert!(can_open_nav_in_tab(Path::new(p)), "expected tab-openable: {p}");
        }
    }

    #[test]
    fn non_tab_sidebar_rows_are_rejected() {
        for p in ["", MAPDRIVE, FAVORITES, crate::ui::RECENT, crate::BIN] {
            assert!(!can_open_nav_in_tab(Path::new(p)), "expected non-tab row: {p}");
        }
        assert!(!can_open_nav_in_tab(&Path::new(r"C:\Users\me\Desktop").join(crate::BIN)));
    }

    #[test]
    fn portable_devices_appear_in_this_pc_without_polluting_drive_letters() {
        let phone = PathBuf::from(crate::sh::PORTABLE).join("XPLORE 6");
        super::DRIVES.set(vec![super::Drive { root: r"C:\".into(), title: "System (C:)".into(), kind: "Local disk", cap: None, icon: super::SIID_DRIVEFIXED, sys: 7 }]);
        super::DEVICES.set(vec![crate::sh::PortableDevice { name: "XPLORE 6".into(), path: phone.clone(), icon: 50 }]);

        let rows = super::drive_rows();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].name, phone.to_string_lossy());
        assert_eq!(rows[1].icon, 50);
        assert_eq!(super::drive_text(&rows[1].name, 0), "XPLORE 6");
        assert_eq!(super::drive_text(&rows[1].name, 2), super::portable_kind_label());
        assert_eq!(super::drive_info(&rows[1].name).map(|(n, _, c)| (n, c)), Some(("XPLORE 6".into(), None)));
        assert_eq!(super::device_icon(&phone), Some(50));
        assert!(super::has_device(&phone.join("Internal storage")));
        assert!(!super::has_device(&PathBuf::from(crate::sh::PORTABLE).join("Other")));
        assert!(!super::known_local_drive(b'P'));
        assert_eq!(crate::exact::row_path(Path::new(crate::THIS_PC), &rows[1].name), phone);
        assert_eq!(crate::up_target(&phone.join("Internal storage")), Some(phone.clone()));
        assert_eq!(crate::up_target(&phone), Some(PathBuf::from(crate::THIS_PC)));
        assert_eq!(crate::up_target(Path::new(crate::sh::PORTABLE)), Some(PathBuf::from(crate::THIS_PC)));
        let crumbs = crate::ui::crumbs_of(&phone.join("Internal storage"));
        assert_eq!(crumbs.len(), 3);
        assert_eq!(crumbs[0].1, PathBuf::from(crate::THIS_PC));
        assert_eq!(crumbs[1], ("XPLORE 6".into(), phone.clone()));
        assert_eq!(crumbs[2], ("Internal storage".into(), phone.join("Internal storage")));

        super::DRIVES.take();
        super::DEVICES.take();
    }
}
