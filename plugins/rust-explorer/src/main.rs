// rust-explorer [path] [--new-window] — file manager window (Explorer replacement).
// Virtual list (LVS_OWNERDATA, only visible rows are asked for text/icon), system icons, tabs,
// IFileOperation (recycle bin / undo / elevation prompts), real shell context menu with submenus, OLE drag and drop.
// Keys: Enter open, Backspace up, F2 rename, Del recycle, Ctrl+C/X/V copy/cut/paste, Ctrl+N new folder,
// Ctrl+T new tab, Ctrl+W close tab/window, Ctrl+Tab switch tabs, Ctrl+M thumbnails, Ctrl+L/F4 address bar,
// Ctrl+F or "? terms" in the bar = instant search through the rs service, right click / Menu key = shell context menu.
// Look: topbar's palette, painted tabs / toolbar / address pill and status line (src/ui.rs), dark title bar and list.
// Clipboard is the system one (Ctrl+C/X/V interoperate with Explorer). Also: Alt+Left/Right back/forward, Alt+Up up,
// Alt+Enter properties, F5 refresh, Ctrl+H hidden files, click a column header to sort, right click on empty space = folder menu,
// middle click on a folder = open it in a new tab. Like Explorer: Ctrl+wheel steps the thumbnail size (below the smallest:
// details), Ctrl+Shift+1..4 / 6 pick a thumbnail size / details (on the desktop: Ctrl+wheel and Ctrl+Shift+2..4 set the icon size).
// F3 search, Alt+D address bar, Shift+drag moves.
// shortcuts: std::fs listing (not FindFirstFileEx large fetch), icons are extension-based (exe/lnk/ico/url/scr
// per file) and synchronous (thumbnails: one background thread, 96px, no disk cache), internal copy/cut clipboard, silent rename errors,
// search blocks the UI while it waits for the service (no async), the service pipe is admin-only so run as admin,
// drops always land in the current folder (not on a folder row), tabs remember only the folder (no selection/scroll).
// upgrade: each of those one at a time; then register as the folder-open handler.
// rust-explorer --desktop  - the desktop for rs-shell: borderless bottom-most color-keyed window with the Desktop folders
//   (user + public) as big icons over the wallpaper it paints itself (without explorer nothing else does): reads the BMP
//   that rs-shell converts into %LOCALAPPDATA%\rs-shell\wallpaper.bmp, "fill" style, scaled once at start.
//   shortcuts: wallpaper is loaded once (changing it needs a restart), icon labels are always white, no background menu /
//   drag-to-position / auto-arrange, items from the public desktop can't be renamed.
#![windows_subsystem = "windows"]
use std::{cell::RefCell, env, fs, os::windows::fs::MetadataExt, path::{Path, PathBuf}, ptr, sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}};
use winrust_common::{t, tf, THIS_PC, is_this_pc_address};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::{GetStockObject, InvalidateRect, ScreenToClient}, System::LibraryLoader::GetModuleHandleW, UI::{Controls::*, HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::{GetCapture, GetFocus, GetKeyState, IsWindowEnabled, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT}, Shell::*, WindowsAndMessaging::*}};

mod handlers;
use handlers::*;
mod zipx; // our own ZIP engine (deflate, inflate, container)
mod jobs; // our own copier, ZIP packer, ZIP/7z unpacker (background, progress in the status line)
mod shellwin; // registers the window as a shell window: "Show in folder" from other apps selects the file
mod menu; // the folder's own menu, painted in our colours
mod preview; // the picture next to the pointer over pictures and videos
mod power; // the desktop's Alt+F4: shut down, restart, sleep, sign out
mod ui; // the look: palette, painted tabs / toolbar / address pill / status line, dark theme
mod pins;
mod recycle; // rust-explorer --bin: the Recycle Bin window (restore, delete, empty) without Explorer
mod desk_icons; // high-DPI shell icons (SHIL_EXTRALARGE / SHIL_JUMBO) and drag ghost bitmaps
mod desk_alpha; // unified 32-bit ARGB dirty-rect desktop compositor (live wallpapers + static)
mod desk_metrics; // icon / cell / label numbers for the desktop size presets (pure, tested without Windows)
mod places;
mod desktop;
mod listing;
mod actions;
mod menus;
mod startup;
mod navigate;
mod finding;
mod edits;
mod clipcue; // the cue on files waiting on the clipboard: cut = dimmed icon, copy = outline (#681)
use places::*;
use desktop::*;
use listing::*;
use actions::*;
use menus::*;
use startup::*;
pub(crate) use navigate::*;
use finding::*;
use edits::*;

static DESKTOP: AtomicBool = AtomicBool::new(false);
fn desk() -> bool { DESKTOP.load(Relaxed) }
const CLR_NONE: isize = 0xFFFF_FFFF; // list background / text background: let the parent's wallpaper show through
thread_local! { static WALL: std::cell::Cell<(isize, i32, i32)> = const { std::cell::Cell::new((0, 0, 0)) }; } // (HBITMAP, w, h)
/// The virtual screen (every monitor): x, y, width, height. The desktop window covers it so each monitor gets its wallpaper.
fn virt() -> (i32, i32, i32, i32) {
    unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) }
}

/// Thumbnail edge in physical pixels; Ctrl+wheel steps it through THUMB_SIZES.
static THUMB_PX: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(96);
fn thumb() -> i32 { THUMB_PX.load(Relaxed) }
/// Ctrl+wheel steps of the thumbnail view in logical pixels, smallest first (Explorer: medium 48, large 96, extra large 256).
const THUMB_SIZES: [i32; 8] = [48, 64, 80, 96, 128, 160, 192, 256];
fn thumb_size_file() -> PathBuf { icons_marker().with_file_name("folder-thumb-size.txt") }
/// The size last picked, in logical pixels; 64 by default (the fixed 96 px of before on a 150% screen).
fn saved_thumb_size() -> i32 {
    fs::read_to_string(thumb_size_file()).ok().and_then(|s| s.trim().parse().ok()).filter(|v| THUMB_SIZES.contains(v)).unwrap_or(64)
}
const GROUP_HEAD_PAD: i32 = 20; // top padding of the grouped icon view's pictures, so its 36 px date heading clears them
const WM_THUMB: u32 = WM_APP + 2; // worker -> UI: wp = Box<(era, row, HBITMAP)>
static GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); // bumped on every new listing; stale thumbnails are dropped
const WM_GO: u32 = WM_APP + 1; // address bar: Enter (wp 13) / Esc (wp 27)
static EDIT_OLD: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static LABEL_OLD: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0); // the rename box (only one exists at a time)

/// The Recycle Bin's shell address: the name of its row on the desktop.
const BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";
/// Whether the bin holds anything: 0 not known yet, 1 empty, 2 full. Asked off the UI thread (a big bin is slow to count).
static BIN_FULL: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
thread_local! { static BIN_SHOWN: std::cell::Cell<u8> = const { std::cell::Cell::new(0) }; }
struct Row { name: String, dir: bool, size: u64, time: u64, icon: i32, thumb: i32, hdr: bool, grp: i8 } // time: FILETIME ticks; thumb: -2 not asked, -1 asked, >=0 image-list index; grp: date group 0..7

/// Back / forward trail of visited folders (one for the whole window, not per tab).
#[derive(Default)]
struct Hist { v: Vec<PathBuf>, pos: usize }
impl Hist {
    fn visit(&mut self, p: PathBuf) {
        if self.v.get(self.pos) == Some(&p) { return; }
        self.v.truncate(self.pos + usize::from(!self.v.is_empty())); // a new visit drops the forward trail
        self.v.push(p);
        self.pos = self.v.len() - 1;
    }
    fn back(&mut self) -> Option<PathBuf> { if self.pos > 0 { self.pos -= 1; Some(self.v[self.pos].clone()) } else { None } }
    fn forward(&mut self) -> Option<PathBuf> { if self.pos + 1 < self.v.len() { self.pos += 1; Some(self.v[self.pos].clone()) } else { None } }
}

// list: the active list (details / plain icon view, or glist when grouped icons are on); main_list: the virtual list;
// glist: the grouped icon view (non-virtual, so the system list view can draw and fold its date groups)
struct State { list: HWND, main_list: HWND, glist: HWND, grouped_icons: bool, collapsed: u8, hidden: [Vec<Row>; 8], tab: HWND, edit: HWND, dir: PathBuf, rows: Vec<Row>, labels: Vec<String>, thumbs: bool, himl: isize, ghiml: isize, tabs: Vec<PathBuf>, active: usize, hist: Hist }
thread_local! {
    static ST: RefCell<State> = const { RefCell::new(State { list: 0 as _, main_list: 0 as _, glist: 0 as _, grouped_icons: false, collapsed: 0, hidden: [const { Vec::new() }; 8], tab: 0 as _, edit: 0 as _, dir: PathBuf::new(), rows: vec![], labels: vec![], thumbs: false, himl: 0, ghiml: 0, tabs: vec![], active: 0, hist: Hist { v: vec![], pos: 0 } }) };
}
static SORT_COL: AtomicUsize = AtomicUsize::new(0); // 0 name, 1 size, 2 modified
static SORT_ASC: AtomicBool = AtomicBool::new(true);
static SHOW_HIDDEN: AtomicBool = AtomicBool::new(false); // Ctrl+H
static NAV: AtomicBool = AtomicBool::new(false); // loading from the back / forward trail: do not record it again
const WM_NAV: u32 = WM_APP + 3; // wp: 1 back, 2 forward, 3 properties, 4 up, 5 address bar (sent from the message loop for Alt+key)
const WM_DESKCHANGED: u32 = WM_APP + 9; // something appeared or vanished on the desktop
const WM_DIRSIZE: u32 = WM_APP + 7; // folder-size worker -> UI: wp = Box<(era, folder name, bytes)> (#147)
const WM_SELECT: u32 = WM_APP + 8; // wp = Box<String>: the row to select once the window is up (started with /select)
const WM_TAB: u32 = WM_APP + 10; // wp = Box<String>: "folder\0file to select" from another rust-explorer that gave way to this window
const WM_RETRY: u32 = WM_APP + 11; // a rename refused for bad characters: explain and reopen its editor (#683)
const TAB_MAGIC: usize = 0x5258_5441; // WM_COPYDATA's dwData for it
const WM_JOB: u32 = WM_APP + 5; // jobs.rs worker finished: wp = Box<Option<String>> (the error, if any)
const WM_LABEL_FULL: u32 = WM_APP + 40; // rename box in the thumbnail view: lp = Box<(Vec<u16>, usize)> whole name + stem length

fn row(name: String, m: Option<&fs::Metadata>) -> Row {
    Row { name, dir: m.is_some_and(|m| m.is_dir()), size: m.map_or(0, |m| m.len()), time: m.map_or(0, |m| m.last_write_time()), icon: -1, thumb: -2, hdr: false, grp: -1 }
}

// ---------- grouping by date ("Group by date" in the folder's menu): Today, Yesterday, Earlier this week, ... ----------

const DAY: i64 = 864_000_000_000; // FILETIME ticks per day


static THUMBS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false); // thumbnail view: big icons instead of the details columns

const MENU_ZIP: u32 = 0x9001;
const MENU_EXTRACT: u32 = 0x9002;
const MENU_PIN: u32 = 0x9003;
const MENU_RENAME: u32 = 0x9004;
const MENU_CMD: u32 = 0x9005;
const MENU_TERM: u32 = 0x9006;
const MENU_CODE: u32 = 0x9007;
const MENU_CMD_ADMIN: u32 = 0x9008;
const MENU_PS_ADMIN: u32 = 0x9009;
const MENU_OPEN: u32 = 0x9010;
const MENU_OPEN_WITH: u32 = 0x9011;
const MENU_CUT: u32 = 0x9012;
const MENU_COPY: u32 = 0x9013;
const MENU_COPY_PATH: u32 = 0x9014;
const MENU_DELETE: u32 = 0x9015;
const MENU_PROPERTIES: u32 = 0x9016;
const MENU_MORE: u32 = 0x9017;
const MENU_WALLPAPER: u32 = 0x9018;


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

thread_local!(static SEEN_CHANGE: std::cell::Cell<Option<std::time::SystemTime>> = const { std::cell::Cell::new(None) });

/// Wallpaper for the desktop window.
mod wall {
    use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*, UI::WindowsAndMessaging::{IMAGE_BITMAP, LR_LOADFROMFILE, LoadImageW}};

    /// The part of a bw x bh picture that "fill" shows on a cw x ch screen: centered, cropped to the screen's aspect.
    /// (x, y, w, h) in the picture.
    pub fn fill_src(bw: i32, bh: i32, cw: i32, ch: i32) -> (i32, i32, i32, i32) {
        let (sw, sh) = if bw as i64 * ch as i64 > bh as i64 * cw as i64 { (bh * cw / ch.max(1), bh) } else { (bw, bw * ch / cw.max(1)) };
        ((bw - sw) / 2, (bh - sh) / 2, sw, sh)
    }

    /// Every monitor's rectangle, relative to the virtual screen's top-left (vx, vy).
    pub fn monitors(vx: i32, vy: i32) -> Vec<RECT> {
        unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, lp: isize) -> i32 {
            unsafe { (*(lp as *mut Vec<RECT>)).push(*r) };
            1
        }
        let mut v: Vec<RECT> = Vec::new();
        unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &mut v as *mut _ as isize) };
        v.iter().map(|r| RECT { left: r.left - vx, top: r.top - vy, right: r.right - vx, bottom: r.bottom - vy }).collect()
    }

    /// The BMP for the whole virtual screen (vx, vy, cw x ch): scaled with "fill" onto each monitor on its own, so a second
    /// monitor of another size or aspect gets a whole picture too. 0 = no wallpaper file.
    pub fn load(vx: i32, vy: i32, cw: i32, ch: i32) -> isize {
        let Ok(base) = std::env::var("LOCALAPPDATA") else { return 0 };
        let path: Vec<u16> = format!(r"{base}\rs-shell\wallpaper.bmp").encode_utf16().chain([0]).collect();
        unsafe {
            let src = LoadImageW(std::ptr::null_mut(), path.as_ptr(), IMAGE_BITMAP, 0, 0, LR_LOADFROMFILE);
            if src.is_null() { return 0; }
            let mut bm: BITMAP = std::mem::zeroed();
            GetObjectW(src, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _);
            let screen = GetDC(std::ptr::null_mut());
            let dst = CreateCompatibleBitmap(screen, cw, ch);
            let (sdc, ddc) = (CreateCompatibleDC(screen), CreateCompatibleDC(screen));
            let (o1, o2) = (SelectObject(sdc, src), SelectObject(ddc, dst));
            PatBlt(ddc, 0, 0, cw, ch, BLACKNESS); // the gaps between monitors of different heights
            SetStretchBltMode(ddc, HALFTONE);
            let mut mons = monitors(vx, vy);
            if mons.is_empty() { mons.push(RECT { left: 0, top: 0, right: cw, bottom: ch }); }
            for m in mons {
                let (mw, mh) = (m.right - m.left, m.bottom - m.top);
                let (sx, sy, sw, sh) = fill_src(bm.bmWidth, bm.bmHeight, mw, mh);
                StretchBlt(ddc, m.left, m.top, mw, mh, sdc, sx, sy, sw, sh, SRCCOPY);
            }
            SelectObject(sdc, o1); SelectObject(ddc, o2);
            DeleteDC(sdc); DeleteDC(ddc); ReleaseDC(std::ptr::null_mut(), screen); DeleteObject(src);
            dst as isize
        }
    }

    pub fn paint(dc: HDC, bmp: isize, cw: i32, ch: i32) {
        unsafe {
            let m = CreateCompatibleDC(dc);
            let old = SelectObject(m, bmp as _);
            BitBlt(dc, 0, 0, cw, ch, m, 0, 0, SRCCOPY);
            SelectObject(m, old);
            DeleteDC(m);
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn fill_crops_to_the_screen_aspect() {
            assert_eq!(super::fill_src(1920, 1080, 1920, 1080), (0, 0, 1920, 1080));
            assert_eq!(super::fill_src(1920, 1080, 1080, 1080), (420, 0, 1080, 1080)); // square screen: the sides go
            assert_eq!(super::fill_src(1920, 1080, 2560, 1080), (0, 135, 1920, 810)); // ultrawide: top and bottom go
            assert_eq!(super::fill_src(100, 100, 0, 0).2, 100); // no division by zero
        }
    }
}

