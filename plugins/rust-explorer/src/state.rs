use super::*;

pub(crate) static DESKTOP: AtomicBool = AtomicBool::new(false);
pub(crate) fn desk() -> bool { DESKTOP.load(Relaxed) }
pub(crate) static OWNER_ALIVE: AtomicBool = AtomicBool::new(true);
pub(crate) fn owner_alive() -> bool { OWNER_ALIVE.load(Relaxed) }
/// Main window owning `h`: on the desktop always returns `Progman` (even when `h` lives under
/// `SHELLDLL_DefView` or `ClassicWorkerW`'s top-level `w_host`), else `GetAncestor(h, GA_ROOT)`.
pub(crate) unsafe fn window_for(h: HWND) -> HWND {
    if desk() {
        let pm = desk::progman_hwnd();
        if !pm.is_null() { return pm; }
    }
    if h.is_null() { ptr::null_mut() } else { unsafe { GetAncestor(h, GA_ROOT) } }
}
pub(crate) const CLR_NONE: isize = 0xFFFF_FFFF; // list background / text background: let the parent's wallpaper show through
thread_local! { pub(crate) static WALL: std::cell::Cell<(isize, i32, i32)> = const { std::cell::Cell::new((0, 0, 0)) }; } // (HBITMAP, w, h)
/// The virtual screen (every monitor): x, y, width, height. The desktop window covers it so each monitor gets its wallpaper.
pub(crate) fn virt() -> (i32, i32, i32, i32) {
    unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) }
}

/// Thumbnail edge in physical pixels; Ctrl+wheel steps it through THUMB_SIZES.
pub(crate) static THUMB_PX: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(96);
pub(crate) fn thumb() -> i32 { THUMB_PX.load(Relaxed) }
/// Explorer-proportioned physical thumbnail edge for logical `size` at DPI `scale`.
/// Keeps 1:1 pixels at 100% DPI, caps Extra Large at 256 px (matching Windows Shell's 256 px jumbo limit),
/// and uses a smooth square-root curve on high-DPI displays (e.g. 4K 300%: 48->83, 96->150, 256->256)
/// so icons never blow up to 288-768 px and folder thumbnails stay uniform with plain folder icons.
pub(crate) fn thumb_px_for_scale(size: i32, scale: f32) -> i32 {
    let scale = scale.max(1.0);
    if size <= viewmode::SMALL {
        return (size as f32 * scale).round().clamp(16.0, 64.0) as i32;
    }
    if scale <= 1.001 {
        return size.clamp(16, 256);
    }
    let t = ((size - 48) as f32 / (256 - 48) as f32).clamp(0.0, 1.0);
    let eff = 1.0 + (scale.sqrt() - 1.0) * (1.0 - t);
    (size as f32 * eff).round().clamp(16.0, 256.0) as i32
}
pub(crate) fn thumb_px_for(size: i32) -> i32 { thumb_px_for_scale(size, ui::scale()) }
/// Ctrl+wheel steps of the icon view in logical pixels, smallest first (Explorer: small 16, medium 48, large 96, extra large 256).
pub(crate) const THUMB_SIZES: [i32; 9] = [viewmode::SMALL, 48, 64, 80, 96, 128, 160, 192, 256];
pub(crate) fn thumb_size_file() -> PathBuf { icons_marker().with_file_name("folder-thumb-size.txt") }
/// Present: folder windows open in the thumbnail view, as last picked (#849).
pub(crate) fn thumbs_marker() -> PathBuf { icons_marker().with_file_name("folder-thumbs") }
/// Present: folder windows show the compact spacing, "Decrease space between items" (#1786).
pub(crate) fn compact_marker() -> PathBuf { icons_marker().with_file_name("folder-compact") }
/// The size last picked, in logical pixels; 64 by default (the fixed 96 px of before on a 150% screen).
pub(crate) fn saved_thumb_size() -> i32 {
    fs::read_to_string(thumb_size_file()).ok().and_then(|s| s.trim().parse().ok()).filter(|v| THUMB_SIZES.contains(v)).unwrap_or(64)
}
/// The logical icon size of the view currently shown, for the View menu's check mark.
pub(crate) static VIEW_SIZE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(64);
pub(crate) fn view_size() -> i32 { VIEW_SIZE.load(Relaxed) }
pub(crate) const GROUP_HEAD_PAD: i32 = 20; // top padding of the grouped icon view's pictures, so its 36 px date heading clears them
pub(crate) static EDIT_OLD: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
pub(crate) static LABEL_OLD: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0); // the rename box (only one exists at a time)

