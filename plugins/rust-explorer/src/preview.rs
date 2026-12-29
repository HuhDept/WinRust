//! A bigger picture next to the pointer while it rests on a picture or a video (#139), like QTTabBar.
//! shortcut: a video shows its thumbnail frame, it does not play; playing needs Media Foundation.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::{Cell, RefCell}, fs, os::windows::fs::MetadataExt, path::{Path, PathBuf}, ptr, sync::{Arc, Condvar, Mutex, OnceLock, atomic::{AtomicUsize, Ordering::Relaxed}}, time::{Duration, Instant}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

use crate::wm::WM_IMAGE;
const SIZE: i32 = 400;

#[derive(Clone)]
struct PreviewJob { asked: usize, list: usize, main: isize, era: u32, path: PathBuf }
static LATEST: AtomicUsize = AtomicUsize::new(0);
static PREVIEW_SLOT: OnceLock<Arc<(Mutex<Option<PreviewJob>>, Condvar)>> = OnceLock::new();

fn should_decode(asked: usize, latest: &AtomicUsize) -> bool {
    asked == latest.load(Relaxed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HoverAction { ImagePreview, ItemTip }

/// Hovering over a filename label always shows the full-filename InfoTip instead of covering the name
/// with a floating image popup; non-media items and disabled hover previews also show the InfoTip.
fn hover_action(on_label: bool, preview_off: bool, is_media: bool) -> HoverAction {
    if on_label || preview_off || !is_media { HoverAction::ItemTip } else { HoverAction::ImagePreview }
}

thread_local! {
    static POPUP: Cell<isize> = const { Cell::new(0) };
    static ROW: Cell<isize> = const { Cell::new(-1) }; // the row being previewed / tipped
    static ON_LABEL: Cell<bool> = const { Cell::new(false) }; // whether hover was on the filename label
    static ASKED: Cell<usize> = const { Cell::new(0) }; // counts requests: a late picture of an earlier one is dropped
    static JOB: RefCell<Option<PreviewJob>> = const { RefCell::new(None) }; // the last request
    static BMP: Cell<isize> = const { Cell::new(0) };
    static OFF_CACHE: Cell<Option<(Instant, bool)>> = const { Cell::new(None) };
}

/// The marker's presence turns the preview off.
pub fn off_marker() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"rust-explorer\no-hover-preview")
}

pub fn reset_off_cache() { OFF_CACHE.set(None); }

pub(crate) fn is_off() -> bool {
    if let Some((at, off)) = OFF_CACHE.get() && at.elapsed() < Duration::from_secs(2) {
        return off;
    }
    let off = off_marker().exists();
    OFF_CACHE.set(Some((Instant::now(), off)));
    off
}

fn is_media(p: &Path) -> bool {
    if crate::models::supports(p) { return !crate::icons_only::on() && crate::models::enabled(p); }
    crate::thumbcache::is_media(p)
}

/// Require a local regular file for disk cache reads and model decoding.
pub(crate) fn local_file(m: &fs::Metadata) -> bool {
    const REMOTE: u32 = 0x1000 | 0x0004_0000 | 0x0040_0000; // OFFLINE, RECALL_ON_OPEN, RECALL_ON_DATA_ACCESS
    m.is_file() && m.file_attributes() & REMOTE == 0
}

/// Whether the file is on this disk, or only in the cloud: reading it would download it (#134), but the cloud has a small picture of it.
/// None: it is neither, as a file in an archive.
fn here(p: &Path) -> Option<bool> {
    const CLOUD: u32 = 0x0040_0000; // RECALL_ON_DATA_ACCESS
    const AWAY: u32 = 0x1000 | 0x0004_0000; // OFFLINE, RECALL_ON_OPEN
    let has = fs::metadata(p).ok().filter(|m| m.is_file())?.file_attributes();
    if has & CLOUD != 0 { Some(false) } else { (has & AWAY == 0).then_some(true) }
}

/// Top left of a w x h popup at the pointer: below right of it, on the other side where the work area ends.
fn place((x, y): (i32, i32), (w, h): (i32, i32), a: RECT) -> (i32, i32) {
    const GAP: i32 = 20;
    let px = if x + GAP + w <= a.right { x + GAP } else { x - GAP - w };
    let py = if y + GAP + h <= a.bottom { y + GAP } else { y - GAP - h };
    (px.max(a.left), py.max(a.top))
}

pub unsafe fn attach(list: HWND) {
    SetWindowSubclass(list, Some(list_proc), 1, 0);
}

