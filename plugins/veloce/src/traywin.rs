//! The tray: a hidden window of the class "Shell_TrayWnd", kept above Explorer's, so the first one apps find is ours and
//! their Shell_NotifyIcon calls come here (`tray` reads them). Every call is also handed on to Explorer's own tray: it
//! keeps every icon too, so the Windows taskbar has them all after a switch, after veloce ends or crashes, and Windows
//! still shows the apps' notification balloons. The other WM_COPYDATA calls (the appbar calls, veloce's own included)
//! go on to Explorer's; nothing else is handed on (registered messages broadcast to every window would make the
//! sender wait for Explorer twice). Clicks on an icon in the bar are posted to its app as Explorer posts them.
//! The window exists only while the bar has a tray module.
//! The approach and the message layouts are topbar's (plugins/topbar/src/tray.rs).

use crate::renderer::Gpu;
use crate::shell::sys as shell;
use crate::tray::{self, Tray};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// Posted to veloce's host window when the icons the bar shows changed.
pub const WM_APP_TRAY: u32 = WM_APP + 4;
const CLASS: PCWSTR = w!("Shell_TrayWnd");
const TASKBAND: PCWSTR = w!("TaskbandHWND");
/// The longest a call handed on to Explorer may take. The app that made the call waits for it, so keep it short.
const FORWARD_MS: u32 = 500;

/// Our "Shell_TrayWnd" (0: none), so the taskbar code never takes it for Explorer's. Read from any thread.
static OWN: AtomicIsize = AtomicIsize::new(0);
/// When veloce last broadcast "TaskbarCreated" (GetTickCount), so it does not take its own call for an Explorer restart.
static ANNOUNCED: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static TRAY: RefCell<Tray> = RefCell::new(Tray::default());
    /// veloce's host window, told about changes.
    static NOTIFY: Cell<isize> = const { Cell::new(0) };
    /// Picture keys of icons gone or replaced: dropped from the renderer at the next paint.
    static STALE: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    /// Screen rectangles of the shown icons, in `image_keys` order, for apps that ask where their icon is.
    static SLOTS: RefCell<Vec<RECT>> = const { RefCell::new(Vec::new()) };
    /// (window, id, tick) of the last left click, to tell a double click.
    static LAST_CLICK: Cell<(isize, u32, u32)> = const { Cell::new((0, 0, 0)) };
}

/// True while veloce's tray window exists.
pub fn exists() -> bool {
    OWN.load(Ordering::SeqCst) != 0
}

/// True for veloce's own tray window.
pub fn is_own(h: HWND) -> bool {
    let own = OWN.load(Ordering::SeqCst);
    own != 0 && h.0 as isize == own
}

/// Creates the tray window and asks every app to add its icons again (to whichever tray is found first: ours).
pub fn create(veloce_host: HWND) {
    NOTIFY.set(veloce_host.0 as isize);
    // SAFETY: a class and a window of this program; strings are static.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(tray_proc), hInstance: instance.into(), lpszClassName: CLASS, ..Default::default() };
        RegisterClassExW(&wc);
        // Hidden (no WS_VISIBLE) and topmost: FindWindow walks the topmost windows first.
        let Ok(host) = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            CLASS,
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            eprintln!("veloce: tray window not created");
            return;
        };
        OWN.store(host.0 as isize, Ordering::SeqCst);
        // veloce may run elevated (an admin console) while the apps do not: let their icon messages through.
        let _ = ChangeWindowMessageFilterEx(host, WM_COPYDATA, MSGFLT_ALLOW, None);
        keep_in_front(None);
        announce();
    }
}

/// Removes the tray window. Explorer has every icon already (each call was handed on), so nothing is lost.
pub fn destroy() {
    let host = OWN.swap(0, Ordering::SeqCst);
    if host != 0 {
        // SAFETY: our own window, on the thread that made it.
        let _ = unsafe { DestroyWindow(HWND(host as *mut _)) };
    }
    TRAY.with(|t| {
        if let Ok(mut t) = t.try_borrow_mut() {
            for x in t.icons.drain(..) {
                destroy_icon(x.icon);
            }
            t.dropped.clear();
        }
    });
}

/// Tells every app to add its tray icons again: they send them to the first "Shell_TrayWnd", ours.
pub fn announce() {
    // SAFETY: plain value; then a registered message, posted to all top-level windows.
    unsafe {
        ANNOUNCED.store(GetTickCount() as isize, Ordering::SeqCst);
        let msg = RegisterWindowMessageW(w!("TaskbarCreated"));
        let _ = PostMessageW(Some(HWND_BROADCAST), msg, WPARAM(0), LPARAM(0));
    }
}

