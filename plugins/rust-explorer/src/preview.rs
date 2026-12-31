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
    super::is_pic(p) || p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v", "mpg", "mpeg", "ts"].contains(&e.to_ascii_lowercase().as_str()))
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

unsafe fn hide() {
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
                && !crate::in_zip() && !crate::sh::is_portable(&st.dir) && !crate::ftp::is_ftp(&st.dir);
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

/// Whether `pixels` (0xAARRGGBB) carry real alpha: some pixel is not opaque and some pixel is not fully
/// transparent. An all-opaque bitmap and one whose alpha byte is unused (all zero, some Shell providers)
/// are plain copies; anything else (a transparent PNG, whatever its file type or origin) must composite.
fn has_alpha(pixels: &[u32]) -> bool {
    pixels.iter().any(|&p| (p >> 24) != 0xFF) && pixels.iter().any(|&p| (p >> 24) != 0)
}

/// The size of a bitmap, `None` when GDI cannot describe it or it exceeds the preview size:
/// pixels are only ever read into a buffer bounded by `SIZE`, anything bigger takes the plain copy.
unsafe fn bmp_size(bmp: isize) -> Option<(i32, i32)> {
    unsafe {
        let mut bm: BITMAP = std::mem::zeroed();
        if GetObjectW(bmp as HGDIOBJ, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _) == 0 { return None; }
        let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
        (w > 0 && h > 0 && w <= SIZE && h <= SIZE).then_some((w, h))
    }
}

/// Whether the pixels are straight alpha: some partially transparent pixel has a channel above
/// its alpha. Alpha-0 pixels never count (hidden RGB). No evidence means premultiplied: a
/// uniformly dark straight source is indistinguishable from premultiplied, and that ambiguity
/// is unavoidable; it keeps the premultiplied reading.
/// The hover bitmap comes from one `GetImage` call for one file (see `sh::image_so_far`) and
/// arrives as a bare `HBITMAP`: no encoding metadata travels with it, and the `SIIGBF` flags
/// say nothing about alpha encoding. So one encoding is assumed for the whole image. A truly
/// mixed bitmap (straight edges over premultiplied interior, as the desktop canvas composite
/// can produce) is indistinguishable here from a straight gradient: evidence from one pixel
/// scales the rest, which rescues straight gradients and would rescale genuinely
/// premultiplied pixels in such a mix. Both readings cannot be satisfied from the same bytes.
fn is_straight(pixels: &[u32]) -> bool {
    pixels.iter().any(|&p| {
        let a = p >> 24;
        a > 0 && a < 255 && (((p >> 16) & 255) > a || ((p >> 8) & 255) > a || (p & 255) > a)
    })
}
/// One pixel made premultiplied under the bitmap-wide `straight` decision: in straight mode
/// every channel scales by its alpha; otherwise channels are already premultiplied and stay.
/// Alpha 0 always hides its RGB.
fn to_premult(pixel: u32, straight: bool) -> u32 {
    let [a, r, g, b] = pixel.to_be_bytes();
    if a == 0 { return 0; }
    if !straight { return pixel; }
    let s = |c: u8| ((c as u16 * a as u16 + 127) / 255) as u8;
    u32::from_be_bytes([a, s(r), s(g), s(b)])
}

/// The plain copy: the pre-#4557 paint, and the fallback for every failure below. Releases its DC.
unsafe fn copy_bmp(dc: HDC, bmp: isize, w: i32, h: i32) {
    let mem = CreateCompatibleDC(dc);
    if mem.is_null() { return; }
    let old = SelectObject(mem, bmp as HGDIOBJ);
    BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old);
    DeleteDC(mem);
}