/// The Recycle Bin's shell address: the name of its row on the desktop.
pub(crate) const BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";
/// Whether the bin holds anything: 0 not known yet, 1 empty, 2 full. Asked off the UI thread (a big bin is slow to count).
pub(crate) static BIN_FULL: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
thread_local! { pub(crate) static BIN_SHOWN: std::cell::Cell<u8> = const { std::cell::Cell::new(0) }; }
pub(crate) const SIZE_UNKNOWN: u64 = u64::MAX; // a folder whose size the background walk has not found yet
#[derive(Clone)]
pub(crate) struct Row { pub(crate) avail: u8, pub(crate) display_date: Option<u64>, pub(crate) name: String, pub(crate) dir: bool, pub(crate) size: u64, pub(crate) time: u64, pub(crate) created: u64, pub(crate) duration: Option<u64>, pub(crate) icon: i32, pub(crate) thumb: i32, pub(crate) hdr: bool, pub(crate) grp: i32 } // avail: availability of a cloud placeholder (availability.rs); size: SIZE_UNKNOWN = folder size not known yet; time: FILETIME ticks; thumb: -2 not asked, -1 asked, >=0 image-list index; grp: group number, -1 when not grouped (0..7 by date)

impl Row {
    // The disk time remains the identity used by the folder size cache and rename handling.
    pub(crate) fn shown_time(&self) -> u64 { self.display_date.unwrap_or(self.time) }
}

/// Back / forward trail of visited folders (one for the whole window, not per tab).
#[derive(Default)]
pub(crate) struct Hist { pub(crate) v: Vec<PathBuf>, pub(crate) pos: usize }
impl Hist {
    pub(crate) fn visit(&mut self, p: PathBuf) {
        if self.v.get(self.pos) == Some(&p) { return; }
        self.v.truncate(self.pos + usize::from(!self.v.is_empty())); // a new visit drops the forward trail
        self.v.push(p);
        self.pos = self.v.len() - 1;
    }
    pub(crate) fn back(&mut self) -> Option<PathBuf> { if self.pos > 0 { self.pos -= 1; Some(self.v[self.pos].clone()) } else { None } }
    pub(crate) fn forward(&mut self) -> Option<PathBuf> { if self.pos + 1 < self.v.len() { self.pos += 1; Some(self.v[self.pos].clone()) } else { None } }
    /// Back or forward led to `gone`, which cannot be opened any more, and `shown` stays on screen: the trail stands there
    /// again, without `gone`, so the next press goes past it.
    pub(crate) fn skip(&mut self, gone: &Path, shown: &Path) {
        if self.v.get(self.pos).is_none_or(|p| p != gone) { return; }
        self.v.remove(self.pos);
        if self.v.get(self.pos).is_none_or(|p| p != shown) { self.pos = self.pos.saturating_sub(1); }
    }
}

// list: the active list (details / plain icon view, or glist when grouped icons are on); main_list: the virtual list;
// glist: the grouped icon view (non-virtual, so the system list view can draw and fold its groups)
// groups: the headings by group number; collapsed: the headings of the folded groups (a type's number can change on a reload);
// hidden: the rows of the folded groups, by group number
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabScroll { DetailsTop(i32), IconY(i32) }

pub(crate) struct Tab { pub(crate) id: u32, pub(crate) dir: PathBuf, pub(crate) scroll: Option<TabScroll>, pub(crate) selected: Option<Vec<PathBuf>> }
impl Tab {
    pub(crate) fn new(dir: PathBuf) -> Self {
        static NEXT: wm::Epoch = wm::Epoch::new();
        Self { id: NEXT.bump(), dir, scroll: None, selected: None }
    }

    pub(crate) fn set_dir(&mut self, dir: PathBuf) {
        if self.dir != dir { self.scroll = None; self.selected = None; }
        self.dir = dir;
    }
}