pub(crate) unsafe fn hide() {
    ROW.set(-1);
    ON_LABEL.set(false);
    let next = ASKED.get().wrapping_add(1);
    ASKED.set(next);
    LATEST.store(next, Relaxed);
    if POPUP.get() != 0 {
        ShowWindow(POPUP.get() as HWND, SW_HIDE);
    }
    crate::item_tip::hide();
}

/// Returns `(row, on_label)` under the cursor. In icon/thumbnail views, anything at or below the
/// icon rect (the filename label region) counts as `on_label` so hovering a truncated filename
/// always shows the full-filename tooltip rather than covering the text with an image preview.
unsafe fn row_hit(list: HWND) -> (isize, bool) {
    let mut ht: LVHITTESTINFO = std::mem::zeroed();
    GetCursorPos(&mut ht.pt);
    ScreenToClient(list, &mut ht.pt);
    let row = SendMessageW(list, LVM_HITTEST, 0, &mut ht as *mut _ as isize);
    if row < 0 { return (-1, false); }
    let mut on_label = ht.flags & LVHT_ONITEMLABEL != 0;
    if !on_label && SendMessageW(list, LVM_GETVIEW, 0, 0) == LV_VIEW_ICON as isize {
        let mut ir = RECT { left: LVIR_ICON as i32, ..std::mem::zeroed() };
        if SendMessageW(list, LVM_GETITEMRECT, row as usize, &mut ir as *mut _ as isize) != 0 && ht.pt.y >= ir.bottom {
            on_label = true;
        }
    }
    (row, on_label)
}

unsafe fn follow() {
    let popup = POPUP.get() as HWND;
    if popup.is_null() || IsWindowVisible(popup) == 0 {
        return;
    }
    let mut c = POINT { x: 0, y: 0 };
    GetCursorPos(&mut c);
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(popup, &mut r);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST), &mut mi);
    let (x, y) = place((c.x, c.y), (r.right - r.left, r.bottom - r.top), mi.rcWork);
    SetWindowPos(popup, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
}

unsafe fn ask(list: HWND) {
    let (row, on_label) = row_hit(list);
    if row < 0
        || (row == ROW.get() && on_label == ON_LABEL.get())
        || GetForegroundWindow() != GetAncestor(list, GA_ROOT)
        || SendMessageW(list, LVM_GETEDITCONTROL, 0, 0) != 0
    {
        return;
    }
    let row_info = super::ST.with(|c| {
        c.try_borrow().ok().and_then(|st| {
            let r = st.rows.get(row as usize)?;
            if r.hdr { return None; }
            let media = !r.dir && !(crate::this_pc(&st.dir) && !crate::ui::searching())
                && !crate::in_zip() && !crate::sh::is_portable(&st.dir);
            let path = media.then(|| crate::exact::row_path(&st.dir, &r.name)).filter(|p| is_media(p));
            Some(path)
        })
    });
    hide();
    let Some(media_path) = row_info else { return };
    ROW.set(row);
    ON_LABEL.set(on_label);
    match hover_action(on_label, is_off(), media_path.is_some()) {
        HoverAction::ItemTip => crate::item_tip::show_for_row(list, row as usize),
        HoverAction::ImagePreview => {
            let Some(path) = media_path else { return };
            let job = PreviewJob { asked: ASKED.get(), list: list as usize, main: GetAncestor(list, GA_ROOT) as isize, era: crate::wm::LISTING.current(), path };
            JOB.set(Some(job.clone()));
            push(job);
        }
    }
}

/// The shell has the picture of `path` now: asked for once more when it is the one being previewed.
pub(crate) fn made_later(path: &Path) {
    let job = JOB.with_borrow(|j| j.as_ref().filter(|j| j.asked == ASKED.get() && crate::pins::same_path(&j.path, path)).cloned());
    if let Some(job) = job { push(job); }
}

fn push(job: PreviewJob) {
    let shared = PREVIEW_SLOT.get_or_init(|| {
        let shared = Arc::new((Mutex::new(None::<PreviewJob>), Condvar::new()));
        let worker = Arc::clone(&shared);
        std::thread::spawn(move || unsafe {
            let (lock, cvar) = &*worker;
            loop {
                let job = {
                    let Ok(mut slot) = lock.lock() else { return };
                    while slot.is_none() {
                        slot = match cvar.wait(slot) { Ok(g) => g, Err(_) => return };
                    }
                    slot.take()
                };
                let Some(job) = job else { continue };
                if !should_decode(job.asked, &LATEST) {
                    continue;
                }
                let Some(here) = here(&job.path) else { continue };
                if let Some(bmp) = super::sh::image_so_far(&job.path, SIZE, here, job.main, job.era) && (!should_decode(job.asked, &LATEST) || PostMessageW(job.list as HWND, WM_IMAGE, job.asked, bmp) == 0) {
                    DeleteObject(bmp as _);
                }
            }
        });
        shared
    });
    if let Ok(mut slot) = shared.0.lock() {
        *slot = Some(job);
        shared.1.notify_one();
    }
}