/// Paints the preview bitmap `bmp` into `dc` in a `w` x `h` rect over background colour `bg` (COLORREF).
/// Shell pixels can be premultiplied or straight alpha (the reporter's smoke is one grey at every
/// coverage: straight), so the encoding is decided once per bitmap (`is_straight`: any
/// partial pixel with a channel above its alpha), every partial pixel is made premultiplied
/// the same way, composited over `bg`
/// in a buffer bounded by `SIZE` and blitted with `SetDIBitsToDevice`; `SRCCOPY` alone showed
/// transparent pixels black (#4557). Pixels are read before the bitmap is selected anywhere.
/// All-opaque and all-zero-alpha bitmaps (`has_alpha` false) and every failure take the plain copy,
/// so their RGB (including hidden RGB under an unused alpha byte) is never altered.
unsafe fn paint_preview(dc: HDC, bmp: isize, w: i32, h: i32, bg: u32) {
    if bmp == 0 || dc.is_null() || w <= 0 || h <= 0 { return; }
    let size = unsafe { bmp_size(bmp) };
    let Some((sw, sh)) = size else { unsafe { copy_bmp(dc, bmp, w, h) }; return; };
    let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: sw, biHeight: -sh,
        biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..unsafe { std::mem::zeroed() }
    };
    let mut px = vec![0u32; (sw as usize) * (sh as usize)];
    let scr = unsafe { GetDC(ptr::null_mut()) };
    let got = unsafe { GetDIBits(scr, bmp as HGDIOBJ, 0, sh as u32, px.as_mut_ptr() as *mut _, &mut bi, DIB_RGB_COLORS) };
    unsafe { ReleaseDC(ptr::null_mut(), scr); }
    if got != sh || !has_alpha(&px) { unsafe { copy_bmp(dc, bmp, w, h) }; return; }
    let (br, bgc, bb) = (bg & 255, (bg >> 8) & 255, (bg >> 16) & 255);
    let straight = is_straight(&px);
    for p in &mut px {
        let q = to_premult(*p, straight);
        let a = (q >> 24) & 255;
        let over = |c: u32, b: u32| (c + (b * (255 - a) + 127) / 255).min(255);
        *p = 0xFF00_0000 | (over((q >> 16) & 255, br) << 16) | (over((q >> 8) & 255, bgc) << 8) | over(q & 255, bb);
    }
    let (dw, dh) = (w.min(sw), h.min(sh));
    let painted = unsafe { SetDIBitsToDevice(dc, 0, 0, dw as u32, dh as u32, 0, 0, 0, dh as u32, px.as_ptr() as *const _, &bi, DIB_RGB_COLORS) };
    if painted != dh { unsafe { copy_bmp(dc, bmp, w, h) }; }
}