pub(crate) struct State { pub(crate) list: HWND, pub(crate) main_list: HWND, pub(crate) glist: HWND, pub(crate) grouped_icons: bool, pub(crate) groups: Vec<String>, pub(crate) collapsed: std::collections::BTreeSet<String>, pub(crate) hidden: Vec<Vec<Row>>, pub(crate) tab: HWND, pub(crate) edit: HWND, pub(crate) dir: PathBuf, pub(crate) rows: Vec<Row>, pub(crate) labels: Vec<String>, pub(crate) thumbs: bool, pub(crate) himl: isize, pub(crate) ghiml: isize, pub(crate) tabs: Vec<Tab>, pub(crate) active: usize, pub(crate) hist: Hist }
thread_local! {
    pub(crate) static ST: RefCell<State> = const { RefCell::new(State { list: 0 as _, main_list: 0 as _, glist: 0 as _, grouped_icons: false, groups: vec![], collapsed: std::collections::BTreeSet::new(), hidden: vec![], tab: 0 as _, edit: 0 as _, dir: PathBuf::new(), rows: vec![], labels: vec![], thumbs: false, himl: 0, ghiml: 0, tabs: vec![], active: 0, hist: Hist { v: vec![], pos: 0 } }) };
}
pub(crate) static SORT_COL: AtomicUsize = AtomicUsize::new(0); // 0 name, 1 modified, 2 type, 3 size, 4 availability, 5 created, 6 duration
pub(crate) static SORT_ASC: AtomicBool = AtomicBool::new(true);
pub(crate) static SHOW_HIDDEN: AtomicBool = AtomicBool::new(false); // Ctrl+H
/// Present: folder windows and the desktop show hidden files, as last picked (Ctrl+H or folder menu).
pub(crate) fn show_hidden_marker() -> PathBuf { mixed_marker().with_file_name("show-hidden") }

pub(crate) fn write_show_hidden_marker(path: &Path, on: bool) {
    if on {
        if let Some(d) = path.parent() { let _ = fs::create_dir_all(d); }
        let _ = fs::write(path, "1");
    } else {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
pub(crate) fn load_show_hidden_from(flag: &AtomicBool, path: &Path) -> bool {
    let on = path.exists();
    flag.store(on, Relaxed);
    on
}

pub(crate) fn toggle_show_hidden_at(flag: &AtomicBool, path: &Path) -> bool {
    let on = !flag.fetch_xor(true, Relaxed);
    write_show_hidden_marker(path, on);
    on
}

pub(crate) const EXPLORER_ADV_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";

/// Parses Windows' `Explorer\Advanced\Hidden` DWORD (`1` = show, `2` = hide), falling back to `fallback` when absent.
pub(crate) fn parse_hidden_reg(val: Option<u32>, fallback: bool) -> bool {
    val.map_or(fallback, |v| v == 1)
}

/// Parses a boolean `Explorer\Advanced` DWORD (`0` = off, non-zero = on), falling back to `fallback` when absent.
pub(crate) fn parse_flag_reg(val: Option<u32>, fallback: bool) -> bool {
    val.map_or(fallback, |v| v != 0)
}

/// Notifies Explorer and other open rust-explorer windows that a shared `Explorer\Advanced` setting changed.
pub(crate) fn broadcast_shell_state() {
    static SHELL_STATE: [u16; 11] = [
        b'S' as u16, b'h' as u16, b'e' as u16, b'l' as u16, b'l' as u16,
        b'S' as u16, b't' as u16, b'a' as u16, b't' as u16, b'e' as u16, 0,
    ];
    unsafe { SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, SHELL_STATE.as_ptr() as LPARAM); }
}

pub(crate) fn load_show_hidden() {
    let hidden = parse_hidden_reg(winrust_common::reg::get_dword(EXPLORER_ADV_KEY, "Hidden"), show_hidden_marker().exists());
    let system = parse_flag_reg(winrust_common::reg::get_dword(EXPLORER_ADV_KEY, "ShowSuperHidden"), show_system_marker().exists());
    SHOW_HIDDEN.store(hidden, Relaxed);
    SHOW_SYSTEM.store(system, Relaxed);
}

/// Re-reads `Hidden` and `ShowSuperHidden` from Explorer's registry; returns whether either flag changed.
pub(crate) fn reload_show_hidden() -> bool {
    let hidden = parse_hidden_reg(winrust_common::reg::get_dword(EXPLORER_ADV_KEY, "Hidden"), show_hidden_marker().exists());
    let system = parse_flag_reg(winrust_common::reg::get_dword(EXPLORER_ADV_KEY, "ShowSuperHidden"), show_system_marker().exists());
    (SHOW_HIDDEN.swap(hidden, Relaxed) != hidden) | (SHOW_SYSTEM.swap(system, Relaxed) != system)
}

pub(crate) fn show_hidden_changed_msg() -> u32 {
    static MSG: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w("WinRustShowHiddenChanged").as_ptr()) })
}