/// True for a few seconds after `announce`: a "TaskbarCreated" then is our own.
pub fn announced_lately() -> bool {
    let at = ANNOUNCED.load(Ordering::SeqCst);
    // SAFETY: plain value.
    at != 0 && unsafe { GetTickCount() }.wrapping_sub(at as u32) < 3000
}

/// Once a second: ours stays the first "Shell_TrayWnd" (Explorer raises its own now and then), carries the task band of
/// Explorer's (ITaskbarList reads it from the first one), and takes the bar's rectangle (apps that place their menu by
/// the tray window then open it by the bar). Icons of apps that ended without removing them go.
pub fn keep_in_front(bar: Option<RECT>) {
    let host = OWN.load(Ordering::SeqCst);
    if host == 0 {
        return;
    }
    let host = HWND(host as *mut _);
    // SAFETY: our own window and plain lookups.
    unsafe {
        let (x, y, cx, cy, flags) = match bar {
            Some(r) => (r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE),
            None => (0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE),
        };
        let _ = SetWindowPos(host, Some(HWND_TOPMOST), x, y, cx, cy, flags);
        if let Some(explorer) = shell::explorer_tray() {
            let band = GetPropW(explorer, TASKBAND);
            if !band.is_invalid() && GetPropW(host, TASKBAND) != band {
                let _ = SetPropW(host, TASKBAND, Some(band));
            }
        }
    }
    let pruned = TRAY.with(|t| t.try_borrow_mut().is_ok_and(|mut t| {
        // SAFETY: plain query.
        let changed = t.prune(|h| unsafe { IsWindow(Some(HWND(h as *mut _))) }.as_bool());
        drop_icons(&mut t);
        changed
    }));
    if pruned {
        changed();
    }
}

/// The picture keys of the icons the bar shows, in order; 0 for an icon without a picture right now.
pub fn image_keys() -> Vec<u64> {
    TRAY.with(|t| t.try_borrow().map(|t| t.shown().map(|x| x.key).collect()).unwrap_or_default())
}

/// Puts the shown icons' pictures into the renderer's cache (again, after it was made anew) and drops the old ones.
pub fn ensure_images(gpu: &Gpu) {
    STALE.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            for key in s.drain(..) {
                gpu.remove_image(key);
            }
        }
    });
    TRAY.with(|t| {
        let Ok(t) = t.try_borrow() else { return };
        for x in t.shown() {
            if x.icon != 0 && !gpu.has_image(x.key) {
                if let Err(e) = gpu.add_image_from_hicon(x.key, HICON(x.icon as *mut _)) {
                    eprintln!("veloce: tray icon: {e}");
                }
            }
        }
    });
}

/// Where the shown icons are on screen, for Shell_NotifyIconGetRect.
pub fn set_slots(rects: Vec<RECT>) {
    SLOTS.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            *s = rects;
        }
    });
}

/// The tooltip text of shown icon `index` (empty when the app set none).
pub fn tip(index: usize) -> String {
    TRAY.with(|t| t.try_borrow().ok().and_then(|t| t.shown().nth(index).map(|x| x.tip.clone())).unwrap_or_default())
}

/// The pointer came over shown icon `index`: tell its app, as Explorer does.
pub fn hover(index: usize) {
    let Some(icon) = TRAY.with(|t| t.try_borrow().ok().and_then(|t| t.shown().nth(index).cloned())) else { return };
    let mut pt = POINT::default();
    // SAFETY: `pt` outlives the call.
    let _ = unsafe { GetCursorPos(&mut pt) };
    if let Some((wp, lp)) = tray::hover_message(&icon, (pt.x, pt.y)) {
        // SAFETY: posting to the app's own window.
        let _ = unsafe { PostMessageW(Some(HWND(icon.hwnd as *mut _)), icon.callback, WPARAM(wp), LPARAM(lp)) };
    }
}

/// A click on shown icon `index`: the messages Explorer would post to its app, which then opens its window or menu.
pub fn click(index: usize, left: bool) {
    let Some(icon) = TRAY.with(|t| t.try_borrow().ok().and_then(|t| t.shown().nth(index).cloned())) else { return };
    let hwnd = HWND(icon.hwnd as *mut _);
    let mut pt = POINT::default();
    // SAFETY: plain calls; `pt` outlives its call.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        // The app brings its menu or window to the front: it may.
        let _ = AllowSetForegroundWindow(pid);
        let _ = GetCursorPos(&mut pt);
    }
    // SAFETY: plain values.
    let (now, double_ms) = unsafe { (GetTickCount(), GetDoubleClickTime()) };
    let mut double = false;
    if left {
        let (h, uid, t) = LAST_CLICK.get();
        double = h == icon.hwnd && uid == icon.uid && now.wrapping_sub(t) <= double_ms;
        // a third click starts a new pair
        LAST_CLICK.set(if double { (0, 0, 0) } else { (icon.hwnd, icon.uid, now) });
    }
    for (wp, lp) in tray::click_messages(&icon, left, double, (pt.x, pt.y)) {
        // SAFETY: posting to the app's own window.
        let _ = unsafe { PostMessageW(Some(hwnd), icon.callback, WPARAM(wp), LPARAM(lp)) };
    }
}