unsafe extern "system" fn popup_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m != WM_PAINT {
        return DefWindowProcW(h, m, wp, lp);
    }
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(h, &mut ps);
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    paint_preview(dc, BMP.get(), r.right, r.bottom, crate::ui::pal().bg);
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

    /// A top-down 32-bit DIB section filled with `pixels` (0xAARRGGBB each); caller deletes it.
    unsafe fn dib(pixels: &[u32], w: i32, h: i32) -> (HBITMAP, *mut u32) {
        unsafe {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits: *mut std::ffi::c_void = ptr::null_mut();
            let bmp = CreateDIBSection(ptr::null_mut(), &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            assert!(!bmp.is_null() && !bits.is_null(), "test DIB section");
            let slice = std::slice::from_raw_parts_mut(bits as *mut u32, pixels.len());
            slice.copy_from_slice(pixels);
            (bmp, bits as *mut u32)
        }
    }

    /// Paints `src` (w x h) over `bg` into a fresh destination and returns its RGB triples, cleaning up either way.
    unsafe fn painted(src_px: &[u32], w: i32, h: i32, bg: u32) -> Vec<(i32, i32, i32)> {
        unsafe {
            let (src, _) = dib(src_px, w, h);
            let (dst, bits) = dib(&vec![0xDEAD_BEEF; src_px.len()], w, h);
            let dc = CreateCompatibleDC(ptr::null_mut());
            assert!(!dc.is_null(), "test DC");
            let old = SelectObject(dc, dst as HGDIOBJ);
            paint_preview(dc, src as isize, w, h, bg);
            let got: Vec<(i32, i32, i32)> = std::slice::from_raw_parts(bits, src_px.len())
                .iter()
                .map(|&p| (((p >> 16) & 255) as i32, ((p >> 8) & 255) as i32, (p & 255) as i32))
                .collect();
            SelectObject(dc, old);
            DeleteDC(dc);
            DeleteObject(dst as HGDIOBJ);
            DeleteObject(src as HGDIOBJ);
            got
        }
    }

    fn near(got: (i32, i32, i32), want: (i32, i32, i32)) -> bool {
        let d = |a: i32, b: i32| (a - b).abs() <= 2;
        d(got.0, want.0) && d(got.1, want.1) && d(got.2, want.2)
    }

    #[test]
    fn transparent_premultiplied_pixels_composite_over_the_background() {
        // Real premultiplied pixels, as IShellItemImageFactory hands them over: a fully
        // transparent pixel, half-transparent red (R already multiplied by alpha), an
        // opaque green and quarter-transparent white smoke.
        let src = [0x0000_0000u32, 0x8080_0000, 0xFF00_FF00, 0x4040_4040];
        let bg = 0x0020_2020; // COLORREF: RGB (32, 32, 32)
        let got = unsafe { painted(&src, 4, 1, bg) };
        assert!(near(got[0], (32, 32, 32)), "transparent must show the background, got {:?}", got[0]);
        assert!(near(got[1], (144, 16, 16)), "half premultiplied red over the background, got {:?}", got[1]);
        assert_eq!(got[2], (0, 255, 0), "opaque pixels keep their RGB");
        assert!(near(got[3], (88, 88, 88)), "quarter premultiplied white over the background, got {:?}", got[3]);
    }

    #[test]
    fn straight_alpha_grey_at_varying_coverage_composites_by_alpha() {
        // The reporter's smoke: one grey RGB at every coverage, alpha NOT premultiplied
        // (channels exceed alpha). Coverage must drive the result: the hidden RGB of a
        // fully transparent pixel shows only the background, and each step blends by alpha.
        let src = [0x00C8_C8C8u32, 0x40C8_C8C8, 0x80C8_C8C8, 0xFFC8_C8C8];
        let got = unsafe { painted(&src, 4, 1, 0x0020_2020) };
        assert!(near(got[0], (32, 32, 32)), "alpha 0 hides RGB 200, got {:?}", got[0]);
        assert!(near(got[1], (74, 74, 74)), "200 at alpha 64 over 32, got {:?}", got[1]);
        assert!(near(got[2], (116, 116, 116)), "200 at alpha 128 over 32, got {:?}", got[2]);
        assert_eq!(got[3], (200, 200, 200), "opaque keeps RGB");
        // A straight saturated colour takes the same path once, not twice.
        let got = unsafe { painted(&[0x80FF_0000], 1, 1, 0x0020_2020) };
        assert!(near(got[0], (144, 16, 16)), "straight red at alpha 128 over 32, got {:?}", got[0]);
    }

    #[test]
    fn straight_evidence_scales_the_whole_gradient() {
        // One bright straight pixel (a channel above its alpha) marks the whole bitmap
        // straight: every partial pixel scales by its alpha, even dark ones a per-pixel
        // check would leave falsely premultiplied (64 at alpha 128 over 32 is 48, not 80).
        let src = [0x40C8_C8C8u32, 0x8040_4040, 0x8080_8080, 0xFFC8_C8C8];
        let got = unsafe { painted(&src, 4, 1, 0x0020_2020) };
        assert!(near(got[0], (74, 74, 74)), "200 at alpha 64, got {:?}", got[0]);
        assert!(near(got[1], (48, 48, 48)), "64 at alpha 128 scaled, got {:?}", got[1]);
        assert!(near(got[2], (80, 80, 80)), "128 at alpha 128 scaled, got {:?}", got[2]);
        assert_eq!(got[3], (200, 200, 200), "opaque keeps RGB");
        // No evidence anywhere (every channel within its alpha): a premultiplied
        // gradient stays untouched, including the 128-at-128 pixel that read 80 above.
        let src = [0x4040_4040u32, 0x8080_8080, 0xC0C0_C0C0];
        let got = unsafe { painted(&src, 3, 1, 0x0020_2020) };
        assert!(near(got[0], (88, 88, 88)), "premultiplied 64 at alpha 64, got {:?}", got[0]);
        assert!(near(got[1], (144, 144, 144)), "premultiplied 128 at alpha 128, got {:?}", got[1]);
        assert!(near(got[2], (200, 200, 200)), "premultiplied 192 at alpha 192, got {:?}", got[2]);
        // Ambiguous: a uniformly dark straight source has no channel above its alpha,
        // so it is indistinguishable from premultiplied and keeps that reading.
        let got = unsafe { painted(&[0x8040_4040], 1, 1, 0x0020_2020) };
        assert!(near(got[0], (80, 80, 80)), "ambiguous dark pixel, got {:?}", got[0]);
        // Hidden RGB at alpha 0 neither creates evidence nor shows through.
        let got = unsafe { painted(&[0x00FF_0000, 0x8040_4040], 2, 1, 0x0020_2020) };
        assert!(near(got[0], (32, 32, 32)), "alpha 0 hides RGB, got {:?}", got[0]);
        assert!(near(got[1], (80, 80, 80)), "alpha 0 gave no straight evidence, got {:?}", got[1]);
    }

    #[test]
    fn only_mixed_alpha_needs_compositing() {
        assert!(!has_alpha(&[]));
        assert!(!has_alpha(&[0xFF00_0000, 0xFFFF_FFFF]), "all opaque");
        assert!(!has_alpha(&[0x0000_0000, 0x0011_2233]), "all-zero alpha byte is unused RGB");
        assert!(has_alpha(&[0x0000_0000, 0xFF11_2233]), "hard transparency without semi pixels");
        assert!(has_alpha(&[0x8011_2233]), "a single semi-transparent pixel");
    }

    #[test]
    fn opaque_and_alpha_less_bitmaps_keep_their_rgb() {
        // Opaque pictures (JPEG/video thumbnails) and bitmaps whose alpha byte is unused
        // (all zero) must come through unchanged whatever the background is.
        let src = [0xFF10_2030u32, 0xFF40_5060, 0xFF70_8090, 0xFFA0_B0C0];
        let got = unsafe { painted(&src, 4, 1, 0x00FF_FFFF) };
        assert_eq!(got, [(16, 32, 48), (64, 80, 96), (112, 128, 144), (160, 176, 192)]);
        let src = [0x0010_2030u32, 0x0040_5060, 0x0070_8090, 0x00A0_B0C0];
        let got = unsafe { painted(&src, 4, 1, 0x00FF_FFFF) };
        assert_eq!(got, [(16, 32, 48), (64, 80, 96), (112, 128, 144), (160, 176, 192)]);
    }
}