fn broadcast_show_hidden_changed() {
    let m = show_hidden_changed_msg();
    if m != WM_NULL { unsafe { PostMessageW(HWND_BROADCAST, m, 0, 0); } }
}

pub(crate) fn toggle_show_hidden() {
    let on = toggle_show_hidden_at(&SHOW_HIDDEN, &show_hidden_marker());
    let _ = winrust_common::reg::set_dword(EXPLORER_ADV_KEY, "Hidden", if on { 1 } else { 2 });
    broadcast_shell_state();
    broadcast_show_hidden_changed();
}

/// Among the hidden files also Windows' own protected ones (pagefile.sys, $RECYCLE.BIN, #2580).
pub(crate) static SHOW_SYSTEM: AtomicBool = AtomicBool::new(false);
/// Present: they are shown, as last picked in the folder menu.
fn show_system_marker() -> PathBuf { mixed_marker().with_file_name("show-system") }

pub(crate) fn toggle_show_system() {
    let on = toggle_show_hidden_at(&SHOW_SYSTEM, &show_system_marker());
    let _ = winrust_common::reg::set_dword(EXPLORER_ADV_KEY, "ShowSuperHidden", u32::from(on));
    broadcast_shell_state();
    broadcast_show_hidden_changed();
}

/// Is an entry with these attributes left out? "Hidden" and "system" together mark a protected file, as in Explorer;
/// "system" alone does not hide anything: folders with an icon of their own have it.
pub(crate) fn concealed(attributes: u32, show_hidden: bool, show_system: bool) -> bool {
    let (hidden, system) = (attributes & 2 != 0, attributes & 4 != 0); // FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM
    hidden && !(show_hidden && (show_system || !system))
}

#[cfg(test)]
#[test]
fn reloading_both_markers_updates_hidden_and_protected_visibility() {
    let dir = env::temp_dir().join(format!("rx-reload-hidden-{}", std::process::id()));
    let (hidden_marker, system_marker) = (dir.join("show-hidden"), dir.join("show-system"));
    let (hidden, system) = (AtomicBool::new(false), AtomicBool::new(false));
    for (show_hidden, show_system) in [(true, false), (true, true), (false, true), (false, false)] {
        write_show_hidden_marker(&hidden_marker, show_hidden);
        write_show_hidden_marker(&system_marker, show_system);
        load_show_hidden_from(&hidden, &hidden_marker);
        load_show_hidden_from(&system, &system_marker);
        let (hidden, system) = (hidden.load(Relaxed), system.load(Relaxed));
        assert_eq!(concealed(0x2, hidden, system), !show_hidden);
        assert_eq!(concealed(0x6, hidden, system), !(show_hidden && show_system));
    }
    let _ = fs::remove_dir_all(&dir);
}

pub(crate) static NAV: AtomicBool = AtomicBool::new(false); // loading from the back / forward trail: do not record it again
pub(crate) const TAB_MAGIC: usize = 0x5258_5441; // WM_COPYDATA's dwData for it
pub(crate) const TAB_MOVE_MAGIC: usize = 0x5258_544D; // WM_COPYDATA's dwData for the folder of a moved tab: "slot\0folder"