/// Shell integration through COM (windows crate): file operations, context menu, drag and drop.
mod sh {
    use std::{cell::RefCell, ffi::c_void, os::windows::ffi::OsStrExt, path::PathBuf};
    use windows::{core::*, Win32::{Foundation::*, System::{Com::*, DataExchange::{IsClipboardFormatAvailable, RegisterClipboardFormatW}, Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock}, Ole::*, SystemServices::MODIFIERKEYS_FLAGS}, UI::{Shell::{Common::ITEMIDLIST, *}, WindowsAndMessaging::*}}};

    #[derive(Clone, Copy)]
    pub enum Op { Copy, Move, Delete, Erase } // Delete: into the bin. Erase: for good, the shell asks first

    /// [user Desktop, public Desktop] (the user one may be redirected, e.g. to OneDrive).
    pub fn desktop_dirs() -> Vec<PathBuf> {
        [&FOLDERID_Desktop, &FOLDERID_PublicDesktop].iter().filter_map(|id| unsafe {
            let p = SHGetKnownFolderPath(*id, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const c_void));
            s.map(PathBuf::from)
        }).collect()
    }

    /// A known folder where Windows says it is (it may be moved to another drive).
    pub fn known_dir(id: &GUID) -> Option<PathBuf> {
        unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const c_void));
            s.map(PathBuf::from)
        }
    }

    pub fn init() { unsafe { let _ = OleInitialize(None); } }

    // ---------- phones, cameras and other portable (MTP) devices ----------
    // They are not drives: Windows shows them under This PC through the shell. Their folders get readable paths here
    // ("Portable devices\Nothing Phone\Internal storage\DCIM"), mapped to the shell's own items. Their parsing names do not survive
    // SHCreateItemFromParsingName on some phones: the storage folder then never opened (#319).

    pub const PORTABLE: &str = "Portable devices";

    thread_local! {
        static ITEMS: RefCell<std::collections::HashMap<PathBuf, IShellItem>> = RefCell::new(std::collections::HashMap::new());
    }

    pub fn is_portable(p: &PathBuf) -> bool { p.starts_with(PORTABLE) }

    unsafe fn name_of(it: &IShellItem, sigdn: SIGDN) -> Option<String> {
        unsafe {
            let p = it.GetDisplayName(sigdn).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const c_void));
            s
        }
    }

    /// None when the folder cannot be opened (the device is gone).
    unsafe fn children(parent: &IShellItem) -> Option<Vec<IShellItem>> { unsafe {
        let mut out = vec![];
        let en: IEnumShellItems = parent.BindToHandler(None, &BHID_EnumItems).ok()?;
        loop {
            let mut got = [None];
            let mut n = 0;
            if en.Next(&mut got, Some(&mut n)).is_err() || n == 0 { break; }
            if let Some(it) = got[0].take() { out.push(it); }
        }
        Some(out)
    } }

    /// The devices under This PC that are not drives (no file-system path): phones, cameras, media players.
    pub fn portable_devices() -> Vec<String> {
        unsafe {
            let Ok(pc) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_ComputerFolder, KF_FLAG_DEFAULT, None) else { return vec![] };
            children(&pc).unwrap_or_default().iter().filter_map(|it| {
                use windows::Win32::System::SystemServices::{SFGAO_FILESYSANCESTOR, SFGAO_FILESYSTEM, SFGAO_FOLDER};
                let a = it.GetAttributes(SFGAO_FOLDER | SFGAO_FILESYSTEM | SFGAO_FILESYSANCESTOR).ok()?.0;
                // drives and known folders carry a file-system path or contain one; a device has neither
                if a & SFGAO_FOLDER.0 == 0 || a & (SFGAO_FILESYSTEM.0 | SFGAO_FILESYSANCESTOR.0) != 0 { return None; }
                let parse = name_of(it, SIGDN_DESKTOPABSOLUTEPARSING)?;
                if !parse.contains(r"\\?\") { return None; } // device paths (\\?\usb#..., \\?\swd#wpdbusenum#...), not shell folders like Network
                let shown = name_of(it, SIGDN_NORMALDISPLAY)?;
                ITEMS.with_borrow_mut(|m| m.insert(PathBuf::from(PORTABLE).join(&shown), it.clone()));
                Some(shown)
            }).collect()
        }
    }

    /// The rows of a portable-device folder: (name, is folder). None when the device is gone.
    pub fn portable_rows(dir: &PathBuf) -> Option<Vec<(String, bool)>> {
        if dir.as_os_str() == PORTABLE {
            return Some(portable_devices().into_iter().map(|n| (n, true)).collect());
        }
        let it = ITEMS.with_borrow(|m| m.get(dir).cloned()).or_else(|| { portable_devices(); ITEMS.with_borrow(|m| m.get(dir).cloned()) })?;
        unsafe {
            Some(children(&it)?.iter().filter_map(|c| {
                let shown = name_of(c, SIGDN_NORMALDISPLAY)?;
                use windows::Win32::System::SystemServices::SFGAO_FOLDER;
                let folder = c.GetAttributes(SFGAO_FOLDER).is_ok_and(|a| a.0 & SFGAO_FOLDER.0 != 0);
                ITEMS.with_borrow_mut(|m| m.insert(dir.join(&shown), c.clone()));
                Some((shown, folder))
            }).collect())
        }
    }

    /// Opens a file on a device with its default app (the shell copies it out first, as Explorer does).
    pub fn open_portable(h: *mut c_void, p: &PathBuf) -> Result<()> {
        let it = ITEMS.with_borrow(|m| m.get(p).cloned()).ok_or(Error::empty())?;
        unsafe {
            let pidl = SHGetIDListFromObject(&it)?;
            let mut ei = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_IDLIST, hwnd: HWND(h), lpIDList: pidl as *mut c_void, nShow: SW_SHOWNORMAL.0, ..Default::default() };
            let r = ShellExecuteExW(&mut ei);
            CoTaskMemFree(Some(pidl as *const c_void));
            r
        }
    }

    fn wide(p: &PathBuf) -> Vec<u16> { p.as_os_str().encode_wide().chain([0]).collect() }

    /// The shell item of a path: a file, or something on a phone (listed before).
    fn item(p: &PathBuf) -> Result<IShellItem> {
        match ITEMS.with_borrow(|m| m.get(p).cloned()) {
            Some(it) => Ok(it),
            None => unsafe { SHCreateItemFromParsingName(PCWSTR(wide(p).as_ptr()), None) },
        }
    }

    fn has_format(data: &IDataObject, name: PCWSTR) -> bool {
        unsafe {
            let fmt = FORMATETC { cfFormat: RegisterClipboardFormatW(name) as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
            data.QueryGetData(&fmt) == S_OK
        }
    }

    fn has_virtual_files(data: &IDataObject) -> bool {
        has_format(data, w!("FileGroupDescriptorW")) || has_format(data, w!("FileGroupDescriptor"))
    }

    /// Pastes clipboard items without filesystem paths: shell items from portable devices (#160)
    /// and virtual files such as RDP clipboard transfers (`FileGroupDescriptorW` + `FileContents`, #617).
    pub fn paste_items(h: *mut c_void, to: &PathBuf) -> Result<()> {
        unsafe {
            let data = OleGetClipboard()?;
            paste_data_object(HWND(h), &data, to)
        }
    }

    fn paste_data_object(h: HWND, data: &IDataObject, to: &PathBuf) -> Result<()> {
        unsafe {
            let dest = item(to)?;
            let fo: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            fo.SetOwnerWindow(h)?;
            fo.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR)?; // a taken name is asked about, like Explorer (#433)
            if fo.CopyItems(data, &dest).is_ok() {
                return fo.PerformOperations();
            }
            if has_virtual_files(data) {
                return drop_onto_folder(h, data, &dest);
            }
            Err(DV_E_FORMATETC.into())
        }
    }

    /// Delegates a virtual clipboard data object (e.g. `FileGroupDescriptorW` + `FileContents` from RDP)
    /// to the destination folder's own shell `IDropTarget`, matching Explorer's Paste path.
    fn drop_onto_folder(h: HWND, data: &IDataObject, dest: &IShellItem) -> Result<()> {
        unsafe {
            let folder: IShellFolder = dest.BindToHandler(None, &BHID_SFObject)?;
            let target: IDropTarget = folder.CreateViewObject(h)?;
            let mut eff = preferred_drop_effect(data)
                .map(|v| DROPEFFECT(v & (DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0)))
                .filter(|&e| e != DROPEFFECT_NONE)
                .unwrap_or(DROPEFFECT_COPY | DROPEFFECT_MOVE);
            target.DragEnter(data, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut eff)?;
            if eff == DROPEFFECT_NONE {
                let _ = target.DragLeave();
                return Err(E_FAIL.into());
            }
            target.Drop(data, MODIFIERKEYS_FLAGS(0), POINTL::default(), &mut eff)
        }
    }

    /// Copy / move into `to`, or recycle. Must not be called while ST is borrowed (the shell pumps messages).
    /// A name that is taken in `to` gets Explorer's own box (replace, skip, decide for each); a copy into the folder it came
    /// from still becomes "name - Copy". Renaming every clash on the quiet doubled folders and left the old file under the
    /// name people open (#433).
    pub fn fileop(h: *mut c_void, op: Op, from: &[PathBuf], to: &PathBuf) -> Result<()> {
        unsafe {
            let fo: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            fo.SetOwnerWindow(HWND(h))?;
            fo.SetOperationFlags(match op {
                Op::Delete => FOF_ALLOWUNDO,
                Op::Erase => FILEOPERATION_FLAGS(0), // no undo and no FOF_NOCONFIRMATION: Windows' "delete permanently?" box
                _ => FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR,
            })?;
            let dest = if matches!(op, Op::Delete | Op::Erase) { None } else { Some(item(to)?) };
            for p in from {
                let it = item(p)?;
                match (op, &dest) {
                    (Op::Copy, Some(d)) => fo.CopyItem(&it, d, PCWSTR::null(), None)?,
                    (Op::Move, Some(d)) => fo.MoveItem(&it, d, PCWSTR::null(), None)?,
                    _ => fo.DeleteItem(&it, None)?,
                }
            }
            fo.PerformOperations()
        }
    }

    /// Rename through the shell: a file in use gets its "Try again" box and a taken name is asked about (#385).
    /// Like `fileop`, not while ST is borrowed.
    pub fn rename(h: *mut c_void, from: &PathBuf, new: &str) -> Result<()> {
        unsafe {
            let fo: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            fo.SetOwnerWindow(HWND(h))?;
            fo.SetOperationFlags(FOF_ALLOWUNDO)?;
            fo.RenameItem(&item(from)?, PCWSTR(wide(&PathBuf::from(new)).as_ptr()), None)?;
            fo.PerformOperations()
        }
    }

    /// Background thumbnail loader: GetImage for each (era, row, path) asked for, result posted to the main window.
    pub fn start_thumbs(main: isize) -> std::sync::mpsc::Sender<(u32, usize, PathBuf)> {
        let (tx, rx) = std::sync::mpsc::channel::<(u32, usize, PathBuf)>();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            for (era, row, path) in rx {
                if era != super::GEN.load(std::sync::atomic::Ordering::Relaxed) { continue; }
                let norm = PathBuf::from(path.to_string_lossy().replace('/', "\\"));
                let t = super::thumb();
                let Ok(f) = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(PCWSTR(wide(&norm).as_ptr()), None) else { continue };
                let Ok(bmp) = f.GetImage(SIZE { cx: t, cy: t }, SIIGBF_BIGGERSIZEOK) else { continue };
                let padded = pad(bmp.0, t);
                windows_sys::Win32::Graphics::Gdi::DeleteObject(bmp.0 as _);
                if padded.is_null() { continue; }
                let b = Box::new((era, row, padded as isize));
                let _ = PostMessageW(Some(HWND(main as *mut c_void)), super::WM_THUMB, WPARAM(Box::into_raw(b) as usize), LPARAM(0));
            }
        });
        tx
    }

    /// The item's picture, at most `size` on a side, as an HBITMAP the caller deletes. Blocks: for worker threads.
    pub fn image(path: &PathBuf, size: i32) -> Option<isize> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let bmp = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(PCWSTR(wide(path).as_ptr()), None)
                .and_then(|f| f.GetImage(SIZE { cx: size, cy: size }, SIIGBF_RESIZETOFIT));
            CoUninitialize();
            bmp.ok().map(|b| b.0 as isize)
        }
    }

    /// Centers `src` (any size up to `t`, 32-bit with alpha) on a transparent t x t bitmap: ImageList_Add needs exact sizes.
    unsafe fn pad(src: *mut c_void, t: i32) -> *mut c_void {
        use windows_sys::Win32::Graphics::Gdi::*;
        unsafe {
            let mut bm: BITMAP = std::mem::zeroed();
            GetObjectW(src as _, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: t, biHeight: -t, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let mut bits = std::ptr::null_mut();
            let dst = CreateDIBSection(std::ptr::null_mut(), &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if dst.is_null() { return std::ptr::null_mut(); }
            let (dc, sdc) = (CreateCompatibleDC(std::ptr::null_mut()), CreateCompatibleDC(std::ptr::null_mut()));
            let (o1, o2) = (SelectObject(dc, dst), SelectObject(sdc, src as _));
            BitBlt(dc, (t - bm.bmWidth) / 2, (t - bm.bmHeight) / 2, bm.bmWidth, bm.bmHeight, sdc, 0, 0, SRCCOPY);
            SelectObject(dc, o1); SelectObject(sdc, o2);
            DeleteDC(dc); DeleteDC(sdc);
            dst
        }
    }

    /// Like `pad`, but for the grouped icon view: places the thumb() square `src` at the bottom of a thumb() x
    /// (thumb() + top) bitmap, leaving `top` transparent pixels above it for the taller date heading.
    pub unsafe fn pad_group(src: *mut c_void) -> *mut c_void {
        use windows_sys::Win32::Graphics::Gdi::*;
        unsafe {
            let (t, top) = (super::thumb(), super::ui::sc(super::GROUP_HEAD_PAD));
            let mut bm: BITMAP = std::mem::zeroed();
            GetObjectW(src as _, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: t, biHeight: -(t + top), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let mut bits = std::ptr::null_mut();
            let dst = CreateDIBSection(std::ptr::null_mut(), &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if dst.is_null() { return std::ptr::null_mut(); }
            let (dc, sdc) = (CreateCompatibleDC(std::ptr::null_mut()), CreateCompatibleDC(std::ptr::null_mut()));
            let (o1, o2) = (SelectObject(dc, dst), SelectObject(sdc, src as _));
            BitBlt(dc, (t - bm.bmWidth) / 2, top + (t - bm.bmHeight) / 2, bm.bmWidth, bm.bmHeight, sdc, 0, 0, SRCCOPY);
            SelectObject(dc, o1); SelectObject(sdc, o2);
            DeleteDC(dc); DeleteDC(sdc);
            dst
        }
    }

    /// Puts `paths` on the system clipboard like Explorer: the shell's own data object plus the "Preferred DropEffect"
    /// marker (copy or cut), so Ctrl+V works in a real Explorer window and in other file managers.
    pub fn clip_set(h: *mut c_void, paths: &[PathBuf], cut: bool) -> Result<()> {
        unsafe {
            let data: IDataObject = ui(HWND(h), paths)?;
            let fmt = FORMATETC { cfFormat: RegisterClipboardFormatW(w!("Preferred DropEffect")) as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
            let hg = GlobalAlloc(GMEM_MOVEABLE, 4)?;
            *(GlobalLock(hg) as *mut u32) = if cut { DROPEFFECT_MOVE.0 } else { DROPEFFECT_COPY.0 };
            let _ = GlobalUnlock(hg);
            let med = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: hg }, pUnkForRelease: std::mem::ManuallyDrop::new(None) };
            data.SetData(&fmt, &med, true)?; // the data object owns the memory from here
            OleSetClipboard(&data)
        }
    }

    fn has_clipboard_format(name: PCWSTR) -> bool {
        unsafe { IsClipboardFormatAvailable(RegisterClipboardFormatW(name)).is_ok() }
    }

    fn preferred_drop_effect(o: &IDataObject) -> Option<u32> {
        unsafe {
            let fmt = FORMATETC { cfFormat: RegisterClipboardFormatW(w!("Preferred DropEffect")) as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
            let mut m = o.GetData(&fmt).ok()?;
            let p = GlobalLock(m.u.hGlobal) as *const u32;
            let v = (!p.is_null()).then(|| *p);
            let _ = GlobalUnlock(m.u.hGlobal);
            ReleaseStgMedium(&mut m);
            v
        }
    }

    /// What is on the system clipboard as files: (paths, cut?). None = no files there.
    /// Something Paste can take: files, shell items such as a phone's (#160), or virtual files such as RDP's (#617).
    /// Without any of them it is greyed out (#438).
    pub fn can_paste() -> bool {
        unsafe {
            IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok()
                || has_clipboard_format(w!("Shell IDList Array"))
                || has_clipboard_format(w!("FileGroupDescriptorW"))
                || has_clipboard_format(w!("FileGroupDescriptor"))
        }
    }

    pub fn clip_get() -> Option<(Vec<PathBuf>, bool)> {
        unsafe {
            let o = OleGetClipboard().ok()?;
            let paths = hdrop_paths(&o).ok().filter(|p| !p.is_empty())?;
            let cut = preferred_drop_effect(&o).is_some_and(|v| v & DROPEFFECT_MOVE.0 != 0);
            Some((paths, cut))
        }
    }

    pub fn clip_clear() { unsafe { let _ = OleSetClipboard(None); } }

    /// Plain text on the clipboard ("Copy as path").
    pub fn clip_text(h: *mut c_void, text: &str) -> Result<()> {
        use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        unsafe {
            OpenClipboard(Some(HWND(h)))?;
            let put = (|| {
                EmptyClipboard()?;
                let hg = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
                std::ptr::copy_nonoverlapping(wide.as_ptr(), GlobalLock(hg) as *mut u16, wide.len());
                let _ = GlobalUnlock(hg);
                SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(hg.0)))?; // the clipboard owns the memory from here
                Ok(())
            })();
            let _ = CloseClipboard();
            put
        }
    }

    struct Pidls(Vec<*mut ITEMIDLIST>);
    impl Drop for Pidls { fn drop(&mut self) { for p in &self.0 { unsafe { CoTaskMemFree(Some(*p as *const c_void)) }; } } }

    /// Shell menus, clipboard and drag data all use the same item binding.
    fn ui<T: Interface>(h: HWND, paths: &[PathBuf]) -> Result<T> {
        selection_ui(h, paths, super::desk())
    }

    fn selection_ui<T: Interface>(h: HWND, paths: &[PathBuf], desktop: bool) -> Result<T> {
        unsafe {
            let mut abs = Pidls(vec![]);
            for p in paths {
                abs.0.push(SHGetIDListFromObject(&item(p)?)?);
            }
            if desktop && paths.windows(2).any(|p| p[0].parent() != p[1].parent()) {
                // User and Public Desktop files have different filesystem parents. Binding a Public Desktop
                // child ID to the first item's folder can target another file with the same name.
                // Full PIDLs remain relative to their common virtual Desktop parent.
                let ids: Vec<*const ITEMIDLIST> = abs.0.iter().map(|p| p.cast_const()).collect();
                return SHGetDesktopFolder()?.GetUIObjectOf(h, &ids, None);
            }
            let parent: IShellFolder = SHBindToParent(abs.0[0], None)?;
            let kids: Vec<*const ITEMIDLIST> = abs.0.iter().map(|&p| ILFindLastID(p) as *const _).collect();
            parent.GetUIObjectOf(h, &kids, None)
        }
    }

    enum MenuMessages {
        Native(IContextMenu2),
        Themed(IContextMenu3),
    }

    thread_local! { static MENU_MESSAGES: RefCell<Option<MenuMessages>> = const { RefCell::new(None) }; }

    /// Forward popup initialization and drawing back to the Shell, including dynamic submenus.
    /// The opt-in palette also needs the V3 result for native menu mnemonics.
    pub fn menu_msg(m: u32, wp: usize, lp: isize) -> Option<isize> {
        let handled = if matches!(m, super::WM_DRAWITEM | super::WM_MEASUREITEM) { 1 } else { 0 };
        MENU_MESSAGES.with_borrow(|c| unsafe {
            match c.as_ref()? {
                MenuMessages::Themed(cm) => {
                    let mut result = LRESULT(handled);
                    cm.HandleMenuMsg2(m, WPARAM(wp), LPARAM(lp), Some(&mut result)).ok()?;
                    Some(if handled != 0 { handled } else { result.0 })
                }
                MenuMessages::Native(cm) if m != super::WM_MENUCHAR => cm.HandleMenuMsg(m, WPARAM(wp), LPARAM(lp)).ok().map(|_| handled),
                _ => None,
            }
        })
    }

    /// The real shell context menu for `paths`, so 7-Zip/Git/etc. entries show up. `extra` = our own items on top
    /// (ids above the shell's range); returns the one picked, None when the shell handled the pick or nothing was picked.
    /// The name Windows shows for its own "Send to > Compressed (zipped) folder": the stem of the .ZFSendToTarget file in SendTo.
    pub(crate) fn system_zip_name() -> Option<String> {
        let dir = PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\SendTo");
        let f = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ZFSendToTarget")))?;
        f.file_stem().map(|s| s.to_string_lossy().into_owned())
    }

    /// Takes Windows' own zip entry out of the menu: our "Compress to ZIP" is the one. (Menus of other zip tools, 7-Zip etc., stay.)
    unsafe fn hide_system_zip(cm: &IContextMenu, menu: HMENU) {
        use windows::Win32::UI::WindowsAndMessaging::{DeleteMenu, GetMenuItemCount, GetMenuStringW, GetSubMenu, MF_BYPOSITION};
        let Some(name) = system_zip_name() else { return };
        // WM_INITMENUPOPUP: the Send to submenu fills itself only when it is opened
        if let Ok(c2) = cm.cast::<IContextMenu2>() { let _ = unsafe { c2.HandleMenuMsg(0x0117, WPARAM(menu.0 as usize), LPARAM(0)) }; }
        unsafe fn strip(m: HMENU, name: &str) { unsafe {
            for i in (0..GetMenuItemCount(Some(m)).max(0)).rev() {
                let mut b = [0u16; 256];
                let n = GetMenuStringW(m, i as u32, Some(&mut b), MF_BYPOSITION);
                if String::from_utf16_lossy(&b[..n.max(0) as usize]).replace('&', "").eq_ignore_ascii_case(name) {
                    let _ = DeleteMenu(m, i as u32, MF_BYPOSITION);
                    continue;
                }
                let sub = GetSubMenu(m, i);
                if !sub.is_invalid() { strip(sub, name); }
            }
        } }
        unsafe { strip(menu, &name) };
    }

    /// Replace the Shell's Home pin verbs without changing its other command IDs.
    fn hide_shell_pins(cm: &IContextMenu, menu: HMENU) {
        unsafe {
            for pos in (0..GetMenuItemCount(Some(menu)).max(0)).rev() {
                let id = GetMenuItemID(menu, pos);
                if !(1..=0x7FFF).contains(&id) { continue; }
                let mut verb = [0u16; 64];
                if cm.GetCommandString((id - 1) as usize, GCS_VERBW, None, PSTR(verb.as_mut_ptr().cast()), verb.len() as u32).is_err() { continue; }
                let end = verb.iter().position(|&c| c == 0).unwrap_or(verb.len());
                let verb = String::from_utf16_lossy(&verb[..end]);
                if verb.eq_ignore_ascii_case("pintohome") || verb.eq_ignore_ascii_case("unpinfromhome") {
                    let _ = DeleteMenu(menu, pos as u32, MF_BYPOSITION);
                }
            }
        }
    }

    unsafe extern "system" fn collect(h: HWND, lp: LPARAM) -> BOOL {
        unsafe { (*(lp.0 as *mut Vec<isize>)).push(h.0 as isize); }
        TRUE
    }

    pub(crate) fn top_windows() -> Vec<isize> {
        let mut v: Vec<isize> = vec![];
        unsafe { let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize)); }
        v
    }

    /// Dialogs the shell opens for a command ("Open with" > choose another app, Properties) can land partly off screen on some
    /// setups. For a few seconds after the command, any new window that sticks out of its monitor is moved back inside.
    pub(crate) fn keep_on_screen(before: Vec<isize>) {
        std::thread::spawn(move || unsafe {
            for _ in 0..40 {
                std::thread::sleep(std::time::Duration::from_millis(150));
                for h in top_windows().into_iter().filter(|h| !before.contains(h)) {
                    let h = HWND(h as *mut c_void);
                    let mut r = RECT::default();
                    if !IsWindowVisible(h).as_bool() || IsZoomed(h).as_bool() || GetWindowRect(h, &mut r).is_err() || r.right <= r.left { continue; }
                    let mut mi = windows::Win32::Graphics::Gdi::MONITORINFO { cbSize: size_of::<windows::Win32::Graphics::Gdi::MONITORINFO>() as u32, ..Default::default() };
                    let mon = windows::Win32::Graphics::Gdi::MonitorFromWindow(h, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST);
                    if !windows::Win32::Graphics::Gdi::GetMonitorInfoW(mon, &mut mi).as_bool() { continue; }
                    let a = mi.rcWork;
                    if r.right - r.left > a.right - a.left || r.bottom - r.top > a.bottom - a.top { continue; } // maximized-like: not a stray dialog
                    let x = r.left.min(a.right - (r.right - r.left)).max(a.left);
                    let y = r.top.min(a.bottom - (r.bottom - r.top)).max(a.top);
                    if (x, y) != (r.left, r.top) {
                        let _ = SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
            }
        });
    }

    pub enum MenuChoice { Dismissed, Shell, Custom(u32) }

    pub fn show(h: *mut c_void, paths: &[PathBuf], extra: &[(u32, &str)], at: Option<windows_sys::Win32::Foundation::POINT>) -> Result<MenuChoice> {
        unsafe {
            let hwnd = HWND(h);
            let pt = match at {
                Some(at) => POINT { x: at.x, y: at.y },
                None => {
                    let mut pt = POINT::default();
                    GetCursorPos(&mut pt)?;
                    pt
                }
            };
            let cm: IContextMenu = ui(hwnd, paths)?;
            let menu = CreatePopupMenu()?;
            let mut popup = super::menu::Popup::new(menu.0);
            // Shift: the extended verbs like in Explorer, "Copy as path" among them (#239)
            let shift = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) < 0; // VK_SHIFT
            cm.QueryContextMenu(menu, 0, 1, 0x7FFF, if shift { CMF_NORMAL | CMF_EXTENDEDVERBS } else { CMF_NORMAL }).ok()?;
            hide_system_zip(&cm, menu);
            if extra.iter().any(|&(id, _)| id == super::MENU_PIN) { hide_shell_pins(&cm, menu); }
            if !extra.is_empty() {
                let _ = InsertMenuW(menu, 0, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
                for (id, text) in extra.iter().rev() {
                    let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
                    let _ = InsertMenuW(menu, 0, MF_BYPOSITION | MF_STRING, *id as usize, PCWSTR(t.as_ptr()));
                }
            }
            if super::desk() && super::desktop_menu_theme().exists() { popup.apply_shell_theme(); }
            let themed = if super::menu::themed_shell_active() {
                cm.cast::<IContextMenu3>().ok().map(MenuMessages::Themed)
            } else { None };
            MENU_MESSAGES.set(themed.or_else(|| cm.cast::<IContextMenu2>().ok().map(MenuMessages::Native)));
            let id = TrackPopupMenuEx(menu, TPM_RETURNCMD.0 | TPM_RIGHTBUTTON.0, pt.x, pt.y, hwnd, None).0;
            MENU_MESSAGES.set(None);
            if id == 0 || extra.iter().any(|e| e.0 as i32 == id) {
                return Ok(if id == 0 { MenuChoice::Dismissed } else { MenuChoice::Custom(id as u32) });
            }
            if id > 0 {
                // ptInvoke: without it dialogs the shell opens ("Open with" > choose another app) land off screen
                let ci = CMINVOKECOMMANDINFOEX {
                    cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                    fMask: CMIC_MASK_PTINVOKE,
                    hwnd,
                    lpVerb: PCSTR((id - 1) as usize as *const u8),
                    nShow: SW_SHOWNORMAL.0,
                    ptInvoke: pt,
                    ..Default::default()
                };
                let before = top_windows();
                cm.InvokeCommand(&ci as *const _ as *const CMINVOKECOMMANDINFO)?;
                keep_on_screen(before);
            }
            Ok(MenuChoice::Shell)
        }
    }

    #[test]
    fn mixed_desktop_selection_keeps_same_named_files_distinct() {
        use std::fs;

        init();
        let root = std::env::temp_dir().join(format!("rx-mixed-desktop-{}", std::process::id()));
        let paths = [root.join("user").join("same.txt"), root.join("public").join("same.txt")];
        for path in &paths {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"desktop selection fixture").unwrap();
        }
        unsafe {
            let data: IDataObject = selection_ui(HWND::default(), &paths, true).unwrap();
            let selected = hdrop_paths(&data).unwrap();
            let cm: IContextMenu = selection_ui(HWND::default(), &paths, true).unwrap();
            let menu = CreatePopupMenu().unwrap();
            let loaded = cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL);
            let menu_items = GetMenuItemCount(Some(menu));
            DestroyMenu(menu).unwrap();
            // the shell answers with long names, TEMP may be a short one (RUNNER~1 on CI)
            let real = |v: &[PathBuf]| { let mut v: Vec<PathBuf> = v.iter().map(|p| fs::canonicalize(p).unwrap()).collect(); v.sort(); v };
            let (got, want) = (real(&selected), real(&paths));
            fs::remove_dir_all(root).unwrap();
            assert_eq!(got, want);
            loaded.ok().unwrap();
            assert!(menu_items > 0);
        }
    }

    #[cfg(test)]
    pub fn menu_dump(paths: &[PathBuf]) -> Vec<String> {
        use windows::Win32::UI::WindowsAndMessaging::{GetMenuItemCount, GetMenuItemID, GetMenuStringW, GetSubMenu, MF_BYPOSITION};
        fn walk(m: HMENU, depth: usize, out: &mut Vec<String>) {
            unsafe {
                for i in 0..GetMenuItemCount(Some(m)).max(0) as u32 {
                    let mut b = [0u16; 256];
                    let n = GetMenuStringW(m, i, Some(&mut b), MF_BYPOSITION);
                    out.push(format!("{}{} (id {})", "  ".repeat(depth), String::from_utf16_lossy(&b[..n.max(0) as usize]), GetMenuItemID(m, i as i32)));
                    let sub = GetSubMenu(m, i as i32);
                    if !sub.is_invalid() { walk(sub, depth + 1, out); }
                }
            }
        }
        let mut out = vec![];
        unsafe {
            let cm: IContextMenu = ui(HWND::default(), paths).unwrap();
            let menu = CreatePopupMenu().unwrap();
            cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL).ok().unwrap();
            hide_system_zip(&cm, menu);
            walk(menu, 0, &mut out);
        }
        out
    }

    /// Starts an OLE drag of `paths` with an Explorer-style translucent drag ghost (blocks until dropped).
    pub fn drag(h: *mut c_void, list: *mut c_void, paths: &[PathBuf], drag_bmp: Option<(*mut c_void, i32, i32)>) -> Result<()> {
        unsafe {
            let hwnd = HWND(h);
            let data: IDataObject = ui(hwnd, paths)?;
            if let Ok(helper) = CoCreateInstance::<_, IDragSourceHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) {
                if let Some((hbmp, bw, bh)) = drag_bmp.filter(|(b, w, h)| !b.is_null() && *w > 0 && *h > 0) {
                    let shdi = SHDRAGIMAGE { sizeDragImage: SIZE { cx: bw, cy: bh }, ptOffset: POINT { x: bw / 2, y: bh / 2 }, hbmpDragImage: windows::Win32::Graphics::Gdi::HBITMAP(hbmp), crColorKey: COLORREF(0x00FF_00FF) };
                    if helper.InitializeFromBitmap(&shdi, &data).is_err() { let _ = windows::Win32::Graphics::Gdi::DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(hbmp)); }
                } else if !list.is_null() {
                    let _ = helper.InitializeFromWindow(Some(HWND(list)), None, &data);
                }
            } else if let Some((hbmp, ..)) = drag_bmp.filter(|(b, ..)| !b.is_null()) {
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(hbmp));
            }
            SHDoDragDrop(Some(hwnd), &data, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK)?;
            Ok(())
        }
    }

    fn hdrop_paths(o: &IDataObject) -> Result<Vec<PathBuf>> {
        unsafe {
            let fmt = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
            let mut med = o.GetData(&fmt)?;
            let hd = HDROP(med.u.hGlobal.0);
            let mut out = vec![];
            for i in 0..DragQueryFileW(hd, u32::MAX, None) {
                let mut buf = vec![0u16; DragQueryFileW(hd, i, None) as usize + 1];
                let n = DragQueryFileW(hd, i, Some(&mut buf)) as usize;
                out.push(PathBuf::from(String::from_utf16_lossy(&buf[..n])));
            }
            ReleaseStgMedium(&mut med);
            Ok(out)
        }
    }

    #[implement(IDropTarget)]
    struct DropT { main: isize, own: isize, dragged: std::cell::RefCell<Vec<PathBuf>>, lit: std::cell::Cell<isize>, helper: Option<IDropTargetHelper> }

    /// Same drive moves, another drive copies, Ctrl forces a copy, Shift a move, like Explorer.
    fn copies(k: MODIFIERKEYS_FLAGS, from: Option<&PathBuf>, to: &std::path::Path) -> bool {
        k.0 & 8 != 0 || (k.0 & 4 == 0 && from.and_then(|p| p.components().next()) != to.components().next()) // 8 = MK_CONTROL, 4 = MK_SHIFT
    }

    /// What a drop onto `to` really has to do: nothing for a folder onto itself, or a move into the folder it is in.
    pub(super) fn to_do(paths: Vec<PathBuf>, to: &std::path::Path, copy: bool) -> Vec<PathBuf> {
        paths.into_iter().filter(|p| p != to && (copy || p.parent() != Some(to))).collect()
    }

    impl DropT {
        /// The folder a drop at screen point `pt` goes into, lighting what the pointer is over (#187): a folder of the
        /// left pane, a folder row (or desktop icon), else the folder shown.
        fn target(&self, pt: &POINTL) -> Option<PathBuf> {
            use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::ScreenToClient};
            let mut p = POINT { x: pt.x, y: pt.y };
            let nav = super::ui::nav_window();
            if self.own == nav {
                unsafe { ScreenToClient(nav as _, &mut p) };
                let hit = super::ui::nav_at(p.y);
                super::ui::nav_hot(hit.as_ref().map_or(-1, |h| h.0 as i32));
                return hit.map(|h| h.1).filter(|p| !super::this_pc(p));
            }
            let list = super::ST.with_borrow(|st| st.list);
            unsafe { ScreenToClient(list, &mut p) };
            let mut ht: super::LVHITTESTINFO = unsafe { std::mem::zeroed() };
            ht.pt = p;
            let i = super::put(list, super::LVM_HITTEST, 0, &mut ht as *mut _ as isize);
            let row = super::ST.with_borrow(|st| usize::try_from(i).ok().and_then(|i| st.rows.get(i)).filter(|r| (r.dir || r.name == super::BIN) && !r.hdr).map(|r| st.dir.join(&r.name)));
            // a folder that is being dragged is no target for itself
            let row = row.filter(|t| !self.dragged.borrow().contains(t));
            self.light(if row.is_some() { i } else { -1 });
            if super::in_zip() { return None; } // nothing can be dropped into an archive
            row.or_else(|| {
                let dir = super::cur_dir();
                (!super::this_pc(&dir)).then_some(dir)
            })
        }

        fn light(&self, i: isize) {
            let old = self.lit.replace(i);
            if old == i { return; }
            let list = super::ST.with_borrow(|st| st.list);
            for (row, state) in [(old, 0), (i, super::LVIS_DROPHILITED)] {
                if row < 0 { continue; }
                let mut it: super::LVITEMW = unsafe { std::mem::zeroed() };
                it.stateMask = super::LVIS_DROPHILITED;
                it.state = state;
                super::put(list, super::LVM_SETITEMSTATE, row as usize, &it as *const _ as isize);
                super::put(list, super::LVM_REDRAWITEMS, row as usize, row);
            }
            if super::desk() { unsafe { super::desk_alpha::request_render(list) }; }
        }

        fn unlight(&self) {
            if self.own == super::ui::nav_window() { super::ui::nav_hot(-1); } else { self.light(-1); }
        }

        unsafe fn offer(&self, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) {
            let to = self.target(pt);
            unsafe {
                *e = match to {
                    None => DROPEFFECT_NONE,
                    Some(to) if super::is_bin(&to) => DROPEFFECT_MOVE,
                    Some(to) if copies(k, self.dragged.borrow().first(), &to) => DROPEFFECT_COPY,
                    Some(_) => DROPEFFECT_MOVE,
                }
            };
        }
        fn notify_drop(&self, o: &Ref<'_, IDataObject>, pt: &POINTL, eff: DROPEFFECT) {
            if let (Some(h), Ok(obj)) = (&self.helper, o.ok()) {
                let p = POINT { x: pt.x, y: pt.y };
                unsafe { let _ = h.Drop(obj, &p, eff); }
            }
        }
    }

    impl IDropTarget_Impl for DropT_Impl {
        fn DragEnter(&self, o: Ref<'_, IDataObject>, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
            *self.dragged.borrow_mut() = o.ok().and_then(hdrop_paths).unwrap_or_default();
            unsafe {
                self.offer(k, pt, e);
                if let (Some(h), Ok(obj)) = (&self.helper, o.ok()) {
                    let p = POINT { x: pt.x, y: pt.y };
                    let _ = h.DragEnter(HWND(self.own as *mut c_void), obj, &p, *e);
                }
            }
            Ok(())
        }
        fn DragOver(&self, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
            unsafe {
                self.offer(k, pt, e);
                if let Some(h) = &self.helper { let p = POINT { x: pt.x, y: pt.y }; let _ = h.DragOver(&p, *e); }
            }
            Ok(())
        }
        fn DragLeave(&self) -> Result<()> {
            self.unlight();
            if let Some(h) = &self.helper { unsafe { let _ = h.DragLeave(); } }
            Ok(())
        }
        fn Drop(&self, o: Ref<'_, IDataObject>, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
            let to = self.target(pt);
            self.unlight();
            if super::desk::dragging() {
                // desktop icons dropped back on the desktop: a move of the icons, not of the files (the dragger finishes it)
                super::desk::dropped_here((pt.x, pt.y));
                unsafe { *e = DROPEFFECT_NONE };
                self.notify_drop(&o, pt, DROPEFFECT_NONE);
                return Ok(());
            }
            let Some(to) = to else {
                unsafe { *e = DROPEFFECT_NONE };
                self.notify_drop(&o, pt, DROPEFFECT_NONE);
                return Ok(());
            };
            let paths = hdrop_paths(o.ok()?)?;
            if super::is_bin(&to) {
                // onto the Recycle Bin icon: into the bin, undoable, like Explorer
                unsafe { *e = DROPEFFECT_MOVE };
                self.notify_drop(&o, pt, DROPEFFECT_MOVE);
                let _ = fileop(self.main as *mut c_void, Op::Delete, &paths, &to);
                unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), super::WM_APP, WPARAM(0), LPARAM(0)); }
                return Ok(());
            }
            if paths.iter().all(|p| super::recycle::bin_item(p).is_some()) {
                unsafe { *e = DROPEFFECT_NONE }; // done here: the source must not delete anything
                self.notify_drop(&o, pt, DROPEFFECT_NONE);
                let failed = paths.iter().filter(|p| super::recycle::restore_into(p, &to).is_err()).count();
                unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), super::WM_APP, WPARAM(0), LPARAM(0)); }
                return if failed == 0 { Ok(()) } else { Err(E_FAIL.into()) };
            }
            let copy = copies(k, paths.first(), &to);
            let paths = to_do(paths, &to, copy);
            if paths.is_empty() {
                unsafe { *e = DROPEFFECT_NONE };
                self.notify_drop(&o, pt, DROPEFFECT_NONE);
                return Ok(());
            }
            let eff = if copy { DROPEFFECT_COPY } else { DROPEFFECT_MOVE };
            unsafe { *e = eff };
            self.notify_drop(&o, pt, eff);
            let _ = fileop(self.main as *mut c_void, if copy { Op::Copy } else { Op::Move }, &paths, &to);
            unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), super::WM_APP, WPARAM(0), LPARAM(0)); }
            Ok(())
        }
    }

    pub fn register_drop(list: *mut c_void, main: isize) -> Result<()> {
        let helper = unsafe { CoCreateInstance::<_, IDropTargetHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok() };
        let t: IDropTarget = DropT { main, own: list as isize, dragged: Default::default(), lit: std::cell::Cell::new(-1), helper }.into();
        unsafe { RegisterDragDrop(HWND(list), &t) }
    }

    /// Files dropped onto a tab go into that tab's folder; held over another tab for a moment, that tab opens, so they
    /// can be dropped into its list (or a second window's) instead.
    #[implement(IDropTarget)]
    struct TabDrop { main: isize, chrome: isize, first: std::cell::RefCell<Option<PathBuf>> }

    thread_local! { static OVER: std::cell::Cell<Option<(usize, std::time::Instant)>> = const { std::cell::Cell::new(None) }; }

    impl TabDrop {
        /// The tab under the drag and its folder, when something can be dropped there (not into an open archive).
        fn target(&self, pt: &POINTL) -> Option<(usize, PathBuf)> {
            let mut p = windows_sys::Win32::Foundation::POINT { x: pt.x, y: pt.y };
            let i = unsafe {
                windows_sys::Win32::Graphics::Gdi::ScreenToClient(self.chrome as _, &mut p);
                super::ui::tab_at(self.chrome as _, p.x, p.y)?
            };
            let dir = super::ST.with(|c| c.try_borrow().ok().and_then(|s| s.tabs.get(i).cloned()))?;
            dir.is_dir().then_some((i, dir))
        }

        fn over(&self, k: MODIFIERKEYS_FLAGS, pt: &POINTL) -> DROPEFFECT {
            let Some((i, _)) = self.target(pt) else {
                OVER.set(None);
                return DROPEFFECT_NONE;
            };
            let active = super::ST.with(|c| c.try_borrow().map_or(i, |s| s.active));
            match OVER.get() {
                Some((j, since)) if j == i => {
                    if i != active && since.elapsed().as_millis() > 700 {
                        // the tab opens under the pointer, like a browser's
                        unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), super::ui::WM_UI, WPARAM(1), LPARAM(i as isize)); }
                        OVER.set(None);
                    }
                }
                _ => OVER.set(Some((i, std::time::Instant::now()))),
            }
            if copies(k, self.first.borrow().as_ref(), &self.target(pt).map(|t| t.1).unwrap_or_default()) { DROPEFFECT_COPY } else { DROPEFFECT_MOVE }
        }
    }

    impl IDropTarget_Impl for TabDrop_Impl {
        fn DragEnter(&self, o: Ref<'_, IDataObject>, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
            *self.first.borrow_mut() = o.ok().ok().and_then(|o| hdrop_paths(o).ok()).and_then(|v| v.into_iter().next());
            unsafe { *e = self.over(k, pt) };
            Ok(())
        }
        fn DragOver(&self, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> { unsafe { *e = self.over(k, pt) }; Ok(()) }
        fn DragLeave(&self) -> Result<()> { OVER.set(None); Ok(()) }
        fn Drop(&self, o: Ref<'_, IDataObject>, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
            OVER.set(None);
            unsafe { *e = DROPEFFECT_NONE };
            let Some((_, to)) = self.target(pt) else { return Ok(()) };
            let paths = hdrop_paths(o.ok()?)?;
            // like the list: same drive moves, other drive copies, Ctrl forces copy; a folder never goes into itself
            let copy = copies(k, paths.first(), &to);
            let paths: Vec<PathBuf> = to_do(paths, &to, copy).into_iter().filter(|p| !to.starts_with(p)).collect();
            if paths.is_empty() { return Ok(()); }
            unsafe { *e = if copy { DROPEFFECT_COPY } else { DROPEFFECT_MOVE } };
            let _ = fileop(self.main as *mut c_void, if copy { Op::Copy } else { Op::Move }, &paths, &to);
            unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), WM_APP, WPARAM(0), LPARAM(0)); }
            Ok(())
        }
    }

    pub fn register_tab_drop(chrome: *mut c_void, main: isize) -> Result<()> {
        let t: IDropTarget = TabDrop { main, chrome: chrome as isize, first: Default::default() }.into();
        unsafe { RegisterDragDrop(HWND(chrome), &t) }
    }

    #[cfg(test)]
    mod drop_tests {
        use std::path::PathBuf;

        #[test]
        fn a_drop_that_changes_nothing_is_skipped() {
            let p = |s: &str| PathBuf::from(s);
            let to = p(r"C:\a");
            let list = || vec![p(r"C:\a"), p(r"C:\a\x.txt"), p(r"C:\b\y.txt")];
            assert_eq!(super::to_do(list(), &to, false), [p(r"C:\b\y.txt")]);
            assert_eq!(super::to_do(list(), &to, true), [p(r"C:\a\x.txt"), p(r"C:\b\y.txt")]); // Ctrl: a copy next to it
        }

        #[test]
        fn ctrl_copies_and_shift_moves_like_explorer() {
            let (c, d) = (PathBuf::from(r"C:\a\x.txt"), PathBuf::from(r"D:\b"));
            let copies = |keys, to: &PathBuf| super::copies(super::MODIFIERKEYS_FLAGS(keys), Some(&c), to);
            assert!(copies(0, &d)); // another drive copies
            assert!(!copies(0, &PathBuf::from(r"C:\b"))); // the same drive moves
            assert!(copies(8, &PathBuf::from(r"C:\b"))); // Ctrl
            assert!(!copies(4, &d)); // Shift
            assert!(copies(12, &d)); // Ctrl wins over Shift
        }

        #[test]
        fn paste_data_object_transfers_virtual_rdp_files() {
            use windows::{core::*, Win32::{Foundation::*, System::{Com::*, DataExchange::RegisterClipboardFormatW, Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock}, Ole::*}, UI::Shell::*}};

            #[implement(IDataObject)]
            struct VirtualFiles {
                cf_desc: u16,
                cf_contents: u16,
                cf_effect: u16,
                items: Vec<(String, bool, Vec<u8>)>,
            }

            impl IDataObject_Impl for VirtualFiles_Impl {
                fn GetData(&self, f: *const FORMATETC) -> Result<STGMEDIUM> {
                    unsafe {
                        let f = &*f;
                        if f.cfFormat == self.cf_desc && (f.tymed & TYMED_HGLOBAL.0 as u32) != 0 {
                            let header = size_of::<u32>();
                            let elem = size_of::<FILEDESCRIPTORW>();
                            let hg = GlobalAlloc(GMEM_MOVEABLE, header + elem * self.items.len())?;
                            let base = GlobalLock(hg) as *mut u8;
                            std::ptr::write_unaligned(base as *mut u32, self.items.len() as u32);
                            for (i, (name, is_dir, data)) in self.items.iter().enumerate() {
                                let mut fd: FILEDESCRIPTORW = std::mem::zeroed();
                                fd.dwFlags = (FD_ATTRIBUTES.0 | FD_FILESIZE.0) as u32;
                                fd.dwFileAttributes = if *is_dir { 0x10 } else { 0x80 };
                                fd.nFileSizeLow = data.len() as u32;
                                let mut buf = [0u16; 260];
                                for (dst, src) in buf.iter_mut().zip(name.encode_utf16()) {
                                    *dst = src;
                                }
                                fd.cFileName = buf;
                                std::ptr::write_unaligned(base.add(header + i * elem) as *mut FILEDESCRIPTORW, fd);
                            }
                            let _ = GlobalUnlock(hg);
                            return Ok(STGMEDIUM {
                                tymed: TYMED_HGLOBAL.0 as u32,
                                u: STGMEDIUM_0 { hGlobal: hg },
                                pUnkForRelease: std::mem::ManuallyDrop::new(None),
                            });
                        }
                        if f.cfFormat == self.cf_contents && (f.tymed & TYMED_ISTREAM.0 as u32) != 0 {
                            let idx = usize::try_from(f.lindex).map_err(|_| Error::from(DV_E_LINDEX))?;
                            let (_, _, data) = self.items.get(idx).ok_or_else(|| Error::from(DV_E_LINDEX))?;
                            let stm = SHCreateMemStream(Some(data)).ok_or_else(|| Error::from(E_OUTOFMEMORY))?;
                            return Ok(STGMEDIUM {
                                tymed: TYMED_ISTREAM.0 as u32,
                                u: STGMEDIUM_0 { pstm: std::mem::ManuallyDrop::new(Some(stm)) },
                                pUnkForRelease: std::mem::ManuallyDrop::new(None),
                            });
                        }
                        if f.cfFormat == self.cf_effect && (f.tymed & TYMED_HGLOBAL.0 as u32) != 0 {
                            let hg = GlobalAlloc(GMEM_MOVEABLE, 4)?;
                            *(GlobalLock(hg) as *mut u32) = DROPEFFECT_COPY.0;
                            let _ = GlobalUnlock(hg);
                            return Ok(STGMEDIUM {
                                tymed: TYMED_HGLOBAL.0 as u32,
                                u: STGMEDIUM_0 { hGlobal: hg },
                                pUnkForRelease: std::mem::ManuallyDrop::new(None),
                            });
                        }
                        Err(DV_E_FORMATETC.into())
                    }
                }
                fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> { Err(E_NOTIMPL.into()) }
                fn QueryGetData(&self, f: *const FORMATETC) -> HRESULT {
                    unsafe {
                        let f = &*f;
                        let ok = (f.cfFormat == self.cf_desc && (f.tymed & TYMED_HGLOBAL.0 as u32) != 0)
                            || (f.cfFormat == self.cf_contents && (f.tymed & TYMED_ISTREAM.0 as u32) != 0 && (f.lindex == -1 || (f.lindex >= 0 && (f.lindex as usize) < self.items.len())))
                            || (f.cfFormat == self.cf_effect && (f.tymed & TYMED_HGLOBAL.0 as u32) != 0);
                        if ok { S_OK } else { DV_E_FORMATETC }
                    }
                }
                fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
                    unsafe { if !out.is_null() { (*out).ptd = std::ptr::null_mut(); } }
                    DATA_S_SAMEFORMATETC
                }
                fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> { Ok(()) }
                fn EnumFormatEtc(&self, dir: u32) -> Result<IEnumFORMATETC> {
                    if dir != DATADIR_GET.0 as u32 {
                        return Err(E_NOTIMPL.into());
                    }
                    let fmts = [
                        FORMATETC { cfFormat: self.cf_desc, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 },
                        FORMATETC { cfFormat: self.cf_contents, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_ISTREAM.0 as u32 },
                        FORMATETC { cfFormat: self.cf_effect, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 },
                    ];
                    unsafe { SHCreateStdEnumFmtEtc(&fmts) }
                }
                fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<'_, IAdviseSink>) -> Result<u32> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
                fn DUnadvise(&self, _: u32) -> Result<()> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
                fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> { Err(OLE_E_ADVISENOTSUPPORTED.into()) }
            }

            unsafe { let _ = OleInitialize(None); }
            let dir = std::env::temp_dir().join(format!("rust-explorer-rdp-test-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();

            let data: IDataObject = unsafe {
                VirtualFiles {
                    cf_desc: RegisterClipboardFormatW(w!("FileGroupDescriptorW")) as u16,
                    cf_contents: RegisterClipboardFormatW(w!("FileContents")) as u16,
                    cf_effect: RegisterClipboardFormatW(w!("Preferred DropEffect")) as u16,
                    items: vec![
                        ("hello.txt".into(), false, b"from rdp".to_vec()),
                        ("sub".into(), true, vec![]),
                        (r"sub\nested.txt".into(), false, b"nested payload".to_vec()),
                    ],
                }.into()
            };

            // Verify IFileOperation::CopyItems alone rejects virtual FileGroupDescriptorW data (reproduces #617)
            let copy_items_hr = unsafe {
                let fo: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL).unwrap();
                let dest = super::item(&dir).unwrap();
                fo.CopyItems(&data, &dest)
            };
            assert!(copy_items_hr.is_err(), "expected IFileOperation::CopyItems to reject virtual FileGroupDescriptorW data");

            // Verify paste_data_object succeeds and materializes both files and subdirectories
            super::paste_data_object(HWND::default(), &data, &dir).expect("paste_data_object should transfer virtual files");
            assert_eq!(std::fs::read(dir.join("hello.txt")).unwrap(), b"from rdp");
            assert_eq!(std::fs::read(dir.join("sub").join("nested.txt")).unwrap(), b"nested payload");

            // Verify non-file virtual data objects (e.g. plain text / URLs) are not pasted as files
            let empty_data: IDataObject = VirtualFiles {
                cf_desc: 0,
                cf_contents: 0,
                cf_effect: 0,
                items: vec![],
            }.into();
            assert!(!super::has_virtual_files(&empty_data));
            assert!(super::paste_data_object(HWND::default(), &empty_data, &dir).is_err());

            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

/// The desktop's own logic: icons stay where the user puts them (positions saved per name), dropping one onto a folder
/// icon moves it into the folder, and a host window for Wallpaper Engine (it draws behind the icons).
mod desk {
    #![allow(unsafe_op_in_unsafe_fn)]
    use super::*;
    use std::{cell::Cell, collections::{HashMap, HashSet}};
    use windows_sys::Win32::Graphics::Gdi::{FillRect, HDC, ScreenToClient};

    pub const SPAWN_WORKERW: u32 = 0x052C; // what wallpaper apps send to "Progman" to get a window behind the icons

    thread_local! {
        static DRAG_FROM: Cell<Option<(i32, i32)>> = const { Cell::new(None) }; // our own icon drag: where it started (list coords)
        static DROP_AT: Cell<Option<(i32, i32)>> = const { Cell::new(None) }; // ...and where it was dropped (screen coords)
        static WORKERW: Cell<isize> = const { Cell::new(0) };
    }

    /// The live-wallpaper window follows the desktop's size (monitors added, removed or resized).
    pub unsafe fn size_workerw(cw: i32, ch: i32) {
        let ww = WORKERW.get() as HWND;
        if !ww.is_null() && IsWindow(ww) != 0 {
            MoveWindow(ww, 0, 0, cw, ch, 1);
        }
    }

    pub fn pos_file() -> PathBuf {
        PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join(r"rust-explorer\desktop-icons.txt")
    }

    /// Saved icon positions: name -> (x, y), from the top left of the primary monitor's icon area.
    fn parse_saved(text: &str) -> HashMap<String, (i32, i32)> {
        text.lines().filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.to_string()))
        }).map(|(x, y, n): (i32, i32, String)| (n, (x, y))).collect()
    }

    /// The positions file starts with the cell they were laid out in: `#cell<TAB>width<TAB>height` (the list's spacing).
    /// Builds before it wrote none and read the line as no position (its first field is no number).
    const CELL_LINE: &str = "#cell";
    fn parse_cell(text: &str) -> Option<(i32, i32)> {
        let mut p = text.lines().next()?.split('\t');
        if p.next()? != CELL_LINE { return None; }
        let (w, h) = (p.next()?.trim().parse().ok()?, p.next()?.trim().parse().ok()?);
        (w > 0 && h > 0).then_some((w, h))
    }

    /// The list's cell (icon spacing).
    fn spacing(list: HWND) -> (i32, i32) {
        let s = put(list, LVM_GETITEMSPACING, 0, 0) as u32;
        (((s & 0xFFFF) as i32).max(1), ((s >> 16) as i32).max(1))
    }

    fn names() -> Vec<String> { ST.with_borrow(|st| st.rows.iter().map(|r| r.name.clone()).collect()) }

    /// Where the primary monitor's icon area starts in list pixels. Positions are relative to it, so a monitor plugged in on
    /// the left or a bar on top does not shift the saved icons.
    fn origin() -> (i32, i32) {
        let (vx, vy, ..) = virt();
        (-vx + desk_sides().0, -vy + desk_top())
    }

    /// The edge of the desktop's icons in pixels: the list's image list, else what apply_icon_size makes.
    fn icon_px(list: HWND) -> i32 {
        let il = put(list, LVM_GETIMAGELIST, LVSIL_NORMAL as usize, 0);
        let (mut w, mut h) = (0, 0);
        if il != 0 && unsafe { ImageList_GetIconSize(il as _, &mut w, &mut h) } != 0 && w > 0 { return w; }
        ui::sc(crate::desk_metrics::desktop_metrics(desktop_scale()).0).max(1)
    }

    /// Where the list draws item `i`'s icon centre, measured from the item's position (LVM_GETITEMPOSITION). The large icon
    /// view puts the icon in the middle of a box about as wide as the spacing, so the position is not the icon's corner;
    /// measured rather than assumed, as the offset is the list's own business.
    fn icon_centre(list: HWND, i: usize, px: i32) -> (i32, i32) {
        let (mut p, mut o) = (POINT { x: 0, y: 0 }, POINT { x: 0, y: 0 });
        let mut r = RECT { left: LVIR_ICON as i32, ..Default::default() };
        if put(list, LVM_GETITEMPOSITION, i, &mut p as *mut _ as isize) == 0 || put(list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize) == 0 || r.right <= r.left {
            return (px / 2, px / 2);
        }
        put(list, LVM_GETORIGIN, 0, &mut o as *mut _ as isize);
        // the item rectangle is in client coordinates, the position in view coordinates (view = client + origin)
        ((r.left + r.right) / 2 + o.x - p.x, (r.top + r.bottom) / 2 + o.y - p.y)
    }

    /// From a cell's top left corner to the list position of the item shown in it, given where the list draws an icon's
    /// centre from the item's position: the icon centred across the cell, its top `pad_top` below the cell's top, where the
    /// drawn tile (desk_alpha) starts. Saved positions stay cell corners.
    pub(crate) fn cell_to_item(cell_w: i32, px: i32, pad_top: i32, centre: (i32, i32)) -> (i32, i32) {
        (cell_w / 2 - centre.0, pad_top + px / 2 - centre.1)
    }

    /// The offset from item `i`'s cell corner to its list position (cell_to_item with the list's own spacing and icons).
    fn item_shift(list: HWND, i: usize) -> (i32, i32) {
        let s = put(list, LVM_GETITEMSPACING, 0, 0) as u32;
        let px = icon_px(list);
        cell_to_item(((s & 0xFFFF) as i32).max(1), px, desk_alpha::tile_pad_top(), icon_centre(list, i, px))
    }

    /// The top left corner of item `i`'s cell in list (view) coordinates.
    pub fn item_cell(list: HWND, i: usize) -> (i32, i32) {
        let mut p = POINT { x: 0, y: 0 };
        put(list, LVM_GETITEMPOSITION, i, &mut p as *mut _ as isize);
        let d = item_shift(list, i);
        (p.x - d.0, p.y - d.1)
    }

    /// Item `i`'s cell corner from origin() (what the positions file keeps).
    fn pos(list: HWND, i: usize) -> (i32, i32) {
        let (c, o) = (item_cell(list, i), origin());
        (c.0 - o.0, c.1 - o.1)
    }

    /// Shows item `i` in the cell whose corner is (x, y) from origin().
    fn set_pos(list: HWND, i: usize, (x, y): (i32, i32)) {
        let (o, d) = (origin(), item_shift(list, i));
        let p = POINT { x: x + o.0 + d.0, y: y + o.1 + d.1 };
        put(list, LVM_SETITEMPOSITION32, i, &p as *const _ as isize);
    }

    /// Writes every icon's position (after a move or a fresh layout).
    pub fn save(list: HWND) {
        let (cw, ch) = spacing(list);
        let lines: String = std::iter::once(format!("{CELL_LINE}\t{cw}\t{ch}\n"))
            .chain(names().iter().enumerate().map(|(i, n)| { let (x, y) = pos(list, i); format!("{x}\t{y}\t{n}\n") })).collect();
        let f = pos_file();
        let _ = fs::create_dir_all(f.parent().unwrap_or(&f));
        let _ = fs::write(f, lines);
    }

    /// The work area of the monitor at `m`; both in desktop window coordinates, (vx, vy) = the virtual screen's corner.
    fn work_area(m: RECT, (vx, vy): (i32, i32)) -> RECT {
        use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect};
        let screen = RECT { left: m.left + vx, top: m.top + vy, right: m.right + vx, bottom: m.bottom + vy };
        let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if unsafe { GetMonitorInfoW(MonitorFromRect(&screen, MONITOR_DEFAULTTONEAREST), &mut mi) } == 0 { return m; }
        let r = mi.rcWork;
        RECT { left: r.left - vx, top: r.top - vy, right: r.right - vx, bottom: r.bottom - vy }
    }

    /// The icon grid of each monitor: its cell size (the list's spacing times the monitor's scale over the window's, so icons
    /// keep the size of everything else on that monitor) and its cells that lie wholly on it. A cell is its top left corner
    /// (from origin()); the primary monitor's come first, in the order new icons take them.
    struct Grid { areas: Vec<(i32, i32, i32, i32, i32, i32)>, cells: Vec<(i32, i32)> }

    impl Grid {
        fn of(list: HWND) -> Grid { Grid::of_cell(list, spacing(list)) }
        /// The grid the monitors would have with cells of `(cx, cy)` on the window's own monitor.
        fn of_cell(list: HWND, (cx, cy): (i32, i32)) -> Grid {
            let (vx, vy, ..) = virt();
            let o = origin();
            let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
            // the primary monitor first, without the bar's strips; of the others their work area (topbar has a bar there too)
            let (l, r) = desk_sides();
            let mut areas = vec![(0, 0, sw - l - r, sh - desk_top() - desk_bottom())];
            areas.extend(super::wall::monitors(vx, vy).iter().filter(|m| (m.left, m.top) != (-vx, -vy)).map(|m| {
                let w = work_area(*m, (vx, vy));
                (w.left - o.0, w.top - o.1, w.right - o.0, w.bottom - o.1)
            }));
            let sized: Vec<_> = areas.iter().map(|&(l, t, r, b)| {
                let f = unsafe { desk_alpha::monitor_factor(list, (l + r) / 2 + o.0, (t + b) / 2 + o.1) };
                let s = |v: i32| if (f - 1.0).abs() < 0.01 { v } else { ((v as f32 * f).round() as i32).max(1) };
                (l, t, r, b, s(cx), s(cy))
            }).collect();
            Grid::new(&sized)
        }
        /// `areas`: (left, top, right, bottom, cell width, cell height), the primary one first. The primary's cells sit on
        /// multiples of its cell size from origin(), the others' start at their own corner.
        fn new(areas: &[(i32, i32, i32, i32, i32, i32)]) -> Grid {
            let mut cells = vec![];
            for (k, &a) in areas.iter().enumerate() {
                let (_, _, r, b, cx, cy) = a;
                let (x0, y0) = Grid::start(k, a);
                let mut x = x0;
                while x + cx <= r {
                    let mut y = y0;
                    while y + cy <= b { cells.push((x, y)); y += cy; }
                    x += cx;
                }
            }
            Grid { areas: areas.to_vec(), cells }
        }
        /// The first cell of area `k`.
        fn start(k: usize, (l, t, _, _, cx, cy): (i32, i32, i32, i32, i32, i32)) -> (i32, i32) {
            if k == 0 { ((l + cx - 1).div_euclid(cx) * cx, (t + cy - 1).div_euclid(cy) * cy) } else { (l, t) }
        }
        /// The cell in `to` (the same monitors with another cell size) in the column and row `p` has here: a new spacing
        /// or desktop size keeps the arrangement. Snapping each icon to the nearest pixel instead left holes and pushed
        /// icons out of their columns. Off every monitor: unchanged. None when that monitor has no such column or row in
        /// `to` (bigger icons, fewer cells): the icon then takes a free cell and the saved layout stays for going back,
        /// rather than the column landing on the next monitor's cells.
        fn remap(&self, to: &Grid, (x, y): (i32, i32)) -> Option<(i32, i32)> {
            let Some(k) = self.areas.iter().position(|a| x >= a.0 && x < a.2 && y >= a.1 && y < a.3) else { return Some((x, y)) };
            let (Some(&a), Some(&b)) = (self.areas.get(k), to.areas.get(k)) else { return Some((x, y)) };
            let ((ax, ay), (bx, by)) = (Grid::start(k, a), Grid::start(k, b));
            let index = |v: i32, from: i32, size: i32| ((v - from) as f32 / size as f32).round() as i32;
            let (nx, ny) = (bx + index(x, ax, a.4) * b.4, by + index(y, ay, a.5) * b.5);
            // a whole cell on that monitor, as Grid::new lays them out
            (nx >= b.0 && ny >= b.1 && nx + b.4 <= b.2 && ny + b.5 <= b.3).then_some((nx, ny))
        }
        /// Nearest cell to a position; None if it is on no monitor (one was unplugged or got smaller).
        fn cell(&self, (x, y): (i32, i32)) -> Option<(i32, i32)> {
            self.cells.iter().copied().filter(|&(cx, cy)| {
                // within half a cell of that cell's corner, measured with its own monitor's cell size
                self.areas.iter().find(|a| cx >= a.0 && cx < a.2 && cy >= a.1 && cy < a.3).is_some_and(|a| (x - cx).abs() * 2 <= a.4 && (y - cy).abs() * 2 <= a.5)
            }).min_by_key(|&(cx, cy)| (x - cx).pow(2) + (y - cy).pow(2))
        }
        fn at(&self, c: (i32, i32)) -> (i32, i32) { c }
        /// A wish for free(): the position itself (free() picks the nearest free cell to it).
        fn nearest(&self, p: (i32, i32)) -> (i32, i32) { p }
        /// Free cell nearest to `want`; with no wish the first free one going down the columns, like Windows.
        fn free(&self, taken: &HashSet<(i32, i32)>, want: Option<(i32, i32)>) -> (i32, i32) {
            let mut all = self.cells.iter().copied().filter(|c| !taken.contains(c));
            match want {
                Some((wx, wy)) => all.min_by_key(|&(x, y)| (x - wx).pow(2) + (y - wy).pow(2)),
                None => all.next(),
            }
            .unwrap_or((0, 0))
        }
    }

    /// Fills the (non-virtual) desktop list with `n` rows and puts every icon on its saved cell, new ones on free cells.
    pub fn fill(list: HWND, n: usize) {
        for i in 0..n {
            let mut it: LVITEMW = unsafe { std::mem::zeroed() };
            it.mask = LVIF_TEXT | LVIF_IMAGE;
            it.iItem = i as i32;
            it.pszText = usize::MAX as *mut u16; // LPSTR_TEXTCALLBACKW: text and icon come from LVN_GETDISPINFO
            it.iImage = -1; // I_IMAGECALLBACK
            put(list, LVM_INSERTITEMW, 0, &it as *const _ as isize);
        }
        relayout(list);
        unsafe { desk_alpha::request_render(list) };
    }

    /// The saved positions, the cell they were laid out in, and that cell's grid when it is not the list's (for remap).
    fn saved_layout(list: HWND, g: &Grid) -> (HashMap<String, (i32, i32)>, (i32, i32), Option<Grid>) {
        let text = fs::read_to_string(pos_file()).unwrap_or_default();
        let old = parse_saved(&text);
        // laid out in another cell (spacing, desktop size, DPI; no cell line: the one older builds used)
        let was = parse_cell(&text).unwrap_or_else(|| older_cell(&old, g.areas[0], legacy_desktop_cell()));
        let from = (was != spacing(list)).then(|| Grid::of_cell(list, was));
        (old, was, from)
    }

    pub fn relayout(list: HWND) {
        let names = names();
        // not filled yet: saving now would wipe the saved positions
        if names.is_empty() || put(list, LVM_GETITEMCOUNT, 0, 0) as usize != names.len() { return; }
        let g = Grid::of(list);
        let (old, _, from) = saved_layout(list, &g);
        let (cells, keep) = arrange(&g, from.as_ref(), &names, &old);
        for (i, c) in cells.into_iter().enumerate() { set_pos(list, i, g.at(c)); }
        if keep { save(list); }
        unsafe { desk_alpha::request_render(list) };
    }

    /// `text`, a positions file, with the cell line older builds did not write: the cell relayout would work out for it at
    /// the current desktop size (`area`: the primary monitor's, `guess`: the cell older builds use at this size). None
    /// when it names its cell already or holds no icons.
    fn with_cell_line(text: &str, area: (i32, i32, i32, i32, i32, i32), guess: (i32, i32)) -> Option<String> {
        let old = parse_saved(text);
        if parse_cell(text).is_some() || old.is_empty() { return None; }
        let (w, h) = older_cell(&old, area, guess);
        Some(format!("{CELL_LINE}\t{w}\t{h}\n{text}"))
    }

    /// Called before the desktop size changes. relayout works out the cell of a file without a cell line from the size it
    /// finds, so such a file gets its cell line now, at its own size: worked out after the change, the new size's cell
    /// passes for it when every icon of the primary monitor is in the first column (0 fits any width), and the other
    /// monitors' icons are then moved by the wrong column width.
    pub fn note_cell(list: HWND) {
        let f = pos_file();
        let Ok(text) = fs::read_to_string(&f) else { return };
        if let Some(t) = with_cell_line(&text, Grid::of(list).areas[0], legacy_desktop_cell()) { let _ = fs::write(&f, t); }
    }

    /// The cell a positions file of an older build was laid out in. `guess` is the cell those builds used now, but the bar's
    /// height takes part in it and may not be what it was then (or not up yet at sign-in), so per direction: the guess if
    /// the icons on the primary monitor (`area`) sit on its multiples, else the largest step they all share.
    fn older_cell(old: &HashMap<String, (i32, i32)>, area: (i32, i32, i32, i32, i32, i32), guess: (i32, i32)) -> (i32, i32) {
        fn gcd(a: i32, b: i32) -> i32 { if b == 0 { a.abs() } else { gcd(b, a % b) } }
        let on: Vec<(i32, i32)> = old.values().copied().filter(|&(x, y)| x >= area.0 && x < area.2 && y >= area.1 && y < area.3).collect();
        let pick = |v: &dyn Fn(&(i32, i32)) -> i32, g: i32| {
            if on.iter().all(|p| v(p) % g == 0) { return g; }
            let step = on.iter().map(v).fold(0, gcd);
            if step > 0 { step } else { g }
        };
        (pick(&|p| p.0, guess.0.max(1)), pick(&|p| p.1, guess.1.max(1)))
    }

    /// The cell of each icon: its saved one (in the column and row it had in grid `from` when the file was laid out in
    /// another cell), new icons and icons with no cell left on free cells. true = worth saving: icons were added or
    /// remapped and none of the saved ones lost its place. A screen not settled yet (boot) must not overwrite the saved
    /// layout (#288).
    fn arrange(g: &Grid, from: Option<&Grid>, names: &[String], old: &HashMap<String, (i32, i32)>) -> (Vec<(i32, i32)>, bool) {
        let (cells, keep, _) = arrange_fit(g, from, names, old);
        (cells, keep)
    }

    /// arrange, and whether the saved layout fits `g`: every saved icon has its cell. When it does not, the layout shown is
    /// a temporary fit (a bigger size, a monitor unplugged) and the saved one stays for going back.
    fn arrange_fit(g: &Grid, from: Option<&Grid>, names: &[String], old: &HashMap<String, (i32, i32)>) -> (Vec<(i32, i32)>, bool, bool) {
        let mut taken = HashSet::new();
        let mut cells = vec![(0, 0); names.len()];
        let mut later = vec![];
        for (i, name) in names.iter().enumerate() {
            let p = old.get(name).and_then(|&p| from.map_or(Some(p), |f| f.remap(g, p)));
            match p.and_then(|p| g.cell(p)).filter(|c| !taken.contains(c)) {
                Some(c) => { taken.insert(c); cells[i] = c; }
                None => later.push(i),
            }
        }
        let fresh = later.iter().all(|&i| !old.contains_key(&names[i]));
        let keep = fresh && (!later.is_empty() || (from.is_some() && !old.is_empty()));
        for i in later {
            let c = g.free(&taken, None);
            taken.insert(c);
            cells[i] = c;
        }
        (cells, keep, fresh)
    }

    /// The positions file after icons were moved while the layout is a temporary fit (arrange_fit: the saved layout does
    /// not fit `g`): only the moved icons change. `now` holds every icon's cell in `g` after the move, `moved` the moved
    /// icons and whether each got a free cell of its own. A moved icon is saved in the column and row its new cell has, in
    /// the grid of the saved layout's cell `was` (`from`; None = `g` itself); every other icon keeps its saved entry, so
    /// going back to the size it fits restores it; icons with no saved entry (placed on a free cell for now) stay unsaved.
    fn saved_after_move(names: &[String], now: &[(i32, i32)], moved: &[(usize, bool)], old: &HashMap<String, (i32, i32)>,
        was: (i32, i32), g: &Grid, from: Option<&Grid>) -> String {
        let mut cells = old.clone();
        for &(i, own) in moved {
            let (Some(n), Some(&c)) = (names.get(i), now.get(i)) else { continue };
            // no cell of its own (no free one was left), or no such column and row in the saved layout's cells: it keeps its
            // saved entry, nothing on top of another icon is written
            if let Some(c) = from.map_or(Some(c), |f| g.remap(f, c)).filter(|_| own) { cells.insert(n.clone(), c); }
        }
        let (w, h) = was;
        std::iter::once(format!("{CELL_LINE}\t{w}\t{h}\n"))
            .chain(names.iter().filter_map(|n| cells.get(n).map(|(x, y)| format!("{x}\t{y}\t{n}\n")))).collect()
    }

    // ---------- moving icons ----------

    /// Our own drag of desktop icons starts (`from` in list coordinates).
    pub fn drag_start(from: (i32, i32)) { DRAG_FROM.set(Some(from)); DROP_AT.set(None); }
    /// Moves icons that OLE cannot drag: waits for the button, then places them.
    pub fn drag_icon(h: HWND, list: HWND) {
        let first = put(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
        let sys_idx = usize::try_from(first).map_or(-1, row_icon);
        unsafe {
            SetCapture(h as _);
            let mut m: MSG = std::mem::zeroed();
            while std::ptr::eq(GetCapture(), h) && GetMessageW(&mut m, 0 as _, 0, 0) > 0 {
                if m.message == WM_LBUTTONUP { break; }
                if m.message == WM_MOUSEMOVE && sys_idx >= 0 {
                    let mut pt: POINT = std::mem::zeroed();
                    GetCursorPos(&mut pt); ScreenToClient(list, &mut pt);
                    desk_alpha::set_drag_ghost(list, Some((sys_idx, pt.x, pt.y)));
                }
                DispatchMessageW(&m);
            }
            ReleaseCapture();
            desk_alpha::set_drag_ghost(list, None);
        }
        drag_end(h, list);
    }
    pub fn dragging() -> bool { DRAG_FROM.get().is_some() }
    /// Called by the drop target: the drag ended on the desktop itself at screen point `at`.
    pub fn dropped_here(at: (i32, i32)) { DROP_AT.set(Some(at)); }

    /// After the drag: on a folder icon (not one of the dragged) the selection moves into that folder; anywhere else the
    /// icons move by the drag distance, snapped to the grid, each to the nearest free cell. true = handled here.
    pub fn drag_end(h: HWND, list: HWND) -> bool {
        let Some(from) = DRAG_FROM.take() else { return false };
        // normally our drop target recorded where it ended; over a live wallpaper OLE never reaches it (the wallpaper window of
        // another process is under the pointer), so then: the pointer is over our desktop window = the drop was on the desktop
        let at = DROP_AT.take().or_else(|| unsafe {
            let mut c = POINT { x: 0, y: 0 };
            GetCursorPos(&mut c);
            (GetAncestor(WindowFromPoint(c), GA_ROOT) == h).then_some((c.x, c.y))
        });
        let Some(at) = at else { return false };
        let mut pt = POINT { x: at.0, y: at.1 };
        unsafe { ScreenToClient(list, &mut pt) };
        let (_, dir, paths) = selected();
        let mut sel = vec![];
        let mut i = -1isize;
        loop {
            i = put(list, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
            if i < 0 { break; }
            sel.push(i as usize);
        }
        // onto a folder icon
        let mut ht: LVHITTESTINFO = unsafe { std::mem::zeroed() };
        ht.pt = pt;
        let tgt = put(list, LVM_HITTEST, 0, &mut ht as *mut _ as isize);
        if tgt >= 0 && !sel.contains(&(tgt as usize)) {
            let target = ST.with_borrow(|st| st.rows.get(tgt as usize).filter(|r| r.dir || r.name == BIN).map(|r| st.dir.join(&r.name)));
            if let Some(t) = target.filter(|_| !paths.is_empty()) {
                let op = if is_bin(&t) { sh::Op::Delete } else { sh::Op::Move }; // onto the Recycle Bin icon: into the bin
                let _ = sh::fileop(h as _, op, &paths, &t);
                let _ = dir;
                unsafe { PostMessageW(h, WM_APP, 0, 0) }; // reload: the moved icons are gone from here
                return true;
            }
        }
        let g = Grid::of(list);
        let n = put(list, LVM_GETITEMCOUNT, 0, 0).max(0) as usize;
        let mut taken: HashSet<(i32, i32)> = (0..n).filter(|i| !sel.contains(i)).filter_map(|i| g.cell(pos(list, i))).collect();
        let (dx, dy) = (pt.x - from.0, pt.y - from.1);
        let mut moved = vec![];
        for &i in &sel {
            let (x, y) = pos(list, i);
            // taken, or off every monitor: the nearest free cell
            let c = g.cell((x + dx, y + dy)).filter(|c| !taken.contains(c)).unwrap_or_else(|| g.free(&taken, Some(g.nearest((x + dx, y + dy)))));
            moved.push((i, c, !taken.contains(&c) && g.cells.contains(&c))); // false: no free cell was left (free()'s fallback)
            taken.insert(c);
            set_pos(list, i, g.at(c));
        }
        // a layout that is a temporary fit (some saved icon has no cell in it) is not saved: only the moved icons are,
        // mapped back to the saved layout's grid, so the other icons get their saved places back when they fit again
        let names = names();
        let (old, was, saved_from) = saved_layout(list, &g);
        let (_, _, fits) = arrange_fit(&g, saved_from.as_ref(), &names, &old);
        if fits { save(list); } else {
            let mut now = vec![(0, 0); names.len()]; // only the moved icons' cells are read
            for &(i, c, _) in &moved { if let Some(n) = now.get_mut(i) { *n = c; } }
            let moved: Vec<(usize, bool)> = moved.iter().map(|&(i, _, own)| (i, own)).collect();
            let _ = fs::write(pos_file(), saved_after_move(&names, &now, &moved, &old, was, &g, saved_from.as_ref()));
        }
        unsafe { desk_alpha::request_render(list) };
        true
    }

    // ---------- Wallpaper Engine (and other live wallpapers) ----------
    //
    // They look for the "Progman" window (our desktop's class), send it 0x052C and place their window into the
    // "WorkerW" child behind the icons. While WorkerW holds a live wallpaper the icon list switches to a 32-bit
    // premultiplied ARGB layered surface (UpdateLayeredWindowIndirect) so icons, shadowed labels, and marquee
    // selection composite cleanly without color-key halos or click-through breakage.

    pub unsafe fn spawn_workerw(h: HWND) {
        if WORKERW.get() != 0 && IsWindow(WORKERW.get() as HWND) != 0 { SetTimer(h, 9, 150, None); return; }
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let ww = CreateWindowExW(0, w("WorkerW").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE, 0, 0, r.right, r.bottom, h, 0 as _, GetModuleHandleW(ptr::null()), ptr::null());
        SetWindowPos(ww, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); // under the icon list
        WORKERW.set(ww as isize);
        SetTimer(h, 9, 150, None);
    }

    /// Checks for visible children inside WorkerW and updates live-alpha mode + non-fullscreen widget cutouts.
    pub unsafe fn check_live(h: HWND, list: HWND) {
        let ww = WORKERW.get() as HWND;
        let (mut live, mut cutouts) = (false, vec![]);
        if !ww.is_null() && IsWindow(ww) != 0 {
            let (vx, vy, ..) = virt();
            let mons = super::wall::monitors(vx, vy);
            let mut child = GetWindow(ww, GW_CHILD);
            while !child.is_null() {
                if IsWindowVisible(child) != 0 {
                    live = true;
                    let mut wr: RECT = std::mem::zeroed();
                    if GetWindowRect(child, &mut wr) != 0 && wr.right > wr.left && wr.bottom > wr.top {
                        let (mut tl, mut br) = (POINT { x: wr.left, y: wr.top }, POINT { x: wr.right, y: wr.bottom });
                        ScreenToClient(h, &mut tl); ScreenToClient(h, &mut br);
                        let cr = RECT { left: tl.x, top: tl.y, right: br.x, bottom: br.y };
                        if !mons.iter().any(|&m| desk_alpha::covers_monitor(cr, m)) { cutouts.push(cr); }
                    }
                }
                child = GetWindow(child, GW_HWNDNEXT);
            }
        }
        desk_alpha::set_live(h, list, live, cutouts);
    }

    /// The desktop's static picture background. false = none to paint.
    pub unsafe fn erase(dc: HDC, _h: HWND) -> bool {
        let (bmp, cw, ch) = WALL.get();
        if bmp != 0 { wall::paint(dc, bmp, cw, ch); true } else { false }
    }

    /// Route context-menu keys on the desktop's native list without intercepting the rename editor.
    pub unsafe fn context_key(msg: &MSG) -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_APPS, VK_F10, VK_SHIFT};
        let down = matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN);
        if !down && !matches!(msg.message, WM_KEYUP | WM_SYSKEYUP) { return false; }
        let vk = msg.wParam as u16;
        if vk != VK_APPS && !(vk == VK_F10 && GetKeyState(VK_SHIFT as i32) < 0) { return false; }

        let list = ST.with_borrow(|st| st.list);
        let desktop = GetParent(list);
        if msg.hwnd != list && msg.hwnd != desktop { return false; }
        if down && msg.lParam & (1 << 30) == 0 {
            SendMessageW(desktop, WM_CONTEXTMENU, msg.hwnd as usize, -1);
        }
        true
    }

    /// The desktop's own context menu. An empty click is not an item click even if a previous selection remains.
    pub unsafe fn context_menu(h: HWND, list: HWND, lp: LPARAM) {
        use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
        let (row, at) = if lp == -1 {
            let mut row = -1;
            if IsWindowVisible(list) != 0 {
                row = put(list, LVM_GETNEXTITEM, usize::MAX, (LVNI_FOCUSED | LVNI_SELECTED) as isize);
                if row < 0 { row = put(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize); }
            }
            let mut rc = RECT { left: LVIR_LABEL as i32, ..Default::default() };
            let mut at = POINT { x: ui::sc(12), y: desk_top() };
            if row >= 0 && put(list, LVM_GETITEMRECT, row as usize, &mut rc as *mut _ as isize) != 0 {
                at = POINT { x: rc.left, y: rc.bottom };
                ClientToScreen(list, &mut at);
            } else {
                ClientToScreen(h, &mut at);
            }
            (row, at)
        } else {
            let at = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            let mut hit = LVHITTESTINFO { pt: at, ..Default::default() };
            ScreenToClient(list, &mut hit.pt);
            let row = if IsWindowVisible(list) != 0 {
                let index = put(list, LVM_HITTEST, 0, &mut hit as *mut _ as isize);
                if hit.flags & (LVHT_ONITEMICON | LVHT_ONITEMLABEL | LVHT_ONITEMSTATEICON) != 0 { index } else { -1 }
            } else { -1 };
            (row, at)
        };
        if row < 0 {
            bg_menu(h, Some(at));
        } else if ST.with_borrow(|st| st.rows.get(row as usize).is_some_and(|r| r.name == BIN)) {
            let _ = sh::show(h, &[BIN.into()], &[], Some(at));
        } else {
            if put(list, LVM_GETITEMSTATE, row as usize, LVIS_SELECTED as isize) == 0 {
                let mut item = LVITEMW { stateMask: LVIS_SELECTED | LVIS_FOCUSED, ..Default::default() };
                put(list, LVM_SETITEMSTATE, usize::MAX, &item as *const _ as isize);
                item.state = LVIS_SELECTED | LVIS_FOCUSED;
                put(list, LVM_SETITEMSTATE, row as usize, &item as *const _ as isize);
            }
            let (_, dir, paths) = selected();
            if !paths.is_empty() { item_menu(h, &dir, &paths, Some(at)); }
        }
    }

    /// WorkerW without a wallpaper in it shows the picture wallpaper, like the desktop behind it.
    pub unsafe extern "system" fn workerw_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if m == WM_ERASEBKGND {
            let (bmp, cw, ch) = WALL.get();
            if bmp != 0 { wall::paint(wp as _, bmp, cw, ch); } else { let mut r: RECT = std::mem::zeroed(); GetClientRect(h, &mut r); FillRect(wp as _, &r, windows_sys::Win32::Graphics::Gdi::GetSysColorBrush(1) as _); }
            return 1;
        }
        DefWindowProcW(h, m, wp, lp)
    }

    #[cfg(test)]
    mod tests {
        use super::{Grid, arrange, arrange_fit, parse_cell, parse_saved};
        use std::collections::{HashMap, HashSet};

        /// Two monitors as the desktop list sees them: a 3840 x 2160 primary at 150 % between a 12 px top margin and the
        /// bar, and a portrait monitor at 125 % (5/6 of the window's DPI) to its right. Cells of `cell` on the primary,
        /// scaled on the other, as Grid::of makes them.
        fn two_monitors((cx, cy): (i32, i32)) -> Grid {
            let f = |v: i32| ((v as f32 * (120.0 / 144.0)).round() as i32).max(1);
            Grid::new(&[(0, 0, 3840, 2055, cx, cy), (3840, -208, 5280, 2352, f(cx), f(cy))])
        }

        /// The cells of a 150 % display at the default desktop size after the fit to the screen: Normal (the Windows 11
        /// cell, what older builds used), Wide and Compact.
        const NORMAL: (i32, i32) = (117, 146);
        const WIDE: (i32, i32) = (169, 171);
        const COMPACT: (i32, i32) = (114, 120);

        /// A made-up desktop saved by an older build (no cell line) in NORMAL cells: the first column full, gaps in the
        /// next ones, an icon far right and one on the second monitor, and the Recycle Bin.
        fn fixture() -> (Vec<String>, HashMap<String, (i32, i32)>) {
            let text = include_str!("desk_icons_fixture.txt");
            let old = parse_saved(text);
            let names: Vec<String> = text.lines().filter_map(|l| l.splitn(3, '\t').nth(2)).map(str::to_string).collect();
            assert_eq!((names.len(), old.len()), (26, 26));
            (names, old)
        }

        /// Where an icon of the fixture belongs in a grid of `cell`: the same column and row on its monitor.
        fn same_place(g: &Grid, (x, y): (i32, i32)) -> (i32, i32) {
            if x < 3840 { return (x / NORMAL.0 * g.areas[0].4, y / NORMAL.1 * g.areas[0].5); }
            let from = two_monitors(NORMAL);
            let (col, row) = ((x - 3840) / from.areas[1].4, (y + 208) / from.areas[1].5);
            (3840 + col * g.areas[1].4, -208 + row * g.areas[1].5)
        }

        #[test]
        fn a_new_spacing_keeps_every_icon_in_its_column_and_row() {
            let (names, old) = fixture();
            let normal = two_monitors(NORMAL);
            for cell in [WIDE, COMPACT, NORMAL] {
                let g = two_monitors(cell);
                let (cells, keep) = arrange(&g, (cell != NORMAL).then_some(&normal), &names, &old);
                for (i, n) in names.iter().enumerate() {
                    assert_eq!(cells[i], same_place(&g, old[n]), "{n} keeps its column and row in {cell:?}");
                }
                // the first column, rows 0 to 11, stays rows 0 to 11 (nearest-pixel snapping left holes there)
                let mut col0: Vec<i32> = cells.iter().filter(|c| c.0 == 0).map(|c| c.1 / cell.1).collect();
                col0.sort();
                assert_eq!(col0, (0..12).collect::<Vec<_>>(), "{cell:?}");
                assert_eq!(cells.iter().collect::<HashSet<_>>().len(), cells.len());
                assert_eq!(keep, cell != NORMAL, "a remapped layout is saved, an unchanged one is not");
            }
        }

        #[test]
        fn an_older_file_tells_its_cell_by_its_positions() {
            let (_, old) = fixture();
            let area = (0, 0, 3840, 2055, 117, 146);
            assert_eq!(super::older_cell(&old, area, NORMAL), NORMAL); // the cell older builds use now: the guess holds
            // signing in before the bar is up: the fit to the screen comes out at 143 px, the positions still say 146
            assert_eq!(super::older_cell(&old, area, (117, 143)), NORMAL);
            assert_eq!(super::older_cell(&HashMap::new(), area, (117, 143)), (117, 143)); // nothing to go by
        }

        #[test]
        fn going_back_to_the_older_cells_restores_the_layout() {
            let (names, old) = fixture();
            for cell in [WIDE, COMPACT] {
                let (normal, other) = (two_monitors(NORMAL), two_monitors(cell));
                let (cells, _) = arrange(&other, Some(&normal), &names, &old);
                let moved: HashMap<String, (i32, i32)> = names.iter().cloned().zip(cells).collect();
                let (back, keep) = arrange(&normal, Some(&other), &names, &moved);
                for (i, n) in names.iter().enumerate() { assert_eq!(back[i], old[n], "{n} from {cell:?}"); }
                assert!(keep);
            }
        }

        #[test]
        fn icons_beyond_the_screen_after_a_wider_cell_take_free_cells_and_nothing_is_saved() {
            // three rows of icons in short cells; cells twice as tall hold two rows on a monitor this high
            let small = Grid::new(&[(0, 0, 400, 400, 100, 100)]);
            let tall = Grid::new(&[(0, 0, 400, 400, 100, 200)]);
            let names: Vec<String> = (0..3).map(|k| format!("i{k}")).collect();
            let old: HashMap<String, (i32, i32)> = names.iter().cloned().zip([(0, 0), (0, 100), (0, 200)]).collect();
            let (cells, keep) = arrange(&tall, Some(&small), &names, &old);
            assert_eq!(cells, vec![(0, 0), (0, 200), (100, 0)]); // the third row is gone: the first free cell
            assert!(!keep, "an icon lost its place: the saved layout stays for when it fits again");
        }

        /// The Normal cell of desktop size `scale` on two_monitors' primary (150 %, 16.2 px labels, 2055 px free), fitted
        /// to the screen as desktop_cell does it.
        fn normal_at(scale: u32) -> (i32, i32) {
            use crate::desk_alpha::{Spacing, least_cell_height, spacing_cell};
            let sc = |v: i32| (v as f32 * 1.5).round() as i32;
            let (icon, cx, cy) = crate::desk_metrics::desktop_metrics(scale);
            let (px, fpx) = (sc(icon), 16.2);
            let (w, h) = spacing_cell(Spacing::Normal, (sc(cx), sc(cy)), px, fpx, sc);
            (w, crate::desktop_row_spacing(2055, h, least_cell_height(h, px, fpx, sc)))
        }

        #[test]
        fn bigger_desktop_sizes_keep_what_fits_and_lose_no_icon() {
            let (names, old) = fixture();
            assert_eq!(normal_at(100), NORMAL);
            let from = two_monitors(NORMAL);
            for scale in [150, 200, 300, 400, 500] {
                let cell = normal_at(scale);
                let g = two_monitors(cell);
                let (cells, keep) = arrange(&g, Some(&from), &names, &old);
                let mut kept = 0;
                for (i, n) in names.iter().enumerate() {
                    assert!(g.cells.contains(&cells[i]), "{n} is on a real cell at {scale}");
                    let want = same_place(&g, old[n]);
                    match from.remap(&g, old[n]) {
                        Some(p) => {
                            assert_eq!((p, cells[i]), (want, want), "{n} keeps its column and row at {scale}");
                            kept += 1;
                        }
                        None => assert!(!g.cells.contains(&want), "{n}: its column and row exist on its monitor at {scale}"),
                    }
                }
                assert_eq!(cells.iter().collect::<HashSet<_>>().len(), names.len(), "no two icons share a cell at {scale}");
                println!("{scale}%: cell {cell:?}, {kept} of {} keep their column and row", names.len());
                // an icon lost its place: nothing is saved, so going back to the old size finds the old file
                assert_eq!(keep, kept == names.len(), "{scale}");
            }
            assert!(normal_at(500).0 > 400 && normal_at(500).1 > 400);
        }

        #[test]
        fn a_column_beyond_the_monitor_is_not_moved_onto_the_next_one() {
            // two monitors side by side, 4 columns of 100 px each, or 2 of 200
            let small = Grid::new(&[(0, 0, 400, 400, 100, 100), (400, 0, 800, 400, 100, 100)]);
            let big = Grid::new(&[(0, 0, 400, 400, 200, 200), (400, 0, 800, 400, 200, 200)]);
            assert_eq!(small.remap(&big, (100, 100)), Some((200, 200)));
            assert_eq!(small.remap(&big, (200, 0)), None, "column 2 does not exist on the left monitor any more");
            assert_eq!(small.remap(&big, (500, 100)), Some((600, 200))); // the right monitor counts from its own corner
            assert_eq!(small.remap(&big, (-50, 0)), Some((-50, 0))); // off every monitor: unchanged
            let names: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
            let old: HashMap<String, (i32, i32)> = names.iter().cloned().zip([(0, 0), (200, 0), (300, 300)]).collect();
            let (cells, keep) = arrange(&big, Some(&small), &names, &old);
            assert_eq!(cells, vec![(0, 0), (0, 200), (200, 0)]); // b and c: free cells, the left monitor's first
            assert!(!keep);
            // the old file stays; at the old size it is laid out as it was
            let (back, _) = arrange(&small, None, &names, &old);
            assert_eq!(back, vec![(0, 0), (200, 0), (300, 300)]);
        }

        #[test]
        fn a_move_in_a_temporary_fit_saves_only_the_moved_icons() {
            // three rows of icons saved in short cells; in cells twice as tall the third row is gone (a temporary fit)
            let small = Grid::new(&[(0, 0, 400, 400, 100, 100)]);
            let tall = Grid::new(&[(0, 0, 400, 400, 100, 200)]);
            let names: Vec<String> = ["i0", "i1", "i2", "new"].map(String::from).to_vec();
            let old: HashMap<String, (i32, i32)> = names[..3].iter().cloned().zip([(0, 0), (0, 100), (0, 200)]).collect();
            let (mut now, _, fits) = arrange_fit(&tall, Some(&small), &names, &old);
            assert!(!fits);
            assert_eq!(now, vec![(0, 0), (0, 200), (100, 0), (100, 200)]); // i2 and the new icon on free cells, for now
            // i0 dragged to the fourth column, second row; i1 dragged with no free cell left (it stays where it is)
            now[0] = (300, 200);
            let text = super::saved_after_move(&names, &now, &[(0, true), (1, false)], &old, (100, 100), &tall, Some(&small));
            let saved = parse_saved(&text);
            assert_eq!(parse_cell(&text), Some((100, 100)), "the saved layout's cell stays");
            assert_eq!(saved["i0"], (300, 100), "the moved icon: the same column and row in the saved layout's cells");
            assert_eq!(saved["i1"], (0, 100), "no cell of its own: its saved place stays");
            assert_eq!(saved["i2"], (0, 200), "not moved: its saved place stays (not the free cell it has for now)");
            assert!(!saved.contains_key("new"), "an icon with no saved place is not saved where it sits for now");
            // going back to the short cells: every icon in its saved place, the moved one where it was dropped
            let (back, _, fits) = arrange_fit(&small, None, &names[..3], &saved);
            assert_eq!(back, vec![(300, 100), (0, 100), (0, 200)]);
            assert!(fits);
            // the fixture at a new spacing fits: a move there saves the whole layout, as before
            let (fx, fold) = fixture();
            assert!(arrange_fit(&two_monitors(WIDE), Some(&two_monitors(NORMAL)), &fx, &fold).2);
        }

        #[test]
        fn a_size_change_gives_an_older_file_its_cell_line_first() {
            // an older file (no cell line) in NORMAL cells: the primary monitor's icons all in its first column, one icon in
            // the fifth column of the second monitor
            let second = two_monitors(NORMAL).areas[1].4;
            let text = format!("0\t0\tA\r\n0\t146\tB\r\n0\t292\tC\r\n{}\t-208\tD\r\n", 3840 + 4 * second);
            let area = two_monitors(NORMAL).areas[0];
            // set_desktop_scale: the cell line is written while the old size is current (older builds' cell there: NORMAL)
            let text = super::with_cell_line(&text, area, NORMAL).unwrap_or(text);
            // relayout after the change to 125 %, where older builds' cell would be `big`
            let sc = |v: i32| (v as f32 * 1.5).round() as i32;
            let (icon, cx, cy) = crate::desk_metrics::desktop_metrics(125);
            let big = crate::desk_alpha::spacing_cell(crate::desk_alpha::Spacing::Normal, (sc(cx), sc(cy)), sc(icon), 16.2, sc);
            let old = parse_saved(&text);
            let was = parse_cell(&text).unwrap_or_else(|| super::older_cell(&old, area, big));
            let g = two_monitors(big);
            let names: Vec<String> = ["A", "B", "C", "D"].map(String::from).to_vec();
            let (cells, _) = arrange(&g, Some(&two_monitors(was)), &names, &old);
            assert_eq!(cells[3], same_place(&g, old["D"]), "D keeps its column and row on the second monitor");
            assert_eq!(was, NORMAL, "the cell the file was laid out in");
            // a file that names its cell, or holds no icons, is left as it is
            assert_eq!(super::with_cell_line(&text, area, big), None);
            assert_eq!(super::with_cell_line("", area, big), None);
        }

        #[test]
        fn the_positions_file_names_its_cell() {
            let text = "#cell\t117\t146\r\n0\t0\tA\r\n117\t146\tB c\r\n";
            assert_eq!(parse_cell(text), Some((117, 146)));
            assert_eq!(parse_saved(text), HashMap::from([("A".to_string(), (0, 0)), ("B c".to_string(), (117, 146))]));
            assert_eq!(parse_cell(include_str!("desk_icons_fixture.txt")), None, "older builds wrote none");
            assert_eq!(parse_cell("#cell\t0\t146\n"), None);
        }

        #[test]
        fn a_cell_corner_becomes_the_position_that_centres_the_icon() {
            // a 150 % display: 165 px cells, 60 px icons; the list draws the icon centre 30 px right of and below the position
            assert_eq!(super::cell_to_item(165, 60, 9, (30, 30)), (52, 9));
            // a list that measures its icon centre elsewhere still gets the icon into the middle of the cell
            let d = super::cell_to_item(140, 48, 9, (-40, 26));
            assert_eq!((d.0 + -40, d.1 + 26 - 24), (70, 9));
        }

        /// A real icon list that never scrolls, set up like the desktop's: the icon of the item put in a cell is drawn in the
        /// middle of that cell, `tile_pad_top` below its top, and item_cell gives the cell back.
        #[test]
        fn the_list_draws_a_placed_icon_in_the_middle_of_its_cell() {
            use super::super::*;
            unsafe {
                InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
                let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(), WS_POPUP | LVS_ICON | LVS_NOSCROLL | LVS_EDITLABELS | LVS_SHAREIMAGELISTS, 0, 0, 3840, 2400, ptr::null_mut(), ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
                assert!(!list.is_null());
                let il = ImageList_Create(60, 60, ILC_COLOR32 | ILC_MASK, 4, 4);
                put(list, LVM_SETIMAGELIST, LVSIL_NORMAL as usize, il as isize);
                put(list, LVM_SETICONSPACING, 0, (171 << 16) | 165);
                for k in 0..2 {
                    let text = w(&format!("Item {k}"));
                    let it = LVITEMW { mask: LVIF_TEXT, iItem: k, pszText: text.as_ptr() as *mut u16, ..std::mem::zeroed() };
                    put(list, LVM_INSERTITEMW, 0, &it as *const _ as isize);
                }
                let pad = desk_alpha::tile_pad_top();
                for (i, cell) in [(0usize, (0, 208)), (1, (165, 379))] {
                    let d = super::item_shift(list, i);
                    let p = POINT { x: cell.0 + d.0, y: cell.1 + d.1 };
                    put(list, LVM_SETITEMPOSITION32, i, &p as *const _ as isize);
                    let mut o = POINT { x: 7, y: 7 };
                    put(list, LVM_GETORIGIN, 0, &mut o as *mut _ as isize);
                    assert_eq!((o.x, o.y), (0, 0), "the list does not scroll");
                    let mut r = RECT { left: LVIR_ICON as i32, ..Default::default() };
                    put(list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize);
                    let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                    assert_eq!(cx, cell.0 + 165 / 2, "icon centred across the cell");
                    assert_eq!(cy - 30, cell.1 + pad, "icon top just below the cell top");
                    assert!(r.left >= cell.0 - 1, "the list's icon box does not start left of the cell");
                    assert_eq!(super::item_cell(list, i), cell);
                }
                DestroyWindow(list);
                ImageList_Destroy(il);
            }
        }

        #[test]
        fn grid_cells() {
            let g = Grid::new(&[(0, 0, 500, 360, 100, 90)]);
            assert_eq!(g.cell((0, 0)), Some((0, 0)));
            assert_eq!(g.cell((149, 44)), Some((100, 0))); // rounds to the nearest cell
            assert_eq!(g.cell((900, 0)), None); // off the grid
            let mut taken: HashSet<_> = [(0, 0), (0, 90)].into();
            assert_eq!(g.free(&taken, None), (0, 180)); // down the first column first
            taken.insert((200, 180));
            assert_eq!(g.free(&taken, Some((200, 180))), (200, 90)); // nearest free to the wish, in pixels (a row is closer than a column)
        }

        #[test]
        fn grid_spans_monitors() {
            // primary 200x180, one monitor left of it that does not start on a cell edge
            let g = Grid::new(&[(0, 0, 200, 180, 100, 90), (-250, 0, -10, 90, 100, 90)]);
            assert_eq!(g.cell((-240, 0)), Some((-250, 0)));
            assert_eq!(g.cell((-400, 0)), None); // off the left monitor
            assert_eq!(g.cell((300, 0)), None); // right of the primary there is nothing
            let mut taken = HashSet::new();
            for want in [(0, 0), (0, 90), (100, 0), (100, 90), (-250, 0)] {
                assert_eq!(g.free(&taken, None), want); // the primary fills first
                taken.insert(want);
            }
        }

        #[test]
        fn grid_cells_follow_each_monitors_scale() {
            // primary at the window's scale (cells 120x108); a monitor right of it at 125 % of a 150 % window: 100x90 cells
            let g = Grid::new(&[(0, 0, 360, 216, 120, 108), (400, 0, 700, 270, 100, 90)]);
            assert_eq!(g.cell((240, 108)), Some((240, 108)));
            assert_eq!(g.cell((505, 95)), Some((500, 90))); // the small monitor's own lattice
            assert_eq!(g.cell((560, 0)), Some((600, 0))); // past half of its 100 px cell: the next one
            let cells_right = g.cells.iter().filter(|c| c.0 >= 400).count();
            assert_eq!(cells_right, 3 * 3); // 300x270 holds 3 columns of 3
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if !desk() && m != WM_NULL && m == pins::changed_msg() {
            if wp != h as usize { ui::nav_refresh_pins(); }
            return 0;
        }
        if !desk() && m == WM_ACTIVATE && (wp & 0xffff) != WA_INACTIVE as usize {
            ui::nav_refresh_pins();
        }
        let style_changed = m == winrust_common::style::msg();
        let windows_changed = (m == WM_THEMECHANGED || (m == WM_SETTINGCHANGE && wp == 0))
            && winrust_common::style::refresh_windows_look();
        if style_changed || windows_changed {
            // the topbar switched the WinRust style: take it now (the desktop's list keeps its see-through colours)
            if style_changed { winrust_common::style::reload(); }
            if desk() { InvalidateRect(h, ptr::null(), 1); } else { ui::restyle(h); }
            return 0;
        }
        match m {
            WM_CREATE => on_create(h),
            WM_DPICHANGED => {
                let old = ui::sc(96) as isize;
                let dpi = (wp & 0xFFFF) as isize;
                if dpi == 0 || dpi == old { return 0; }
                let (list, main_list) = ST.with_borrow(|st| (st.list, st.main_list));
                ui::set_dpi(dpi as u32);
                if desk() {
                    // The desktop spans the virtual screen, independently of the suggested window rectangle.
                    apply_icon_size(list);
                    place_desk_list(list);
                    InvalidateRect(list, ptr::null(), 1);
                } else {
                    let widths = [0, 1, 2, 3].map(|i| put(main_list, LVM_GETCOLUMNWIDTH, i, 0));
                    ui::restyle(h);
                    let r = &*(lp as *const RECT);
                    SetWindowPos(h, ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                    let mut client = RECT::default();
                    GetClientRect(h, &mut client);
                    ui::layout_children(client.right, client.bottom);
                    // Layout normally fills the Name column; across a DPI change, scale the user's actual widths instead.
                    for (i, width) in widths.into_iter().enumerate() {
                        put(main_list, LVM_SETCOLUMNWIDTH, i, (width * dpi + old / 2) / old);
                    }
                }
                0
            }
            // the bar came, went or changed size (it sets the work area), or the screen changed: the icon list follows
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE if desk() => {
                if m == WM_DISPLAYCHANGE {
                    reload_wall(); // monitors came, went or changed resolution: each one gets its picture again
                    let (vx, vy, vw, vh) = virt();
                    SetWindowPos(h, HWND_BOTTOM, vx, vy, vw, vh, SWP_NOACTIVATE); // WM_SIZE lays out
                    desk_alpha::invalidate_wallpaper(ST.with_borrow(|st| st.list));
                    InvalidateRect(h, ptr::null(), 1);
                } else if wp == SPI_SETDESKWALLPAPER as usize {
                    follow_wallpaper(h);
                } else if wp == SPI_SETWORKAREA as usize {
                    place_desk_list(ST.with_borrow(|st| st.list));
                }
                0
            }
            // mouse buttons 4 / 5 (and keyboard media keys) arrive as APPCOMMAND_BROWSER_BACKWARD / _FORWARD
            0x0319 if !desk() && matches!((lp >> 16) & 0x7FF, 1 | 2) => { nav(h, (lp >> 16) & 0x7FF == 1); 1 }
            // the list reports its button downs here: middle click on a folder row opens it in a new tab
            WM_PARENTNOTIFY if !desk() && (wp & 0xFFFF) as u32 == WM_MBUTTONDOWN => {
                let list = ST.with_borrow(|st| st.list);
                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                if WindowFromPoint(pt) == list {
                    ScreenToClient(list, &mut pt);
                    let mut ht: LVHITTESTINFO = std::mem::zeroed();
                    ht.pt = pt;
                    let i = put(list, LVM_SUBITEMHITTEST, 0, &mut ht as *mut _ as isize);
                    let dir = ST.with_borrow(|st| usize::try_from(i).ok().and_then(|i| st.rows.get(i)).filter(|r| r.dir && !r.hdr).map(|r| st.dir.join(&r.name)));
                    if let Some(d) = dir { tab_open(d); }
                }
                0
            }
            WM_SIZE => {
                let list = ST.with_borrow(|st| st.list);
                let (cw, ch) = ((lp & 0xFFFF) as i32, ((lp >> 16) & 0xFFFF) as i32);
                if desk() {
                    place_desk_list(list);
                    desk::size_workerw(cw, ch);
                    desk::check_live(h, list);
                } else {
                    ui::layout_children(cw, ch);
                    InvalidateRect(h, ptr::null(), 0);
                }
                0
            }
            WM_PAINT if !desk() => { ui::paint_status(h); 0 }
            WM_COPYDATA if !desk() => {
                let c = &*(lp as *const windows_sys::Win32::System::DataExchange::COPYDATASTRUCT);
                if c.dwData != TAB_MAGIC || c.lpData.is_null() { return 0; }
                let s: Vec<u16> = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize).as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
                // later: a slow folder must not hold up the sender
                PostMessageW(h, WM_TAB, Box::into_raw(Box::new(String::from_utf16_lossy(&s))) as usize, 0);
                1
            }
            WM_TAB => {
                let s = Box::from_raw(wp as *mut String);
                if let Some((dir, name)) = parse_tab(s.strip_suffix('\0').unwrap_or(&s)) {
                    tab_new();
                    load(h, dir);
                    if let Some(n) = name { select_row(&n); }
                    if IsIconic(h) != 0 { ShowWindow(h, SW_RESTORE); }
                    SetForegroundWindow(h);
                }
                0
            }
            ui::WM_UI => on_ui(h, wp, lp),
            // WM_DEVICECHANGE: a drive came or went (device tree changed, arrival, removal): debounce so bus resets don't stall (#186)
            0x0219 if !desk() && matches!(wp, 0x0007 | 0x8000 | 0x8004) => { SetTimer(h, 9, 400, None); 1 }
            WM_ERASEBKGND if desk() && desk::erase(wp as _, h) => 1,
            WM_WINDOWPOSCHANGING if desk() => { // the desktop never rises above other windows
                let wp = &mut *(lp as *mut WINDOWPOS);
                wp.hwndInsertAfter = HWND_BOTTOM;
                wp.flags |= SWP_NOACTIVATE;
                0
            }
            WM_DRAWITEM | WM_MEASUREITEM if menu::message(h, m, lp) => 1,
            WM_INITMENUPOPUP => {
                let result = sh::menu_msg(m, wp, lp);
                if menu::themed_shell_active() { menu::init_shell_popup(wp as HMENU); }
                result.unwrap_or_else(|| DefWindowProcW(h, m, wp, lp))
            }
            WM_MENUCHAR if menu::themed_shell_active() => sh::menu_msg(m, wp, lp).filter(|&r| r != 0)
                .or_else(|| menu::menu_char(lp as HMENU, wp as u16))
                .unwrap_or_else(|| DefWindowProcW(h, m, wp, lp)),
            WM_DRAWITEM | WM_MEASUREITEM => sh::menu_msg(m, wp, lp)
                .unwrap_or_else(|| DefWindowProcW(h, m, wp, lp)),
            WM_NOTIFY => on_notify(h, lp),
            WM_SETFOCUS => { SetFocus(ST.with_borrow(|st| st.list)); 0 }
            WM_APP => { reload(h); 0 }
            WM_RETRY => { retry_rename(h); 0 }
            WM_SELECT => { select_row(&Box::from_raw(wp as *mut String)); 0 }
            shellwin::WM_SHELL_SELECT => { shell_select(h as isize, *Box::from_raw(lp as *mut PathBuf)); 0 }
            WM_JOB => {
                let err = *Box::from_raw(wp as *mut Option<String>);
                reload(h);
                ui::status_dirty(h);
                if let Some(e) = err { MessageBoxW(h, w(&e).as_ptr(), w("WinRust Explorer").as_ptr(), MB_ICONWARNING); }
                0
            }
            WM_NAV => {
                match wp {
                    1 => nav(h, true),
                    2 => nav(h, false),
                    3 if showing_drives() => {
                        let list = ST.with_borrow(|s| s.list);
                        if let Some(drive) = drive_at(put(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize)) { properties(&drive); }
                    }
                    3 => { let (_, dir, sel) = selected(); properties(&sel.first().cloned().unwrap_or(dir)); }
                    5 => address_focus(),
                    _ => if let Some(p) = up_target(&cur_dir()) { load(h, p) },
                }
                0
            }
            WM_DIRSIZE => {
                let (era, name, n) = *Box::from_raw(wp as *mut (u32, String, u64));
                if era == GEN.load(Relaxed) {
                    let (list, row) = ST.with_borrow_mut(|st| (st.list, st.rows.iter_mut().position(|r| r.dir && r.name == name).inspect(|&i| st.rows[i].size = n)));
                    if let Some(i) = row { put(list, LVM_REDRAWITEMS, i, i as isize); }
                }
                0
            }
            WM_THUMB => {
                let (era, row, bmp) = *Box::from_raw(wp as *mut (u32, usize, isize));
                let (list, himl, ghiml, grouped) = ST.with_borrow(|st| (st.list, st.himl, st.ghiml, st.grouped_icons));
                // a picture made for the size before a Ctrl+wheel step does not fit the new image list
                let mut bm: windows_sys::Win32::Graphics::Gdi::BITMAP = std::mem::zeroed();
                windows_sys::Win32::Graphics::Gdi::GetObjectW(bmp as _, size_of::<windows_sys::Win32::Graphics::Gdi::BITMAP>() as i32, &mut bm as *mut _ as _);
                if era == GEN.load(std::sync::atomic::Ordering::Relaxed) && bm.bmWidth == thumb() {
                    // the grouped icon view has its own taller image list, which leaves room above the picture for the heading
                    let idx = if grouped {
                        let gb = sh::pad_group(bmp as _);
                        let i = if gb.is_null() { -1 } else { ImageList_Add(ghiml as _, gb as _, ptr::null_mut()) };
                        if !gb.is_null() { windows_sys::Win32::Graphics::Gdi::DeleteObject(gb as _); }
                        i
                    } else {
                        ImageList_Add(himl as _, bmp as _, ptr::null_mut())
                    };
                    let ok = idx >= 0 && ST.with_borrow_mut(|st| st.rows.get_mut(row).map(|r| r.thumb = idx).is_some());
                    if ok { put(list, LVM_REDRAWITEMS, row, row as isize); }
                }
                windows_sys::Win32::Graphics::Gdi::DeleteObject(bmp as _);
                0
            }
            WM_GO => {
                let (edit, list) = ST.with_borrow(|st| (st.edit, st.list));
                if wp == 13 {
                    let mut buf = vec![0u16; GetWindowTextLengthW(edit) as usize + 1];
                    let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32) as usize;
                    let text = String::from_utf16_lossy(&buf[..n]);
                    let text = text.trim().trim_matches('"');
                    let query = if ui::asking() { Some(text.trim_start_matches('?')) } else { text.strip_prefix('?') };
                    if let Some(q) = query {
                        if !q.trim().is_empty() { search(h, q.trim()); SetFocus(list); return 0; } // keep the query in the bar
                    } else if is_this_pc_address(text) || text.eq_ignore_ascii_case(pc_label()) {
                        load(h, THIS_PC.into());
                    } else {
                        let p = PathBuf::from(text);
                        // \\server\share that is not open yet: Windows asks for the login (#23)
                        let s = p.to_string_lossy();
                        if s.starts_with(r"\\") && !s.starts_with(r"\\?\") && !p.is_dir() { net_connect(h, &p); }
                        if p.is_dir() || zipx::split_zip(&p).is_some() { load(h, p); } // also a path inside a .zip
                    }
                }
                SetWindowTextW(edit, w(&address_text(&cur_dir())).as_ptr()); // also undoes a bad path / Esc
                SetFocus(list);
                0
            }
            WM_CONTEXTMENU if desk() => {
                desk::context_menu(h, ST.with_borrow(|st| st.list), lp);
                0
            }
            WM_TIMER if !desk() && wp == 9 => {
                KillTimer(h, 9);
                jobs::clear_seek_cache();
                ui::nav_refresh();
                if showing_drives() { reload(h); }
                0
            }
            WM_DESKCHANGED => { SetTimer(h, 8, 300, None); 0 } // debounce
            WM_CLIPBOARDUPDATE => { PostMessageW(h, clipcue::WM_CLIPCUE, 0, 0); 0 }
            clipcue::WM_CLIPCUE => { clipcue::refresh(); 0 }
            WM_TIMER if !desk() && wp == 11 => { refresh_if_changed(h); 0 }
            // waits out a drag or an open name box
            WM_TIMER if desk() && wp == 8 => {
                if !desk::dragging() && put(ST.with_borrow(|st| st.list), LVM_GETEDITCONTROL, 0, 0) == 0 {
                    KillTimer(h, 8);
                    reload(h);
                }
                0
            }
            desk::SPAWN_WORKERW if desk() => { desk::spawn_workerw(h); 0 }
            WM_TIMER if desk() && wp == 9 => { KillTimer(h, 9); desk::check_live(h, ST.with_borrow(|st| st.list)); 0 }
            WM_TIMER if desk() && wp == 7 => {
                follow_wallpaper(h);
                let list = ST.with_borrow(|st| st.list);
                if set_desktop_spacing(list) { reload(h); }
                desk::check_live(h, list);
                follow_bin(list);
                0
            }
            // Alt+F4 on the desktop or its icon list (Windows passes it up to us) ends up here. Like Explorer's desktop it
            // offers to shut down; DefWindowProcW would destroy the desktop, wallpaper and icons included (#189)
            WM_CLOSE if desk() => { power::ask(); 0 }
            WM_DESTROY => { if !desk() { save_place(h); } windows_sys::Win32::System::DataExchange::RemoveClipboardFormatListener(h); shellwin::revoke(); PostQuitMessage(0); 0 }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

/// Named shell locations arrive as `::{GUID}` or `shell:...`, not file-system paths.
fn namespace_target() -> Option<String> {
    env::args().skip(1).find_map(|a| {
        let t = a.trim_matches('"').rsplit(',').next().unwrap_or("").to_string(); // `/e,::{...}`
        let l = t.to_lowercase();
        (l.starts_with("::{") || l.starts_with("shell:")).then_some(t)
    })
}

/// `--bin`, or the Recycle Bin's own address (`::{645FF040-...}`, `shell:RecycleBinFolder`) from Start, search or a shortcut.
fn bin_wanted() -> bool {
    env::args().any(|a| a == "--bin") || namespace_target().is_some_and(|t| { let l = t.to_lowercase(); l.contains("645ff040-5081-101b-9f08-00aa002f954e") || l.ends_with("recyclebinfolder") })
}

fn main() {
    if env::args().nth(1).as_deref() == Some("--settings") {
        return winrust_common::settings::open_and_wait(&env::args().nth(2).unwrap_or_default());
    }
    let bin = bin_wanted();
    if let Some(t) = namespace_target().filter(|t| !bin && !is_this_pc_address(t)) {
        // control.exe opens its own window; explorer.exe given a namespace address opens it directly (no folder verb involved)
        // Only the "open" verb of folders is ours: control.exe and explorer.exe <address> both come back here through it
        // (an endless control.exe <-> rust-explorer loop, flickering cursor). The "explore" verb still has Explorer's own
        // handler, so it shows the panel / Recycle Bin in a real Explorer window. The hop mark stops any loop that remains.
        if env::var_os("RX_NS_HOP").is_none() {
            let addr = if t.starts_with("::") { format!("shell:{t}") } else { t };
            unsafe { env::set_var("RX_NS_HOP", "1") }; // inherited by whatever the shell starts from here
            let (f, v) = (w(&addr), w("explore"));
            let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
            sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
            sei.fMask = 0x0000_0100 | 0x0000_0400; // SEE_MASK_NOASYNC (we exit right after) | SEE_MASK_FLAG_NO_UI
            sei.lpVerb = v.as_ptr();
            sei.lpFile = f.as_ptr();
            sei.nShow = SW_SHOWNORMAL;
            unsafe { ShellExecuteExW(&mut sei) };
        }
        return;
    }
    let new_window = env::args().skip(1).any(|arg| arg == "--new-window");
    if !bin && !new_window && env::args().nth(1).as_deref() != Some("--desktop") && single_marker().exists() && give_to_open_window() { return; }
    sh::init();
    unsafe {
        // DPI awareness is declared in the manifest. The screen DPI is just the startup default.
        ui::init_scale();
        ui::gdiplus_start();
        ui::dark_mode();
        InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
        if bin { sh::init(); return recycle::run(); } // OLE: for dragging out
        let inst = GetModuleHandleW(ptr::null());
        let cls = w("RustExplorer");
        let desktop = env::args().nth(1).as_deref() == Some("--desktop");
        if desktop {
            // a Progman window of ours up before Explorer's kept a sign-in Explorer from becoming the shell (no Settings, no Win+I)
            winrust_common::settings::wait_for_explorer(std::time::Duration::from_secs(45));
        }
        // desktop without a wallpaper file shows black, not window white
        // desktop: COLOR_BACKGROUND, the user's solid colour when there is no picture, never black (#108, #111)
        let bg = if desktop { windows_sys::Win32::Graphics::Gdi::GetSysColorBrush(1) as _ } else { windows_sys::Win32::Graphics::Gdi::CreateSolidBrush(ui::pal().bg) };
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(ui::proc), hInstance: inst, lpszClassName: w("RxChrome").as_ptr(), hCursor: LoadCursorW(0 as _, IDC_ARROW), ..std::mem::zeroed() });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(ui::nav_proc), hInstance: inst, lpszClassName: w("RxNav").as_ptr(), hCursor: LoadCursorW(0 as _, IDC_ARROW), ..std::mem::zeroed() });
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: cls.as_ptr(), hCursor: LoadCursorW(0 as _, IDC_ARROW), hIcon: LoadIconW(inst, 1 as _), hbrBackground: bg, ..std::mem::zeroed() });
        let browser = if desktop {
            DESKTOP.store(true, Relaxed);
            // the whole screen: it paints the wallpaper too; the icon list sits above the bar (desk_top / desk_bottom)
            // class "Progman" like explorer's desktop, so Wallpaper Engine & co. find it; title "rs-desktop" tells it apart
            // from explorer's ("Program Manager") for rs-shell
            let pm = w("Progman");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: pm.as_ptr(), hCursor: LoadCursorW(0 as _, IDC_ARROW), hIcon: LoadIconW(inst, 1 as _), hbrBackground: bg, ..std::mem::zeroed() });
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(desk::workerw_proc), hInstance: inst, lpszClassName: w("WorkerW").as_ptr(), ..std::mem::zeroed() });
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: inst, lpszClassName: w("SHELLDLL_DefView").as_ptr(), ..std::mem::zeroed() });
            let (vx, vy, vw, vh) = virt(); // every monitor: the wallpaper reaches the secondary ones too (#67)
            let d = CreateWindowExW(WS_EX_TOOLWINDOW, pm.as_ptr(), w("rs-desktop").as_ptr(), WS_POPUP, vx, vy, vw, vh, 0 as _, 0 as _, inst, ptr::null());
            SetWindowPos(d, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            ptr::null_mut()
        } else {
            if let Some((c, a)) = fs::read_to_string(sort_file()).ok().as_deref().and_then(parse_sort) {
                SORT_COL.store(c, Relaxed); // the order the last window had (#218)
                SORT_ASC.store(a, Relaxed);
            }
            // where it was last closed, maximized again if it was (#71); a first start gets the default size
            let p = winrust_common::place::centered(ui::sc(1000), ui::sc(660));
            let win = CreateWindowExW(0, cls.as_ptr(), ptr::null(), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, p.x, p.y, p.w, p.h, 0 as _, 0 as _, inst, ptr::null());
            match saved_place() {
                // the same API that saved it: rcNormalPosition is in work-area coordinates, which CreateWindow does not use
                Some((max, r)) => {
                    let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
                    wp.length = size_of::<WINDOWPLACEMENT>() as u32;
                    wp.showCmd = if max { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL } as u32;
                    wp.rcNormalPosition = r;
                    SetWindowPlacement(win, &wp);
                }
                None => { ShowWindow(win, SW_SHOWNORMAL); }
            }
            win
        };
        let mut msg = std::mem::zeroed();
        while GetMessageW(&mut msg, 0 as _, 0, 0) > 0 {
            // Before translating or dispatching to the focused child: the list, address/search
            // edit and navigation all share this shortcut, but owned dialogs have their own root.
            if msg.message == WM_KEYDOWN && msg.wParam == b'W' as usize
                && !browser.is_null() && GetAncestor(msg.hwnd, GA_ROOT) == browser && IsWindowEnabled(browser) != 0
                && GetKeyState(VK_CONTROL as i32) < 0
                && [VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().all(|vk| GetKeyState(vk as i32) >= 0)
            {
                if msg.lParam & (1 << 30) == 0 { tab_close(browser); } // only the first key-down, never auto-repeat
                continue;
            }
            // Ctrl+wheel over the icons: bigger or smaller, as in Explorer (the list itself would only scroll)
            if msg.message == WM_MOUSEWHEEL && msg.wParam & 0x0008 != 0 && msg.hwnd == ST.with_borrow(|st| st.list) { // 8 = MK_CONTROL
                zoom(GetAncestor(msg.hwnd, GA_ROOT), (msg.wParam >> 16) as u16 as i16 as i32);
                continue;
            }
            if desk() && desk::context_key(&msg) { continue; }
            // Shift+F10 arrives as WM_SYSKEYDOWN, which the list never reports as LVN_KEYDOWN: open the same menu as VK_APPS.
            // Only the list or the window itself: while an edit has focus its own menu must stay untouched (#670).
            if !desk() && (msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN) && msg.wParam == 0x79 /* VK_F10 */
                && GetKeyState(VK_SHIFT as i32) < 0 && msg.lParam & (1 << 30) == 0
            {
                let list = ST.with_borrow(|st| st.list);
                let root = GetAncestor(msg.hwnd, GA_ROOT);
                if msg.hwnd == list || msg.hwnd == root { keyboard_menu(root, list); continue; }
            }
            // Alt+Left / Right / Up / Enter / D arrive as WM_SYSKEYDOWN at the list, which never reports them: handle them here
            if msg.message == WM_SYSKEYDOWN && !desk() {
                let act = match msg.wParam { 0x25 => 1, 0x27 => 2, 0x0D => 3, 0x26 => 4, 0x44 => 5, _ => 0 };
                if act != 0 { PostMessageW(GetAncestor(msg.hwnd, GA_ROOT), WM_NAV, act, 0); continue; }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn copy_as_path_quotes_each_on_its_own_line() {
        assert_eq!(super::path_text(&[r"C:\a b\x.txt".into(), r"C:\y".into()]), "\"C:\\a b\\x.txt\"\r\n\"C:\\y\"");
    }

    #[test]
    fn start_args_selects_files_and_folders_from_any_explorer_syntax() {
        let parse = |items: &[&str]| super::parse_start_target(items.iter().map(|s| s.to_string()));
        assert_eq!(
            parse(&["/select,C:\\Users\\Alice\\file.txt"]),
            (PathBuf::from("C:\\Users\\Alice"), Some("file.txt".into()))
        );
        assert_eq!(
            parse(&["/select", "C:\\Users\\Alice\\My Folder"]),
            (PathBuf::from("C:\\Users\\Alice"), Some("My Folder".into()))
        );
        assert_eq!(
            parse(&["/n", "/select,\"D:\\Media\\clip.mp4\""]),
            (PathBuf::from("D:\\Media"), Some("clip.mp4".into()))
        );
        assert_eq!(
            parse(&["/e,/select,D:\\Projects\\WinRust\\"]),
            (PathBuf::from("D:\\Projects"), Some("WinRust".into()))
        );
        assert_eq!(
            parse(&["--select=C:\\Program", "Files\\App\\app.exe"]),
            (PathBuf::from("C:\\Program Files\\App"), Some("app.exe".into()))
        );
        assert_eq!(parse(&["D:\\Folder\\"]), (PathBuf::from("D:\\Folder"), None));
        assert_eq!(parse(&["C:\\"]), (PathBuf::from("C:\\"), None));
    }

    #[test]
    fn new_window_keeps_the_default_folder_and_file_selection() {
        use std::path::PathBuf;
        let parse = |args: &[&str]| super::parse_start_target(args.iter().map(|a| (*a).to_string()));
        assert_eq!(parse(&["--new-window"]), (PathBuf::from(r"C:\"), None));
        assert_eq!(parse(&[r"D:\my folder", "--new-window"]), (PathBuf::from(r"D:\my folder"), None));
        assert_eq!(parse(&["--select", "Cargo.toml", "--new-window"]),
            (PathBuf::new(), Some("Cargo.toml".into())));
    }
    #[test]
    fn a_tab_request_names_the_folder_and_the_file() {
        assert_eq!(super::parse_tab("C:\\a\0b.txt"), Some(("C:\\a".into(), Some("b.txt".into()))));
        assert_eq!(super::parse_tab("C:\\a\0"), Some(("C:\\a".into(), None)));
        assert_eq!(super::parse_tab("\0b"), None);
        assert_eq!(super::parse_tab("junk"), None);
    }

    #[test]
    fn desktop_grid_reaches_the_bottom_row() {
        let cy = super::desktop_row_spacing(1038, 82, 0);
        assert_eq!(cy, 79);
        assert_eq!(1038 / cy, 13);
        assert_eq!(super::desktop_row_spacing(120, 96, 0), 96); // do not squeeze short views excessively
        assert_eq!(super::desktop_row_spacing(1038, 82, 80), 82); // nor below the height the label lines need
    }

    /// For tests that build desktop icons: GDI+ as the app has it (started once, in main there), and one such test at a time.
    /// Run in parallel threads, one of two such tests got -1 from the shell's system image list (SHGetFileInfoW); the app
    /// asks it from one thread.
    fn icon_test() -> std::sync::MutexGuard<'static, ()> {
        static ONCE: std::sync::Once = std::sync::Once::new();
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        ONCE.call_once(super::ui::gdiplus_start);
        ONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn a_256_dip_desktop_icon_is_built_at_384_px() {
        use windows_sys::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};
        let _one = icon_test();
        unsafe {
            // a folder's icon (the system image list index of C:\Windows) at 500 % on a 150 % display, and on a 125 % one
            let mut fi: super::SHFILEINFOW = std::mem::zeroed();
            super::SHGetFileInfoW(super::w(r"C:\Windows").as_ptr(), 0, &mut fi, std::mem::size_of::<super::SHFILEINFOW>() as u32, super::SHGFI_SYSICONINDEX);
            let idx = fi.iIcon;
            assert!(idx >= 0);
            let icon = super::desk_icons::build_hd_hicon(idx, 384);
            assert!(!icon.is_null(), "GDI+ built the 384 px icon");
            let mut ii: ICONINFO = std::mem::zeroed();
            assert_ne!(GetIconInfo(icon, &mut ii), 0);
            let mut bm: BITMAP = std::mem::zeroed();
            GetObjectW(ii.hbmColor as _, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as _);
            assert_eq!((bm.bmWidth, bm.bmHeight.abs()), (384, 384));
            DeleteObject(ii.hbmColor as _);
            DeleteObject(ii.hbmMask as _);
            // the desktop's image list at that size takes it
            let list = super::ImageList_Create(384, 384, super::ILC_COLOR32 | super::ILC_MASK, 16, 16);
            assert_ne!(list, 0);
            assert!(super::ImageList_ReplaceIcon(list, -1, icon) >= 0);
            super::ImageList_Destroy(list);
            super::DestroyIcon(icon);
            // one cache entry per size: the same icon on both monitors is not rebuilt on every paint
            let (a, b) = (super::desk_icons::ensure_cached(idx, 384), super::desk_icons::ensure_cached(idx, 320));
            assert!(!a.is_null() && !b.is_null() && a != b);
            assert_eq!(super::desk_icons::ensure_cached(idx, 384), a);
            super::desk_icons::clear_cache(384);
        }
    }

    #[test]
    fn ctrl_wheel_steps_through_the_desktop_sizes() {
        use super::desktop_size_step as step;
        assert_eq!(step(100, true), 125);
        assert_eq!(step(125, true), 150);
        assert_eq!(step(500, true), 500); // stays at the ends
        assert_eq!(step(85, false), 75);
        assert_eq!(step(75, false), 75);
        assert_eq!(step(42, true), 125); // an unknown size counts as 100
    }

    #[test]
    fn a_wheel_step_needs_a_whole_notch() {
        use super::wheel_steps as steps;
        assert_eq!(steps(0, 120), (1, 0));
        assert_eq!(steps(0, -240), (-2, 0));
        assert_eq!(steps(0, 40), (0, 40)); // touchpad: a third of a notch
        assert_eq!(steps(80, 40), (1, 0));
        assert_eq!(steps(80, -40), (0, -40)); // the other way starts again
    }

    #[test]
    fn desktop_icons_render_in_a_custom_size_list() {
        let _one = icon_test();
        unsafe {
            let _ = super::InitCommonControlsEx(&super::INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<super::INITCOMMONCONTROLSEX>() as u32,
                dwICC: super::ICC_LISTVIEW_CLASSES,
            });
            let list = super::ImageList_Create(27, 27, super::ILC_COLOR32 | super::ILC_MASK, 1, 1);
            assert_ne!(list, 0);
            super::DESK_IL.set(list as isize);
            let index = super::desktop_icon(0);
            assert!(index >= 0);
            let icon = super::ImageList_GetIcon(list, index, super::ILD_NORMAL);
            assert!(!icon.is_null());
            super::DestroyIcon(icon);
            super::ImageList_Destroy(list);
            super::DESK_IL.set(0);
        }
    }

    #[test]
    fn desktop_follows_the_bars_current_edge() {
        use winrust_common::style::{Side, Style};
        let top = super::RECT { left: 0, top: 0, right: 1920, bottom: 34 };
        let bottom = super::RECT { left: 0, top: 1046, right: 1920, bottom: 1080 };
        assert_eq!(super::bar_strips(Side::Top, Style::Normal, false, top, 1080), (34, 0));
        assert_eq!(super::bar_strips(Side::Bottom, Style::Normal, false, bottom, 1080), (0, 34));
        assert_eq!(super::bar_strips(Side::Bottom, Style::Tiling, false, top, 1080), (34, 0));
        assert_eq!(super::bar_strips(Side::Top, Style::Normal, true, top, 1080), (0, 0));
    }

    #[test]
    fn typing_a_name_finds_the_row_not_the_first_one() {
        let rows = [None, Some("Apps"), Some("Documentos"), Some("docs.txt"), None, Some("Música"), Some("zip")];
        let at = |i: usize| rows[i].map(str::to_string);
        let find = |start, typed| super::find_row(rows.len(), start, typed, at);
        assert_eq!(find(0, "z"), Some(6)); // used to land on row 0
        assert_eq!(find(0, "DOC"), Some(2)); // case is ignored
        assert_eq!(find(3, "doc"), Some(3)); // the search starts at the given row ...
        assert_eq!(find(4, "doc"), Some(2)); // ... and wraps round to the top
        assert_eq!(find(0, "mú"), Some(5)); // accents are plain characters
        assert_eq!(find(0, "x"), None); // no match: the selection stays
        assert_eq!(find(0, ""), None);
        assert_eq!(find(99, "a"), Some(1)); // a stale start row is clamped
        assert_eq!(super::find_row(0, 0, "a", |_| None), None);
    }

    #[test]
    fn window_place_parses_and_rejects_junk() {
        let (max, r) = super::parse_place("max 10 20 1010 680").unwrap();
        assert!(max);
        assert_eq!((r.left, r.top, r.right, r.bottom), (10, 20, 1010, 680));
        assert!(!super::parse_place("normal -1900 5 -900 700").unwrap().0); // a monitor left of the primary
        assert!(super::parse_place("max 0 0 50 50").is_none()); // collapsed
        assert!(super::parse_place("max 0 0 800").is_none());
        assert!(super::parse_place("big 0 0 800 600").is_none());
        assert!(super::parse_place("").is_none());
        assert_eq!(super::parse_sort("1 0\n"), Some((1, false)));
        assert_eq!(super::parse_sort("3 1"), Some((3, true)));
        assert!(super::parse_sort("9 1").is_none() && super::parse_sort("").is_none());
    }

    #[test]
    fn a_zip_opens_like_a_folder_and_gives_real_files() {
        let d = std::env::temp_dir().join(format!("rx-zipview-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("f.txt"), "hello").unwrap();
        let z = d.join("a.zip");
        let mut w = zipx::Writer::new(fs::File::create(&z).unwrap());
        w.add_prepared(zipx::prepare("inner/f.txt".into(), &d.join("f.txt")).unwrap()).unwrap();
        w.add_prepared(zipx::prepare("top.txt".into(), &d.join("f.txt")).unwrap()).unwrap();
        w.finish().unwrap();
        let names = |dir: &PathBuf| rows_of(dir).unwrap().into_iter().map(|r| format!("{}{}", r.name, if r.dir { "/" } else { "" })).collect::<Vec<_>>();
        assert_eq!(names(&z), ["inner/", "top.txt"]); // folders first
        assert_eq!(names(&z.join("inner")), ["f.txt"]);
        assert!(rows_of(&d.join("nothing.zip")).is_none());
        let paths = [z.join("inner").join("f.txt"), z.join("top.txt")];
        let real = real_paths(&paths).unwrap();
        assert!(real.iter().all(|p| p.is_file() && fs::read_to_string(p).unwrap() == "hello"), "{real:?}");
        assert_eq!(real_paths(&[d.join("f.txt")]).unwrap(), [d.join("f.txt")], "ordinary files stay as they are");
        assert!(zip_names(&[z.join("top.txt"), d.join("f.txt")]).is_none(), "mixed selections are not archive selections");
        let _ = fs::remove_dir_all(&d);
        let _ = fs::remove_dir_all(real[0].parent().unwrap());
    }

    /// By hand (needs the real shell): `cargo test -p rust-explorer system_zip -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn system_zip_is_not_in_the_menu() {
        sh::init();
        let f = std::env::temp_dir().join("rx-menu-dump.txt");
        std::fs::write(&f, "x").unwrap();
        let menu = sh::menu_dump(std::slice::from_ref(&f));
        let _ = std::fs::remove_file(f);
        println!("{}", menu.join("
"));
        assert!(menu.iter().any(|l| l.contains("Se&nd to") || l.contains("Send to") || l.contains("&Delete") || l.contains("Delete")), "the menu is there");
        if let Some(n) = sh::system_zip_name() { assert!(!menu.iter().any(|l| l.trim().starts_with(&n)), "{n} should be gone"); }
    }

    use super::*;

    fn r(name: &str, dir: bool, size: u64, time: u64) -> Row { Row { name: name.into(), dir, size, time, icon: -1, thumb: -2 , hdr: false, grp: -1 } }
    fn names(v: &[Row]) -> Vec<&str> { v.iter().map(|r| r.name.as_str()).collect() }

    /// A folder name full of what cmd and PowerShell treat as code: both consoles must land in it and run nothing else.
    #[test]
    fn admin_consoles_take_any_folder_name_literally() {
        use std::os::windows::process::CommandExt;
        assert_eq!(ps_cd("a’b'c"), "Set-Location -LiteralPath 'a’’b''c'"); // the console output below is ASCII only
        // the long form: CI's temp folder is a short name (RUNNER~1), which PowerShell prints expanded
        let tmp = fs::canonicalize(env::temp_dir()).unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let d = PathBuf::from(tmp).join(format!("rx {} a&b'c;d%PATH%e (f)^g!h$i`j", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let sys = PathBuf::from(env::var_os("SystemRoot").unwrap()).join("System32");
        let ds = d.to_string_lossy().into_owned();
        let out = std::process::Command::new(sys.join("cmd.exe")).raw_arg(format!("{} && cd", cmd_args(&ds))).stdin(std::process::Stdio::null()).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).lines().find(|l| !l.trim().is_empty()).map(str::trim), Some(ds.as_str()));
        let out = std::process::Command::new(sys.join(r"WindowsPowerShell\v1.0\powershell.exe"))
            .raw_arg(format!("-NoProfile -Command \"{}; (Get-Location).Path\"", ps_cd(&ds)))
            .stdin(std::process::Stdio::null()).output().unwrap();
        let _ = fs::remove_dir(&d);
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), ds);
        assert!(!console_dir(Path::new(r"Portable devices\Phone")) && !console_dir(&d.join(super::BIN)));
    }

    #[test]
    fn copy_as_path_quotes_every_selection_and_joins_with_crlf() {
        assert_eq!(path_text(&[]), "");
        assert_eq!(path_text(&[PathBuf::from(r"C:\Users\me\note.txt")]), r#""C:\Users\me\note.txt""#);
        assert_eq!(
            path_text(&[
                PathBuf::from(r"C:\Program Files\WinRust\topbar.exe"),
                PathBuf::from(r"D:\日本語\doc 1.pdf"),
            ]),
            "\"C:\\Program Files\\WinRust\\topbar.exe\"\r\n\"D:\\日本語\\doc 1.pdf\"",
        );
    }

    #[test]
    fn desktop_rows_show_file_names_without_shortcut_extensions() {
        assert_eq!(shown_name(r"C:\Users\Public\Desktop\Steam.lnk", true), "Steam");
        assert_eq!(shown_name("Notes.txt", true), "Notes.txt");
        assert_eq!(shown_name(super::BIN, true), "Корзина");
        assert_eq!(shown_name(r"C:\x\Game.URL", true), "Game");
        assert_eq!(shown_name(r"C:\x\Steam.lnk", false), r"C:\x\Steam.lnk");
    }

    #[test]
    fn folders_first_then_by_the_chosen_column() {
        let mut v = vec![r("b.txt", false, 5, 1), r("A", true, 0, 2), r("a.txt", false, 9, 3)];
        sort_rows(&mut v, 0, true, false);
        assert_eq!(names(&v), ["A", "a.txt", "b.txt"]);
        sort_rows(&mut v, 3, false, false); // biggest first, the folder still on top
        assert_eq!(names(&v), ["A", "a.txt", "b.txt"]);
        sort_rows(&mut v, 1, true, false); // oldest first
        assert_eq!(names(&v), ["A", "b.txt", "a.txt"]);
    }

    #[test]
    fn search_hit_paths_sort_by_file_name() {
        let mut v = vec![r("C:\\z\\b.txt", false, 1, 1), r("D:\\a\\a.txt", false, 1, 1)];
        sort_rows(&mut v, 0, true, false);
        assert_eq!(names(&v), ["D:\\a\\a.txt", "C:\\z\\b.txt"]);
    }

    #[test]
    fn numbers_in_names_sort_by_value_like_explorer() {
        let mut v: Vec<Row> = ["10", "2", "1", "100", "11", "01", "1-10", "1-2", "a10", "a2", "a1", "b", "A", "img10", "img2", "file 10", "file 2", "x.txt", "x (1).txt"].iter().map(|n| r(n, false, 0, 0)).collect();
        sort_rows(&mut v, 0, true, false);
        assert_eq!(names(&v), ["01", "1", "1-2", "1-10", "2", "10", "11", "100", "A", "a1", "a2", "a10", "b", "file 2", "file 10", "img2", "img10", "x (1).txt", "x.txt"]);
        sort_rows(&mut v, 0, false, false); // newest first: the same order reversed
        assert_eq!(names(&v), ["x.txt", "x (1).txt", "img10", "img2", "file 10", "file 2", "b", "a10", "a2", "a1", "A", "100", "11", "10", "2", "1-10", "1-2", "1", "01"]);
    }

    #[test]
    fn date_groups_follow_the_calendar() {
        // a Wednesday: the week starts on Monday the 14th, the month on the 1st, last month on the 1st before it, the year on Jan 1st
        let c = BucketCtx { today: 1000, off: 0, week_start: 998, last_week_start: 991, month_start: 990, prev_month_start: 965, year_start: 900 };
        assert_eq!([1001, 1000, 999, 998, 995, 997, 991, 990, 989, 965, 964, 900, 899].map(|d| bucket_of_day(d, &c)), [0, 0, 1, 2, 3, 3, 3, 4, 5, 5, 6, 6, 7]);
        // the same bucket on a Monday: Sunday the 6th is already last week, Saturday the 5th and earlier this month
        let monday = BucketCtx { today: 1000, week_start: 1000, last_week_start: 993, ..c };
        assert_eq!(bucket_of_day(998, &monday), 3);
        assert_eq!(bucket_of_day(993, &monday), 3);
        assert_eq!(bucket_of_day(992, &monday), 4);
    }

    #[test]
    fn date_headings_gather_rows_into_their_groups_and_fold_away() {
        bucket_refresh();
        let c = BCTX.get();
        let at = |day: i64| (day * DAY - c.off) as u64; // local midnight of that day, as FILETIME ticks
        let mut v = vec![r("today", false, 0, at(c.today)), r("yesterday", false, 0, at(c.today - 1)), r("old", false, 0, at(c.today - 400))];
        let hidden = insert_headers(&mut v, 0);
        assert_eq!(names(&v), ["?Сегодня", "today", "?Вчера", "yesterday", "?Давно", "old"]);
        assert!(hidden.iter().all(|h| h.is_empty()));
        let mut v = vec![r("a", false, 0, at(c.today)), r("b", false, 0, at(c.today)), r("c", false, 0, at(c.today - 1))];
        let hidden = insert_headers(&mut v, 1); // the Today group starts folded
        assert_eq!(names(&v), ["?Сегодня", "?Вчера", "c"]);
        assert_eq!(names(&hidden[0]), ["a", "b"]);
    }

    #[test]
    fn history_goes_back_and_forward_and_a_new_visit_drops_the_forward_trail() {
        let mut h = Hist::default();
        for p in ["a", "b", "c"] { h.visit(p.into()); }
        assert_eq!(h.back(), Some("b".into()));
        assert_eq!(h.back(), Some("a".into()));
        assert_eq!(h.back(), None);
        assert_eq!(h.forward(), Some("b".into()));
        h.visit("x".into()); // from b: c is no longer ahead
        assert_eq!(h.forward(), None);
        assert_eq!(h.back(), Some("b".into()));
        h.visit("x".into()); h.visit("x".into()); // same folder twice is one step
        assert_eq!(h.v.len(), 3);
    }

    #[test]
    fn type_and_size_read_like_explorers() {
        // the tests run in Russian (lang!() in a test build), like Explorer's own Type column
        assert_eq!(type_text("x", true), "Папка с файлами");
        assert_eq!(type_text("a.txt", false), "Файл TXT");
        assert_eq!(type_text("C:\\d\\b.tar.gz", false), "Файл GZ");
        assert_eq!(type_text(".gitignore", false), "Файл"); // a dot file has no extension
        assert_eq!(type_text("Makefile", false), "Файл");
        assert_eq!(size_text(1), "1 KB");
        assert_eq!(size_text(2048), "2 KB");
        assert_eq!(size_text(5 << 20), "5.0 MB");
        assert_eq!(size_text(3 << 30), "3.00 GB");
    }

    #[test]
    fn dates_are_formatted_and_zero_is_blank() {
        assert_eq!(date_text(0), "");
        let t = date_text(132_000_000_000_000_000); // some day in 2019, local time zone
        assert!(t.len() == 16 && t.starts_with("20"), "{t}");
    }
}

#[cfg(test)]
mod search_tests {
    #[test]
    fn local_search_finds_names_below_the_folder() {
        let d = std::env::temp_dir().join(format!("rx-search-test-{}", std::process::id()));
        std::fs::create_dir_all(d.join(r"sub\deep")).unwrap();
        for f in [r"Report.txt", r"sub\notes.md", r"sub\deep\REPORT-2.pdf"] { std::fs::write(d.join(f), "x").unwrap(); }
        let (rows, cut, flipped) = super::local_search(&d, "report");
        let (wrong, _, was_flipped) = super::local_search(&d, "кузщке"); // "report" typed in the Russian layout
        let mut names: Vec<String> = rows.iter().map(|r| std::path::Path::new(&r.name).file_name().unwrap().to_string_lossy().into_owned()).collect();
        names.sort();
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(names, ["REPORT-2.pdf", "Report.txt"]); // any case, any depth, absolute paths
        assert!(!cut && !flipped);
        assert!(was_flipped && wrong.len() == 2);
    }

    #[test]
    fn layout_flip_both_ways() {
        assert_eq!(super::flip_layout("сфкпщ"), "cargo");
        assert_eq!(super::flip_layout("ljrevtyns"), "документы");
        assert_eq!(super::flip_layout("Ыфму"), "Save");
    }
}

#[cfg(test)]
mod folder_change_tests {
    #[test]
    fn a_new_file_moves_the_folders_time() {
        let d = std::env::temp_dir().join(format!("winrust-changed-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let before = super::changed_at(&d);
        std::thread::sleep(std::time::Duration::from_millis(50));
        std::fs::write(d.join("new.txt"), "x").unwrap();
        let after = super::changed_at(&d);
        let _ = std::fs::remove_dir_all(&d);
        assert_ne!(before, after);
    }
}