fn changed() {
    let host = NOTIFY.get();
    if host != 0 {
        // SAFETY: posting to veloce's host window. Posted, not handled here: this may run inside a message sent while
        // the bar's state is borrowed.
        let _ = unsafe { PostMessageW(Some(HWND(host as *mut _)), WM_APP_TRAY, WPARAM(0), LPARAM(0)) };
    }
}

fn destroy_icon(icon: isize) {
    if icon != 0 {
        // SAFETY: our own copy of the icon.
        let _ = unsafe { DestroyIcon(HICON(icon as *mut _)) };
    }
}

fn drop_icons(t: &mut Tray) {
    let dropped: Vec<(isize, u64)> = t.dropped.drain(..).collect();
    STALE.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            s.extend(dropped.iter().map(|d| d.1).filter(|&k| k != 0));
        }
    });
    for (icon, _) in dropped {
        destroy_icon(icon);
    }
}

/// One icon call from an app. True when veloce took it.
fn notify(data: &[u8]) -> bool {
    let Some(m) = tray::parse(data) else { return false };
    let mut took = false;
    let mut shown_changed = false;
    TRAY.with(|t| {
        let Ok(mut t) = t.try_borrow_mut() else { return };
        let known = t.icons.len();
        // SAFETY: the app's icon handle, copied into our own.
        shown_changed = t.apply(&m, |h| unsafe { CopyIcon(HICON(h as *mut _)) }.map_or(0, |c| c.0 as isize));
        took = shown_changed || t.icons.len() != known || t.icons.iter().any(|x| x.hwnd == m.hwnd && x.uid == m.uid);
        drop_icons(&mut t);
    });
    if shown_changed {
        changed();
    }
    took
}

/// Where icon `q` is drawn, packed as Shell_NotifyIconGetRect wants it.
fn icon_rect(q: &tray::RectQuery) -> Option<LRESULT> {
    let index = TRAY.with(|t| {
        t.try_borrow().ok().and_then(|t| {
            t.shown().position(|x| if q.guid != [0; 16] { x.guid == q.guid } else { x.hwnd == q.hwnd && x.uid == q.uid })
        })
    })?;
    let r = SLOTS.with(|s| s.try_borrow().ok().and_then(|s| s.get(index).copied()))?;
    tray::rect_answer(q.op, (r.left, r.top, r.right, r.bottom)).map(LRESULT)
}

/// Hands a message on to Explorer's tray, with a time limit: a hung Explorer must not freeze the bar.
fn forward(msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let explorer = shell::explorer_tray()?;
    let mut result = 0usize;
    // SAFETY: a message for Explorer's window; for WM_COPYDATA Windows copies the data to Explorer again.
    let ok = unsafe { SendMessageTimeoutW(explorer, msg, wp, lp, SMTO_ABORTIFHUNG, FORWARD_MS, Some(&mut result)) };
    if ok.0 == 0 && cfg!(debug_assertions) {
        eprintln!("veloce: tray: Explorer did not answer message {msg:#x} within {FORWARD_MS} ms");
    }
    (ok.0 != 0).then_some(LRESULT(result as isize))
}

extern "system" fn tray_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_COPYDATA && lp.0 != 0 {
        // SAFETY: for WM_COPYDATA, lParam points to this struct, and its data, for the length of the call.
        let (kind, data) = unsafe {
            let c = &*(lp.0 as *const COPYDATASTRUCT);
            let data = if c.lpData.is_null() { &[][..] } else { std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize) };
            (c.dwData, data)
        };
        match kind {
            1 => {
                let took = notify(data);
                // Explorer keeps the icon too (see the module comment); the app hears success if either took it.
                let explorer = forward(msg, wp, lp);
                return if took { LRESULT(1) } else { explorer.unwrap_or(LRESULT(0)) };
            }
            3 => {
                if let Some(r) = tray::parse_rect_query(data).and_then(|q| icon_rect(&q)) {
                    return r;
                }
            }
            _ => {}
        }
        return forward(msg, wp, lp).unwrap_or(LRESULT(0));
    }
    // SAFETY: default handling of a message for our own window.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}