/// `m`: for a link what it leads to, or the link itself if that cannot be read. A link to a folder is a folder in both cases:
/// opened as a file it would go to Windows, not to this window (#5408).
fn row_fields(name: String, m: Option<&fs::Metadata>, avail: u8) -> Row {
    let dir = m.is_some_and(|m| m.is_dir() || std::os::windows::fs::FileTypeExt::is_symlink_dir(&m.file_type()));
    Row { avail, display_date: None, name, dir, size: if dir && !desk() { SIZE_UNKNOWN } else { m.map_or(0, |m| m.len()) }, time: m.map_or(0, |m| m.last_write_time()), created: m.map_or(0, |m| m.creation_time()), duration: None, icon: -1, thumb: -2, hdr: false, grp: -1 }
}

#[cfg(test)]
pub(crate) fn row(name: String, m: Option<&fs::Metadata>) -> Row {
    let avail = availability::state(m.map_or(0, |m| m.file_attributes()));
    row_fields(name, m, avail)
}

/// A row of a real path: like `row`, but a reparse-only placeholder confirms its cloud tag (and a symlink or
/// junction stays empty instead of showing "Available on this device").
pub(crate) fn row_at(name: String, path: &Path, m: Option<&fs::Metadata>) -> Row {
    let avail = availability::state_at(path, m.map_or(0, |m| m.file_attributes()));
    row_fields(name, m, avail)
}

// ---------- grouping by date ("Group by date" in the folder's menu): Today, Yesterday, Earlier this week, ... ----------

pub(crate) const DAY: i64 = 864_000_000_000; // FILETIME ticks per day


pub(crate) static THUMBS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false); // thumbnail view: big icons instead of the details columns

pub(crate) const MENU_ZIP: u32 = 0x9001;
pub(crate) const MENU_EXTRACT: u32 = 0x9002;
pub(crate) const MENU_PIN: u32 = 0x9003;
pub(crate) const MENU_START_PIN: u32 = 0x903A;
pub(crate) const MENU_RENAME: u32 = 0x9004;
pub(crate) const MENU_CMD: u32 = 0x9005;
pub(crate) const MENU_TERM: u32 = 0x9006;
pub(crate) const MENU_CODE: u32 = 0x9007;
pub(crate) const MENU_CMD_ADMIN: u32 = 0x9008;
pub(crate) const MENU_PS_ADMIN: u32 = 0x9009;
pub(crate) const MENU_HIDE_ONEDRIVE: u32 = 0x900A;
pub(crate) const MENU_SHOW_ONEDRIVE: u32 = 0x900B;
pub(crate) const MENU_OPEN: u32 = 0x9010;
pub(crate) const MENU_OPEN_WITH: u32 = 0x9011;
pub(crate) const MENU_CUT: u32 = 0x9012;
pub(crate) const MENU_COPY: u32 = 0x9013;
pub(crate) const MENU_COPY_PATH: u32 = 0x9014;
pub(crate) const MENU_DELETE: u32 = 0x9015;
pub(crate) const MENU_PROPERTIES: u32 = 0x9016;
pub(crate) const MENU_MORE: u32 = 0x9017;
pub(crate) const MENU_WALLPAPER: u32 = 0x9018;
pub(crate) const MENU_LOCATION: u32 = 0x9019;
pub(crate) const MENU_OPEN_TAB: u32 = 0x901A;
pub(crate) const MENU_EJECT: u32 = 0x9027;
pub(crate) const MENU_RUNAS: u32 = 0x901C;
pub(crate) const MENU_EDIT: u32 = 0x901D;
pub(crate) const MENU_SHORTCUT: u32 = 0x901E;
pub(crate) const MENU_SHORTCUT_DESKTOP: u32 = 0x9038;
pub(crate) const MENU_BG_FULL: u32 = 0x9039;
pub(crate) const MENU_NEW_FENCE: u32 = 0x903B;
pub(crate) const MENU_CHECKSUM: u32 = 0x901F;
pub(crate) const MENU_LABEL: u32 = 0x9020;
pub(crate) const MENU_PS_RUN: u32 = 0x9021;
pub(crate) const MENU_LOCATION_WIN: u32 = 0x9022;
pub(crate) const MENU_PRINT: u32 = 0x9023;
pub(crate) const MENU_ROTATE_LEFT: u32 = 0x9024;
pub(crate) const MENU_ROTATE_RIGHT: u32 = 0x9025;
pub(crate) const MENU_PASTE: u32 = 0x9026;
pub(crate) const MENU_LAN_QR: u32 = 0x9028;
pub(crate) const MENU_COLOR: u32 = 0x9030; // and the next seven: labels.rs
pub(crate) const MENU_WALLPAPER_SCREEN: u32 = 0x9040; // + the screen's index, for up to WALLPAPER_SCREENS of them
pub(crate) const WALLPAPER_SCREENS: usize = 8;
pub(crate) const MENU_DESK_ICON_LARGE: u32 = 0x9050;
pub(crate) const MENU_DESK_ICON_MED: u32 = 0x9051;
pub(crate) const MENU_DESK_ICON_SMALL: u32 = 0x9052;
pub(crate) const MENU_DESK_ARRANGE: u32 = 0x9053;
pub(crate) const MENU_DESK_AUTOSORT: u32 = 0x9054;
pub(crate) const MENU_DESK_TOGGLE_ICONS: u32 = 0x9055;
pub(crate) const MENU_DESK_SORT_NAME: u32 = 0x9056;
pub(crate) const MENU_DESK_SORT_SIZE: u32 = 0x9057;
pub(crate) const MENU_DESK_SORT_TYPE: u32 = 0x9058;
pub(crate) const MENU_DESK_SORT_DATE: u32 = 0x9059;
pub(crate) const MENU_DESK_REFRESH: u32 = 0x905A;
pub(crate) const MENU_DESK_PASTE: u32 = 0x905B;



