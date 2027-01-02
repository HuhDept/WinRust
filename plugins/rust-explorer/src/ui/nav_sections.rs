#![allow(unsafe_op_in_unsafe_fn)]
//! The three sections of the left pane — Quick access, Drives and Network: each heading folds its rows on a click.
//! Drives and Network remember their folded state across restarts; Quick access and Devices remain window-local.
use super::*;
use super::nav_pins::NAV;
use std::cell::Cell;
use std::path::PathBuf;

mod save;
pub(crate) use save::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section { Quick, Drives, Devices, Network }

thread_local! {
    static FOLDED: Cell<u8> = Cell::new(fold_dir().map(|dir| read_saved_folds(&dir)).unwrap_or(0));
    static DRIVES_SCAN: Cell<u32> = const { Cell::new(0) };
    static DRIVES_IN_FLIGHT: Cell<bool> = const { Cell::new(false) };
    static DRIVES_RESCAN: Cell<bool> = const { Cell::new(false) };
    static PORTABLE_SCAN: Cell<u32> = const { Cell::new(0) };
    static PORTABLE_IN_FLIGHT: Cell<bool> = const { Cell::new(false) };
    static PORTABLE_RESCAN: Cell<bool> = const { Cell::new(false) };
}

fn bit(s: Section) -> u8 { 1 << s as u8 }

fn with_fold(mask: u8, s: Section, folded: bool) -> u8 {
    if folded { mask | bit(s) } else { mask & !bit(s) }
}

fn fold_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").filter(|p| !p.is_empty()).map(|p| PathBuf::from(p).join("WinRust"))
}

fn fold_marker(dir: &std::path::Path, s: Section) -> Option<PathBuf> {
    Some(dir.join(match s {
        Section::Drives => "nav-drives-folded",
        Section::Network => "nav-network-folded",
        _ => return None,
    }))
}

fn read_saved_folds(dir: &std::path::Path) -> u8 {
    [Section::Drives, Section::Network].into_iter().fold(0, |mask, s| {
        with_fold(mask, s, fold_marker(dir, s).is_some_and(|p| p.is_file()))
    })
}

