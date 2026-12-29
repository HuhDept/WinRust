//! WinRust's Open dialog for one file, and the folder chooser, in the look of WinRust Explorer. The caller of the first keeps
//! its original picker as a fallback.
#![allow(unsafe_op_in_unsafe_fn)]
mod controls;
mod crumbs;
mod folder;
mod host;
mod keys;
mod layout;
mod list;
mod listing;
mod look;
mod places;
mod run;
mod strings;
mod trail;
mod window;

use std::{cell::{Cell, RefCell}, path::{Path, PathBuf}, ptr::{null, null_mut}, rc::Rc, time::Duration};
use windows_sys::Win32::{
    Foundation::*, Graphics::{Dwm::*, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use winrust_common::{THIS_PC, paint::fill, reg};

pub use folder::choose_folder;
use listing::{Reader, Row, Want};
use look::Look;
pub use window::named_folder;
use window::home;

pub(crate) const READY: u32 = WM_APP+1; // the reader has an answer
/// Something was pressed or chosen: wParam = control id | event << 16, lParam = what the event says. Posted by the window
/// procedure and the parts to the message loop, which owns what is open.
pub(crate) const ACTION: u32 = WM_APP+2;
pub(crate) const ICONS: u32 = WM_APP+4; // the list has icons of its own to take
pub(crate) const DRIVES: u32 = WM_APP+5; // the pane has the drives to take

pub(crate) const UP: i32 = 1000;
pub(crate) const LOCATION: i32 = 1001; // the path as text; the crumbs lie over it until it has the focus
pub(crate) const QUERY: i32 = 1002;
pub(crate) const LIST: i32 = 1003;
pub(crate) const NAME: i32 = 1004;
pub(crate) const TYPES: i32 = 1005;
pub(crate) const STATUS: i32 = 1006;
pub(crate) const NATIVE: i32 = 1007;
pub(crate) const BACK: i32 = 1008;
pub(crate) const NEW: i32 = 1009; // folders only
pub(crate) const PLACES: i32 = 1010;
pub(crate) const FORWARD: i32 = 1011;
pub(crate) const REFRESH: i32 = 1012;
pub(crate) const CRUMBS: i32 = 1013;
pub(crate) const HIDDEN: i32 = 1014; // no control: show or hide hidden files
pub(crate) const LABEL: i32 = 1015; // "File name:"

// events of LIST, PLACES and CRUMBS in an ACTION
pub(crate) const SELECTED: u32 = 1; // LIST: another row, or none, is selected
pub(crate) const OPENED: u32 = 2; // a row (double click, Enter), a place or a crumb (lParam = its index)
pub(crate) const ORDERED: u32 = 3; // LIST: another sort order
pub(crate) const RENAMED: u32 = 4; // LIST: a name was typed over a row's, see `list::renamed`

pub(crate) const CLASS: &str = "WinRust.OpenPicker";

pub(crate) fn w(text: &str) -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() }

#[derive(Debug, PartialEq)]
pub enum Choice {
    /// The file, or the folder where folders are chosen.
    File(PathBuf),
    Cancel,
    Windows,
}

/// The window's state. It lives in `show`, and the window has its address.
pub(crate) struct View {
    pub(crate) hwnd: Cell<HWND>,
    pub(crate) folders: bool, // a folder is chosen, not a file
    pub(crate) look: RefCell<Rc<Look>>,
    pub(crate) parts: Cell<layout::Parts>,
    pub(crate) list: list::List,
    pub(crate) places: places::Places,
    pub(crate) crumbs: crumbs::Crumbs,
    pub(crate) hot: Cell<HWND>, // the button under the pointer
    pub(crate) last: Cell<HWND>, // what had the focus before another window took it
    pub(crate) failed: Cell<bool>, // the status line says what went wrong
    pub(crate) late: RefCell<Vec<(u32, usize, isize)>>, // READY and ACTION that came while Windows ran a loop of its own: a menu, moving the window
}

impl View {
    fn new(folders: bool, dpi: i32) -> Self {
        Self { hwnd: Cell::new(null_mut()), folders, look: RefCell::new(Rc::new(Look::new(dpi))), parts: Cell::default(), list: list::List::default(),
            places: places::Places::default(), crumbs: crumbs::Crumbs::default(), hot: Cell::new(null_mut()), last: Cell::new(null_mut()), failed: Cell::new(false), late: RefCell::default() }
    }

    pub(crate) fn look(&self) -> Rc<Look> { self.look.borrow().clone() }

    pub(crate) fn control(&self, id: i32) -> HWND { unsafe { GetDlgItem(self.hwnd.get(), id) } }

    /// Remembers what has the focus, if it is in this window.
    pub(crate) unsafe fn keep_focus(&self) {
        let now = GetFocus();
        if IsChild(self.hwnd.get(), now) != 0 { self.last.set(now); }
    }

    /// Hands an event to the message loop.
    pub(crate) fn act(&self, id: i32, event: u32, data: isize) { unsafe { PostMessageW(self.hwnd.get(), ACTION, id as usize & 0xFFFF | (event as usize) << 16, data); } }
}

/// The explorer keeps some switches as empty files in %APPDATA%.
pub(crate) fn marker(file: &str) -> bool { std::env::var_os("APPDATA").is_some_and(|a| Path::new(&a).join(file).exists()) }

/// A folder option as the explorer reads it: Windows' own, `name`, where 1 is on (`Hidden` has 2 for off), or without one the explorer's `file`.
pub(crate) fn option(name: &str, file: &str) -> bool {
    winrust_common::reg::get_dword(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", name).map_or_else(|| marker(file), |v| v == 1)
}

/// The view of the picker window `h`; None before it has one and after its end.
pub(crate) unsafe fn view<'a>(h: HWND) -> Option<&'a View> { (GetWindowLongPtrW(h, GWLP_USERDATA) as *const View).as_ref() }

thread_local! { static LAST: RefCell<Option<PathBuf>> = const { RefCell::new(None) }; }

/// Keep the last folder in this UI thread only.
pub fn choose(owner: HWND, spec: &str, fallback: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
    let start=LAST.with_borrow(Clone::clone);
    finish(owner,open(owner,start.as_deref(),spec,false),fallback)
}

/// Do not feed an explicit switch to the Windows dialog back into the companion.
fn finish(owner: HWND, choice: Choice, fallback: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
    let file=match choice {
        Choice::Cancel=>return None,
        Choice::File(path)=>path,
        Choice::Windows=>{
            let prop=windows_sys::core::w!("WinRust.DirectPicker");
            let marked=!owner.is_null() && unsafe { SetPropW(owner,prop,owner) }!=0;
            let file=fallback();
            if marked { unsafe { RemovePropW(owner,prop); } }
            file?
        }
    };
    LAST.set(file.parent().map(Path::to_owned));
    Some(file)
}

pub fn open(owner: HWND, folder: Option<&Path>, spec: &str, external: bool) -> Choice {
    let filters = listing::filters(spec);
    if filters.is_empty() { Choice::Windows } else { show(owner, folder, &filters, external, None) }
}

/// The size it was closed with, in DIP: another monitor may have another scale.
const SIZE_KEY: &str = r"HKCU\Software\WinRust\Windows";

fn saved_size() -> Option<(i32, i32)> {
    let text = reg::get_text(SIZE_KEY, "picker")?;
    let (w, h) = text.split_once(' ')?;
    Some((w.parse().ok()?, h.parse().ok()?)).filter(|&(w, h)| (layout::MIN.0..=8000).contains(&w) && (layout::MIN.1..=8000).contains(&h))
}

unsafe fn save_size(h: HWND, dpi: i32) {
    let mut r = RECT::default();
    if IsZoomed(h) != 0 || GetWindowRect(h, &mut r) == 0 { return; }
    let size = ((r.right-r.left)*96/dpi, (r.bottom-r.top)*96/dpi);
    if saved_size().unwrap_or(layout::START) != size { reg::set_text(SIZE_KEY, "picker", &format!("{} {}", size.0, size.1)); }
}

/// A local dialog disables its owner for the modal loop. For a foreign dialog the
/// host stays enabled but hidden while the companion owns the interaction.
/// Without filters it chooses a folder.
fn show(owner: HWND, folder: Option<&Path>, filters: &[(&str, &str)], external: bool, title: Option<&str>) -> Choice {
    unsafe {
        let _host = host::Host::enter();
        let instance = GetModuleHandleW(null());
        let class = w(CLASS);
        let wc = WNDCLASSW { lpfnWndProc: Some(window::wnd), hInstance: instance, lpszClassName: class.as_ptr(), hCursor: LoadCursorW(null_mut(), IDC_ARROW), ..Default::default() };
        if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS { return Choice::Windows; }
        let mut area = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTOPRIMARY), &mut area) == 0 { return Choice::Windows; }
        let r = area.rcWork;
        let title = format!("{}  ·  WinRust Explorer", title.unwrap_or(strings::accept(filters.is_empty())));
        // Cross-process ownership attaches the input queues. Keep the host free
        // to process its hide request and its own validation messages.
        let (parent, foreign) = if external { (null_mut(), owner) } else { (owner, null_mut()) };
        let h = CreateWindowExW(WS_EX_DLGMODALFRAME|WS_EX_CONTROLPARENT, class.as_ptr(), w(&title).as_ptr(),
            WS_POPUP|WS_CAPTION|WS_SYSMENU|WS_THICKFRAME|WS_CLIPCHILDREN, (r.left+r.right)/2, (r.top+r.bottom)/2, 0, 0, parent, null_mut(), instance, null());
        if h.is_null() { return Choice::Windows; }
        // the folder is read while the controls are made
        let reader = Reader::new(h as isize);
        let dpi = host::dpi(h);
        let (width, height) = saved_size().unwrap_or(layout::START);
        let (width, height) = ((width*dpi/96).min(r.right-r.left), (height*dpi/96).min(r.bottom-r.top));
        let started = reader.request(folder.map_or_else(home, Path::to_path_buf), Want::Start);
        let view = View::new(filters.is_empty(), dpi);
        view.hwnd.set(h);
        SetWindowLongPtrW(h, GWLP_USERDATA, &view as *const _ as _);
        SetWindowPos(h, null_mut(), (r.left+r.right-width)/2, (r.top+r.bottom-height)/2, width, height, SWP_NOZORDER|SWP_NOACTIVATE);
        let disable = !external && !owner.is_null() && IsWindowEnabled(owner) != 0;
        if disable { EnableWindow(owner, 0); }
        let result = if started && window::controls(&view, filters) { run::run(&view, &reader, filters, foreign) } else { Choice::Windows };
        if IsWindow(h) != 0 { save_size(h, view.look().dpi); }
        if disable { EnableWindow(owner, 1); }
        if IsWindow(h) != 0 { DestroyWindow(h); }
        if !parent.is_null() && IsWindow(parent) != 0 { SetActiveWindow(parent); }
        result
    }
}