#[cfg(test)]
#[test]
fn thumb_px_curve_matches_windows_and_stays_monotonic_at_high_dpi() {
    for s in THUMB_SIZES {
        assert_eq!(thumb_px_for_scale(s, 1.0), s);
    }
    for scale in [1.25f32, 1.5, 2.0, 2.5, 3.0] {
        let px: Vec<i32> = THUMB_SIZES.into_iter().map(|s| thumb_px_for_scale(s, scale)).collect();
        assert!(px.windows(2).all(|w| w[0] < w[1]), "scale {scale}: {px:?}");
        assert_eq!(*px.last().unwrap(), 256, "scale {scale} XL cap");
    }
    assert!((76..=92).contains(&thumb_px_for_scale(48, 3.0)));
    assert!((140..=160).contains(&thumb_px_for_scale(96, 3.0)));
    assert_eq!(thumb_px_for_scale(256, 3.0), 256);
}

#[cfg(test)]
#[test]
fn this_pc_addresses_and_navigation_stay_in_the_supported_drive_view() {
    for alias in [THIS_PC, "SHELL:mycomputerfolder", "::{20d04fe0-3aea-1069-a2d8-08002b30309d}", "shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"] {
        assert!(is_this_pc_address(alias));
    }
    for other in ["shell:ControlPanelFolder", "shell:RecycleBinFolder", "shell:MyComputerFolder\\", r"C:\"] {
        assert!(!is_this_pc_address(other));
    }
    assert_eq!(up_target(Path::new(r"C:\")), Some(THIS_PC.into()));
    assert_eq!(up_target(Path::new(THIS_PC)), None);
}

#[cfg(test)]
#[test]
fn explorer_advanced_registry_parsers_follow_windows_and_fallback_when_absent() {
    assert!(parse_hidden_reg(Some(1), false));
    assert!(!parse_hidden_reg(Some(2), true));
    assert!(parse_hidden_reg(None, true));
    assert!(!parse_hidden_reg(None, false));

    assert!(parse_flag_reg(Some(1), false));
    assert!(!parse_flag_reg(Some(0), true));
    assert!(parse_flag_reg(None, true));
    assert!(!parse_flag_reg(None, false));
}

thread_local!(pub(crate) static SEEN_CHANGE: std::cell::Cell<Option<std::time::SystemTime>> = const { std::cell::Cell::new(None) });
thread_local!(pub(crate) static ABSORB_POLLS: std::cell::Cell<u8> = const { std::cell::Cell::new(0) }); // rename's folder-time update settling: absorb without reload
pub(crate) static RENAMING: AtomicBool = AtomicBool::new(false); // sh::rename pumps messages; the polling refresh waits