/// Separate markers preserve independent choices, even when two windows write different sections.
fn write_saved_fold(dir: &std::path::Path, s: Section, folded: bool) -> std::io::Result<()> {
    let Some(path) = fold_marker(dir, s) else { return Ok(()) };
    if folded {
        std::fs::create_dir_all(dir)?;
        std::fs::write(path, "1")
    } else {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

/// Whether this window shows section `s` folded.
pub fn section_folded(s: Section) -> bool { FOLDED.get() & bit(s) != 0 }

/// Folds or unfolds section `s`; the caller lays the pane out again (`nav_refresh`).
pub fn set_section_folded(s: Section, folded: bool) {
    FOLDED.set(with_fold(FOLDED.get(), s, folded));
    if let Some(dir) = fold_dir() { let _ = write_saved_fold(&dir, s, folded); }
}

fn drives_label() -> &'static str { tr!("rust_explorer.drives_2") }
pub(crate) fn network_label() -> &'static str { tr!("rust_explorer.network_2") }

fn head(sec: Section, title: &str) -> NavItem {
    NavItem { title: title.into(), path: PathBuf::new(), glyph: "", cap: None, sec: Some(sec), depth: 0 }
}

fn drive_item(d: &Drive) -> NavItem {
    NavItem {
        title: d.title.clone(), path: PathBuf::from(&d.root), glyph: if d.icon == SIID_DRIVENET { "\u{E8CE}" } else { "\u{EDA2}" },
        cap: d.cap, sec: None, depth: 0,
    }
}

/// Symmetric vertical geometry for a navigation section heading row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HeadingLayout {
    pub(crate) divider_y: Option<i32>,
    pub(crate) pill_top: i32,
    pub(crate) pill_bottom: i32,
    pub(crate) text_top: i32,
    pub(crate) text_bottom: i32,
}

/// Computes symmetric vertical bounds for a section heading's hover pill, hairline divider, and label:
/// keeps the hairline strictly above the hover pill when `has_divider` is true, and centers the title
/// symmetrically inside the hover pill instead of pushing it toward the bottom edge.
pub(crate) fn heading_layout(y: i32, h: i32, has_divider: bool) -> HeadingLayout {
    let pill_top = if has_divider { y + sc(3) } else { y };
    let pill_bottom = (y + h).max(pill_top);
    let nudge = sc(1);
    HeadingLayout {
        divider_y: has_divider.then_some(y),
        pill_top,
        pill_bottom,
        text_top: pill_top - nudge,
        text_bottom: pill_bottom - nudge,
    }
}

/// Paints a section heading: hover/drop tint, the hairline above it (not above the first), its title and fold chevron.
pub(crate) unsafe fn paint_heading(dc: HDC, it: &NavItem, i: usize, y: i32, right: i32, hot: i32, pin_hot: bool, f_head: HFONT, f_chev: HFONT) {
    let drop = pin_hot && i == 0; // the Quick access heading is the drop target for pinning
    let hud = hot == i as i32;
    let hl = heading_layout(y, sc(compact::cur().nav_head), i > 0);
    if let Some(dy) = hl.divider_y {
        fill(dc, rc(sc(16), dy, right - sc(8), dy + sc(1).max(1)), pal().line, 0);
    }
    if drop || hud {
        fill(dc, rc(sc(8), hl.pill_top, right, hl.pill_bottom), pal().hover, sc(8));
    }
    let ink = if drop { pal().accent } else if hud { pal().text } else { pal().dim };
    SelectObject(dc, f_head);
    text(dc, &it.title.to_uppercase(), rc(sc(18), hl.text_top, right - sc(24), hl.text_bottom), ink, DT_LEFT);
    // a chevron at the right: a click on the heading folds or unfolds its section
    SelectObject(dc, f_chev);
    let chevron = if it.sec.is_some_and(section_folded) { "\u{E76C}" } else { "\u{E70D}" };
    text(dc, chevron, rc(right - sc(24), hl.pill_top, right - sc(4), hl.pill_bottom), ink, DT_CENTER);
}

fn build_nav(h: HWND, drives: Vec<Drive>, devices: Vec<crate::sh::PortableDevice>) {
    NAVWND.set(h as isize);
    NAVPINHOT.set(false);
    let mut v = vec![head(Section::Quick, pins::heading())];
    let mut pin_count = 0;
    if !section_folded(Section::Quick) {
        v.push(NavItem { title: crate::home_label().into(), path: PathBuf::from(crate::HOME), glyph: "\u{E80F}", cap: None, sec: None, depth: 0 });
        let (rows, count) = quick_rows();
        pin_count = count;
        v.extend(rows);
        if recent_allowed() { v.push(NavItem { title: recent_label().into(), path: RECENT.into(), glyph: "\u{E823}", cap: None, sec: None, depth: 0 }); }
        let favorites = labels::folders();
        if !favorites.is_empty() {
            let folded = labels::folded();
            v.push(NavItem { title: labels::favorites_label().into(), path: FAVORITES.into(), glyph: if folded { "\u{E76C}" } else { "\u{E70D}" }, cap: None, sec: None, depth: 0 });
            if !folded { v.extend(favorites.into_iter().map(|p| NavItem { title: label(&p), path: p, glyph: FAVORITE_GLYPH, cap: None, sec: None, depth: 0 })); }
        }
        v.push(NavItem { title: tr!("rust_explorer.recycle_bin").into(), path: PathBuf::from(crate::BIN), glyph: "\u{E74D}", cap: None, sec: None, depth: 0 });
        v.push(NavItem { title: pc_label().into(), path: THIS_PC.into(), glyph: "\u{E7F4}", cap: None, sec: None, depth: 0 });
    }
    v.push(head(Section::Drives, drives_label()));
    if !section_folded(Section::Drives) {
        for d in drives.iter().filter(|d| d.icon != SIID_DRIVENET) {
            let item = drive_item(d);
            let root = item.path.clone();
            v.push(item);
            nav_tree::append_children(&root, 1, &mut v);
        }
    }
    if !devices.is_empty() {
        v.push(head(Section::Devices, devices_label()));
        if !section_folded(Section::Devices) {
            for d in &devices {
                v.push(NavItem { title: d.name.clone(), path: d.path.clone(), glyph: "\u{E8EA}", cap: None, sec: None, depth: 0 });
            }
        }
    }
    v.push(head(Section::Network, network_label()));
    if !section_folded(Section::Network) {
        v.push(NavItem { title: tr!("rust_explorer.network_computers").into(), path: crate::NETWORK.into(), glyph: "\u{E968}", cap: None, sec: None, depth: 0 });
        for d in drives.iter().filter(|d| d.icon == SIID_DRIVENET) {
            let item = drive_item(d);
            let root = item.path.clone();
            v.push(item);
            nav_tree::append_children(&root, 1, &mut v);
        }
        for d in wsl_distros() {
            let root = PathBuf::from(format!(r"\\wsl.localhost\{d}\"));
            v.push(NavItem { path: root.clone(), title: d, glyph: "\u{E756}", cap: None, sec: None, depth: 0 });
            nav_tree::append_children(&root, 1, &mut v);
        }
        v.push(NavItem { title: tr!("rust_explorer.map_network_drive").into(), path: PathBuf::from(MAPDRIVE), glyph: "\u{E710}", cap: None, sec: None, depth: 0 });
    }
    set_save_row(&mut v, place_to_save().is_some());
    DRIVES.set(drives);
    DEVICES.set(devices);
    nav_icons::ask_again();
    PIN_COUNT.set(pin_count);
    NAV.with_borrow_mut(|n| *n = v);
}

fn refresh_portable_devices(nav_hwnd: HWND) {
    if nav_hwnd.is_null() { return; }
    let parent = unsafe { GetParent(nav_hwnd) };
    if parent.is_null() { return; }
    if PORTABLE_IN_FLIGHT.get() {
        PORTABLE_RESCAN.set(true);
        return;
    }
    PORTABLE_IN_FLIGHT.set(true);
    PORTABLE_RESCAN.set(false);
    let scan_id = PORTABLE_SCAN.get().wrapping_add(1);
    PORTABLE_SCAN.set(scan_id);
    let target = parent as isize;
    if std::thread::Builder::new().name("portable-devices".into()).spawn(move || {
        crate::sh::fetch_portable_devices(|result| {
            let _ = crate::wm::PORTABLE_DEVICES.post(target, (scan_id, result));
        });
    }).is_err() {
        PORTABLE_IN_FLIGHT.set(false);
    }
}

fn refresh_drives(nav_hwnd: HWND) {
    if nav_hwnd.is_null() { return; }
    let parent = unsafe { GetParent(nav_hwnd) };
    if parent.is_null() { return; }
    if DRIVES_IN_FLIGHT.get() {
        DRIVES_RESCAN.set(true);
        return;
    }
    DRIVES_IN_FLIGHT.set(true);
    DRIVES_RESCAN.set(false);
    let scan_id = DRIVES_SCAN.get().wrapping_add(1);
    DRIVES_SCAN.set(scan_id);
    let target = parent as isize;
    if std::thread::Builder::new().name("drive-inventory".into()).spawn(move || {
        let _com = unsafe { crate::actions::ComGuard::init_sta() };
        let drives = drive_inventory();
        let onedrive = scan_onedrive_roots();
        let _ = crate::wm::DRIVES.post(target, (scan_id, drives, onedrive));
    }).is_err() {
        DRIVES_IN_FLIGHT.set(false);
    }
}

pub fn nav_init(h: HWND) {
    let drives = DRIVES.with_borrow(|d| if d.is_empty() { drive_inventory_fast() } else { d.clone() });
    let cached = DEVICES.with_borrow(|d| d.clone());
    build_nav(h, drives, cached);
    refresh_drives(h);
    refresh_portable_devices(h);
}

/// Applies the result of a background drive-inventory and OneDrive scan on the UI thread (`WM_DRIVES`).
pub(crate) fn on_drives(main: HWND, scan_id: u32, drives: Vec<Drive>, onedrive: Vec<PathBuf>) {
    if scan_id != DRIVES_SCAN.get() { return; }
    DRIVES_IN_FLIGHT.set(false);
    let drives_changed = DRIVES.with_borrow(|prev| *prev != drives);
    let onedrive_changed = set_onedrive_roots(onedrive);
    if drives_changed || onedrive_changed {
        let nav = NAVWND.get() as HWND;
        if !nav.is_null() {
            let devices = DEVICES.with_borrow(|d| d.clone());
            build_nav(nav, drives, devices);
            nav_dirty();
        } else if drives_changed {
            DRIVES.set(drives);
        }
        if drives_changed && crate::showing_drives() {
            crate::reload_kept(main);
        }
    }
    if DRIVES_RESCAN.replace(false) {
        let nav = NAVWND.get() as HWND;
        refresh_drives(nav);
    }
}

/// Applies the result of a background portable-device scan on the UI thread (`WM_PORTABLE_DEVICES`).
pub(crate) fn on_portable_devices(
    main: HWND,
    scan_id: u32,
    result: Option<crate::sh::PortableScan>,
) {
    if scan_id != PORTABLE_SCAN.get() { return; }
    PORTABLE_IN_FLIGHT.set(false);
    if let Some((devices, pidls)) = result {
        crate::sh::hydrate_portable_items(pidls, Some(&devices));
        let changed = DEVICES.with_borrow(|prev| *prev != devices);
        if changed {
            let nav = NAVWND.get() as HWND;
            if !nav.is_null() {
                let drives = DRIVES.with_borrow(|d| d.clone());
                build_nav(nav, drives, devices);
                nav_dirty();
            } else {
                DEVICES.set(devices);
            }
            let dir = crate::cur_dir();
            if crate::showing_drives() {
                crate::reload_kept(main);
            } else if crate::sh::is_portable(&dir) && !has_device(&dir) {
                crate::load(main, crate::THIS_PC.into());
            }
        }
    }
    if PORTABLE_RESCAN.replace(false) {
        let nav = NAVWND.get() as HWND;
        refresh_portable_devices(nav);
    }
}

#[cfg(test)]
mod tests {
    use super::{Section, bit, heading_layout, with_fold, read_saved_folds, write_saved_fold};
    use crate::ui::{NAV_HEAD, sc, set_dpi};

    #[test]
    fn heading_layout_centers_label_symmetrically_and_clears_divider() {
        for dpi in [96, 144, 192, 216] {
            set_dpi(dpi);
            let h = sc(NAV_HEAD);
            let first = heading_layout(100, h, false);
            assert_eq!(first.divider_y, None);
            assert_eq!((first.pill_top, first.pill_bottom), (100, 100 + h));
            assert_eq!(first.text_bottom - first.text_top, first.pill_bottom - first.pill_top);
            assert!(first.text_top <= first.pill_top, "no downward push inside Quick access pill");

            let next = heading_layout(200, h, true);
            assert_eq!(next.divider_y, Some(200));
            assert!(next.pill_top >= 200 + sc(1).max(1), "hairline stays cleanly above hover pill");
            assert_eq!(next.pill_bottom, 200 + h);
            assert_eq!(next.text_bottom - next.text_top, next.pill_bottom - next.pill_top);
        }
        set_dpi(96);
    }

    #[test]
    fn sections_fold_independently() {
        let mut mask = 0;
        let sections = [Section::Quick, Section::Drives, Section::Devices, Section::Network];
        for s in sections {
            mask = with_fold(mask, s, true);
            assert_ne!(mask & bit(s), 0);
        }
        for s in sections {
            assert_ne!(mask & bit(s), 0);
            mask = with_fold(mask, s, false);
            assert_eq!(mask & bit(s), 0);
        }
        assert_eq!(mask, 0);
    }

    #[test]
    fn only_drives_and_network_round_trip_independently() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("rx-nav-folds-{}-{stamp}", std::process::id()));
        assert_eq!(read_saved_folds(&dir), 0);
        write_saved_fold(&dir, Section::Quick, true).unwrap();
        write_saved_fold(&dir, Section::Devices, true).unwrap();
        assert!(!dir.exists());
        write_saved_fold(&dir, Section::Drives, false).unwrap();
        write_saved_fold(&dir, Section::Drives, true).unwrap();
        assert_eq!(read_saved_folds(&dir), bit(Section::Drives));
        write_saved_fold(&dir, Section::Network, true).unwrap();
        assert_eq!(read_saved_folds(&dir), bit(Section::Drives) | bit(Section::Network));
        write_saved_fold(&dir, Section::Drives, false).unwrap();
        write_saved_fold(&dir, Section::Drives, false).unwrap();
        assert_eq!(read_saved_folds(&dir), bit(Section::Network));
        write_saved_fold(&dir, Section::Network, false).unwrap();
        assert_eq!(read_saved_folds(&dir), 0);
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn stale_portable_device_scan_is_ignored() {
        use super::{DEVICES, PORTABLE_SCAN, on_portable_devices};
        use std::path::PathBuf;
        let prev = DEVICES.with_borrow(|d| d.clone());
        let prev_scan = PORTABLE_SCAN.get();
        let active = prev_scan.wrapping_add(1);
        PORTABLE_SCAN.set(active);
        let stale = vec![crate::sh::PortableDevice {
            name: "Stale Phone".into(),
            path: PathBuf::from(crate::sh::PORTABLE).join("Stale Phone"),
            icon: -1,
        }];
        on_portable_devices(std::ptr::null_mut(), active.wrapping_sub(1), Some((stale, vec![])));
        assert_eq!(DEVICES.with_borrow(|d| d.clone()), prev);
        PORTABLE_SCAN.set(prev_scan);
        DEVICES.set(prev);
    }

    #[test]
    fn stale_drive_scan_is_ignored() {
        use super::{DRIVES, DRIVES_SCAN, Drive, SIID_DRIVEFIXED, on_drives};
        let prev = DRIVES.with_borrow(|d| d.clone());
        let prev_scan = DRIVES_SCAN.get();
        let active = prev_scan.wrapping_add(1);
        DRIVES_SCAN.set(active);
        let stale = vec![Drive {
            root: r"Z:\".into(),
            title: "Stale (Z:)".into(),
            kind: "Local disk",
            cap: None,
            icon: SIID_DRIVEFIXED,
            sys: -1,
        }];
        on_drives(std::ptr::null_mut(), active.wrapping_sub(1), stale, Vec::new());
        assert!(DRIVES.with_borrow(|d| *d == prev));
        DRIVES_SCAN.set(prev_scan);
        DRIVES.set(prev);
    }
}