unsafe fn show(list: HWND, bmp: isize) {
    let mut bm: BITMAP = std::mem::zeroed();
    GetObjectW(bmp as _, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _);
    let inst = GetModuleHandleW(ptr::null());
    if POPUP.get() == 0 {
        let class = super::w("RxPreview");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(popup_proc);
        wc.hInstance = inst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let p = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT, class.as_ptr(), ptr::null(), WS_POPUP | WS_BORDER, 0, 0, 1, 1, GetAncestor(list, GA_ROOT), ptr::null_mut(), inst, ptr::null());
        POPUP.set(p as isize);
    }
    let old = BMP.replace(bmp);
    if old != 0 {
        DeleteObject(old as _);
    }
    let popup = POPUP.get() as HWND;
    SetWindowPos(popup, HWND_TOPMOST, 0, 0, bm.bmWidth + 2, bm.bmHeight + 2, SWP_NOMOVE | SWP_NOACTIVATE);
    ShowWindow(popup, SW_SHOWNOACTIVATE);
    InvalidateRect(popup, ptr::null(), 0);
    follow();
}

unsafe extern "system" fn popup_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m != WM_PAINT {
        return DefWindowProcW(h, m, wp, lp);
    }
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(h, &mut ps);
    let mem = CreateCompatibleDC(dc);
    let old = SelectObject(mem, BMP.get() as _);
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    BitBlt(dc, 0, 0, r.right, r.bottom, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old);
    DeleteDC(mem);
    EndPaint(h, &ps);
    0
}

unsafe extern "system" fn list_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    match m {
        WM_MOUSEMOVE => {
            if ROW.get() >= 0 {
                let (row, on_label) = row_hit(h);
                if row != ROW.get() || (!is_off() && on_label != ON_LABEL.get()) {
                    hide();
                }
            }
            follow();
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_HOVER | TME_LEAVE, hwndTrack: h, dwHoverTime: 400 };
            TrackMouseEvent(&mut t);
        }
        // ours alone (TME_HOVER above): the list view selects the row under the pointer on WM_MOUSEHOVER once it has been
        // clicked, so passing it on made every row the pointer rested on the selection (#230)
        WM_MOUSEHOVER => {
            ask(h);
            return 0;
        }
        WM_IMAGE => {
            if wp == ASKED.get() && ROW.get() >= 0 {
                show(h, lp);
            } else {
                DeleteObject(lp as _);
            }
            return 0;
        }
        // anything that moves or replaces the rows under the pointer
        WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSEWHEEL | WM_KEYDOWN | WM_KILLFOCUS | LVM_SETITEMCOUNT => hide(),
        _ => {}
    }
    DefSubclassProc(h, m, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_stays_in_the_work_area() {
        let a = RECT { left: 0, top: 0, right: 1000, bottom: 800 };
        assert_eq!(place((100, 100), (400, 300), a), (120, 120));
        assert_eq!(place((900, 700), (400, 300), a), (480, 380)); // flips to the other side of the pointer
        assert_eq!(place((10, 10), (2000, 2000), a), (0, 0));
    }

    #[test]
    fn pictures_and_videos_only() {
        assert!(is_media(Path::new("a.MP4")) && is_media(Path::new("b.jpg")));
        assert!(!is_media(Path::new("c.txt")) && !is_media(Path::new("mp4")));
    }

    #[test]
    fn stale_preview_requests_are_skipped() {
        let latest = AtomicUsize::new(5);
        assert!(should_decode(5, &latest));
        assert!(!should_decode(4, &latest));
        latest.store(6, Relaxed);
        assert!(!should_decode(5, &latest));
        assert!(should_decode(6, &latest));
    }

    #[test]
    fn hovering_label_or_disabled_preview_shows_full_name_tip_never_image() {
        assert_eq!(hover_action(true, false, true), HoverAction::ItemTip);
        assert_eq!(hover_action(true, true, true), HoverAction::ItemTip);
        assert_eq!(hover_action(false, true, true), HoverAction::ItemTip);
        assert_eq!(hover_action(false, false, false), HoverAction::ItemTip);
        assert_eq!(hover_action(false, false, true), HoverAction::ImagePreview);
    }
}
