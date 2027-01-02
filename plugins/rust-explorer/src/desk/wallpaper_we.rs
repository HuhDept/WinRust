//! Permanent Windows 10 (`ClassicWorkerW`) host pair (`w_host` + `w_wall`), `WorkerW` / `SHELLDLL_DefView`
//! window procedures, and async context-menu handoff; used by `wallpaper.rs`.

use crate::*;
use super::wallpaper_input::wallpaper_region;
use std::cell::{Cell, RefCell};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, CreateRectRgn, DeleteObject, EndPaint, FillRect, PAINTSTRUCT, SetWindowRgn};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ISMEX_REPLIED, ISMEX_SEND, InSendMessageEx, MA_NOACTIVATE, ReplyMessage, WINDOWPOS,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
};
use winrust_common::desktop::{is_window_above, sink_shell_app_runtime_below};

#[derive(Clone, PartialEq, Eq)]
struct HostRgnKey {
    w: i32,
    h: i32,
    passthrough: bool,
    screens: Vec<[i32; 4]>,
    cutouts: Vec<[i32; 4]>,
}

thread_local! {
    static PROGMAN: Cell<isize> = const { Cell::new(0) };
    static DEFVIEW: Cell<isize> = const { Cell::new(0) };
    /// Permanent top-level `WorkerW` holding the sole `SHELLDLL_DefView -> SysListView32("FolderView")` on `ClassicWorkerW`.
    static WPE_HOST: Cell<isize> = const { Cell::new(0) };
    /// Permanent top-level `WorkerW` immediately below `WPE_HOST` on `ClassicWorkerW` (never reparented).
    static WPE_WALL: Cell<isize> = const { Cell::new(0) };
    static RESTACKING: Cell<bool> = const { Cell::new(false) };
    static LAST_HOST_RGN: RefCell<Option<HostRgnKey>> = const { RefCell::new(None) };
}

struct RestackGuard;
impl Drop for RestackGuard {
    fn drop(&mut self) { RESTACKING.set(false); }
}

pub(crate) fn progman_hwnd() -> HWND { PROGMAN.get() as HWND }
pub(crate) fn set_progman_hwnd(h: HWND) { PROGMAN.set(h as isize); }
pub(crate) fn defview_hwnd() -> HWND { DEFVIEW.get() as HWND }
pub(crate) fn set_defview_hwnd(h: HWND) { DEFVIEW.set(h as isize); }
pub(super) fn host_hwnd() -> HWND { WPE_HOST.get() as HWND }
pub(super) fn wall_hwnd() -> HWND { WPE_WALL.get() as HWND }
pub(super) fn is_host_hwnd(h: HWND) -> bool { !h.is_null() && h == WPE_HOST.get() as HWND }
pub(super) fn is_classic_window(h: HWND) -> bool { !h.is_null() && (h == WPE_HOST.get() as HWND || h == WPE_WALL.get() as HWND) }

/// Guarantees Wallpaper Engine's `>= 257px` top-level `WorkerW` height check even on degenerate metrics.
pub(super) fn classic_host_height(vh: i32) -> i32 { vh.max(300) }

/// True when the current window procedure was invoked via a cross-thread/cross-process synchronous `SendMessage`
/// that has not yet been replied to.
pub(super) fn should_reply_send_message(flags: u32) -> bool {
    (flags & ISMEX_SEND) != 0 && (flags & ISMEX_REPLIED) == 0
}

/// Immediately unblocks a cross-process synchronous `SendMessageW(WM_CONTEXTMENU)` sender (such as Wallpaper Engine's
/// `WPEDesktopDX11Window` bubbling right-clicks to `WorkerW`/`Progman`) and posts `WM_DESK_CONTEXTMENU` so the modal
/// desktop menu runs on our own message-loop turn without freezing the wallpaper renderer (#4706).
pub unsafe fn defer_context_menu(target: HWND, wp: WPARAM, lp: LPARAM) {
    if should_reply_send_message(InSendMessageEx(ptr::null_mut())) {
        ReplyMessage(0);
    }
    if !target.is_null() {
        PostMessageW(target, wm::WM_DESK_CONTEXTMENU, wp, lp);
    }
}

unsafe fn create_classic_pair_at(vx: i32, vy: i32, vw: i32, vh: i32) -> Option<(HWND, HWND)> {
    let inst = GetModuleHandleW(ptr::null());
    let vh = classic_host_height(vh);
    let style = WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS;
    let host_ex = WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP;
    let host = CreateWindowExW(host_ex, w("WorkerW").as_ptr(), ptr::null(), style, vx, vy, vw, vh, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
    if host.is_null() { return None; }
    let wall_ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let wall = CreateWindowExW(wall_ex, w("WorkerW").as_ptr(), ptr::null(), style, vx, vy, vw, vh, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
    if wall.is_null() { DestroyWindow(host); return None; }
    super::shell_hint::mark_desktop_non_rude(host);
    super::shell_hint::mark_desktop_non_rude(wall);
    let show_flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW;
    SetWindowPos(host, HWND_BOTTOM, vx, vy, vw, vh, show_flags);
    SetWindowPos(wall, host, vx, vy, vw, vh, show_flags);
    Some((host, wall))
}

unsafe fn sync_rect(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    let mut r: RECT = std::mem::zeroed();
    if GetWindowRect(hwnd, &mut r) == 0 || r.left != x || r.top != y || (r.right - r.left) != w || (r.bottom - r.top) != h {
        SetWindowPos(hwnd, ptr::null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

unsafe fn rebuild_classic_hosts_at(progman: HWND, vx: i32, vy: i32, vw: i32, vh: i32) {
    let (host, wall) = (WPE_HOST.get() as HWND, WPE_WALL.get() as HWND);
    let host_ok = !host.is_null() && IsWindow(host) != 0;
    let wall_ok = !wall.is_null() && IsWindow(wall) != 0;
    let dv = DEFVIEW.get() as HWND;
    // Reparent SHELLDLL_DefView before destroying w_host so SysListView32 survives a partial-pair rebuild.
    if host_ok && !dv.is_null() && IsWindow(dv) != 0 && GetParent(dv) == host {
        SetParent(dv, progman);
    }
    if host_ok { super::shell_hint::clear_desktop_non_rude(host); DestroyWindow(host); }
    if wall_ok { super::shell_hint::clear_desktop_non_rude(wall); DestroyWindow(wall); }
    WPE_HOST.set(0);
    WPE_WALL.set(0);
    LAST_HOST_RGN.with_borrow_mut(|r| *r = None);
    if let Some((h, w_h)) = create_classic_pair_at(vx, vy, vw, vh) {
        WPE_HOST.set(h as isize);
        WPE_WALL.set(w_h as isize);
        let _ = sh::register_drop(h as _, progman as isize);
        let _ = sh::register_drop(w_h as _, progman as isize);
        if !dv.is_null() && IsWindow(dv) != 0 && GetParent(dv) != h { SetParent(dv, h); }
        restack_classic_hosts(progman);
    }
}

pub(super) unsafe fn ensure_classic_hosts(progman: HWND) {
    PROGMAN.set(progman as isize);
    let (host, wall) = (WPE_HOST.get() as HWND, WPE_WALL.get() as HWND);
    let host_ok = !host.is_null() && IsWindow(host) != 0;
    let wall_ok = !wall.is_null() && IsWindow(wall) != 0;
    if !host_ok || !wall_ok {
        let (vx, vy, vw, vh) = virt();
        rebuild_classic_hosts_at(progman, vx, vy, vw, vh);
        return;
    }
    if IsWindowVisible(host) == 0 || IsIconic(host) != 0 { ShowWindow(host, SW_SHOWNOACTIVATE); }
    if IsWindowVisible(wall) == 0 || IsIconic(wall) != 0 { ShowWindow(wall, SW_SHOWNOACTIVATE); }
    let (vx, vy, vw, vh) = virt();
    let vh = classic_host_height(vh);
    sync_rect(host, vx, vy, vw, vh);
    sync_rect(wall, vx, vy, vw, vh);
    if !classic_stack_intact(progman) {
        restack_classic_hosts(progman);
    } else {
        sink_shell_app_runtime_below(progman);
    }
}

pub(super) unsafe fn mark_classic_hosts_not_fullscreen() {
    for h in [WPE_HOST.get() as HWND, WPE_WALL.get() as HWND] {
        if !h.is_null() && IsWindow(h) != 0 { super::shell_hint::mark_desktop_not_fullscreen(h); }
    }
}

pub(super) unsafe fn size_classic_hosts(progman: HWND) {
    let (host, wall) = (WPE_HOST.get() as HWND, WPE_WALL.get() as HWND);
    if host.is_null() || IsWindow(host) == 0 || wall.is_null() || IsWindow(wall) == 0 {
        ensure_classic_hosts(progman);
        return;
    }
    let (vx, vy, vw, vh) = virt();
    let vh = classic_host_height(vh);
    sync_rect(host, vx, vy, vw, vh);
    sync_rect(wall, vx, vy, vw, vh);
    restack_classic_hosts(progman);
}

fn is_ignored_zorder_class(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

unsafe fn has_visible_app_below(start: HWND) -> bool {
    let mut cur = GetWindow(start, GW_HWNDNEXT);
    for _ in 0..4096 {
        if cur.is_null() { break; }
        if IsWindowVisible(cur) != 0 {
            let mut cloaked = 0u32;
            let is_cloaked = DwmGetWindowAttribute(cur, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as _, size_of::<u32>() as u32) == 0 && cloaked != 0;
            if !is_cloaked {
                let mut cls = [0u16; 32];
                let n = GetClassNameW(cur, cls.as_mut_ptr(), cls.len() as i32) as usize;
                let name = String::from_utf16_lossy(&cls[..n]);
                if !is_ignored_zorder_class(&name) { return true; }
            }
        }
        cur = GetWindow(cur, GW_HWNDNEXT);
    }
    false
}

unsafe fn classic_stack_intact(progman: HWND) -> bool {
    let (host, wall) = (WPE_HOST.get() as HWND, WPE_WALL.get() as HWND);
    !progman.is_null() && IsWindow(progman) != 0
        && !host.is_null() && IsWindow(host) != 0
        && !wall.is_null() && IsWindow(wall) != 0
        && FindWindowExW(ptr::null_mut(), host, w("WorkerW").as_ptr(), ptr::null()) == wall
        && is_window_above(wall, progman)
        && !has_visible_app_below(host)
}

/// Maintains the exact Windows 10 Explorer desktop Z-order at the bottom: `w_host -> w_wall -> Progman`,
/// with any `ShellAppRuntime.exe` `Progman` pushed below ours. Uses `SWP_NOOWNERZORDER` so hidden owned
/// IME windows attached to `Progman` are not dragged between `w_wall` and `Progman`.
pub(super) unsafe fn restack_classic_hosts(progman: HWND) {
    if RESTACKING.replace(true) { return; }
    let _guard = RestackGuard;
    let (host, wall) = (WPE_HOST.get() as HWND, WPE_WALL.get() as HWND);
    if progman.is_null() || IsWindow(progman) == 0 || host.is_null() || IsWindow(host) == 0 || wall.is_null() || IsWindow(wall) == 0 {
        return;
    }
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    if has_visible_app_below(host) {
        SetWindowPos(host, HWND_BOTTOM, 0, 0, 0, 0, flags);
    }
    if GetWindow(host, GW_HWNDNEXT) != wall {
        SetWindowPos(wall, host, 0, 0, 0, 0, flags);
    }
    if !is_window_above(wall, progman) {
        SetWindowPos(progman, wall, 0, 0, 0, 0, flags);
    }
    sink_shell_app_runtime_below(progman);
}

pub(super) unsafe fn on_progman_poschanging_classic(progman: HWND, wp: &mut WINDOWPOS) {
    wp.flags |= SWP_NOACTIVATE;
    if RESTACKING.get() || (wp.flags & SWP_NOZORDER) != 0 { return; }
    if classic_stack_intact(progman) {
        wp.flags |= SWP_NOZORDER;
    } else {
        let wall = WPE_WALL.get() as HWND;
        wp.hwndInsertAfter = if !wall.is_null() && IsWindow(wall) != 0 && !has_visible_app_below(wall) { wall } else { HWND_BOTTOM };
        wp.flags |= SWP_NOOWNERZORDER;
    }
}

pub(super) unsafe fn on_worker_poschanging(h: HWND, wp: &mut WINDOWPOS) -> bool {
    let (host, wall) = (WPE_HOST.get() as HWND, WPE_WALL.get() as HWND);
    if h != host && h != wall { return false; }
    if h == wall { wp.flags |= SWP_NOACTIVATE; }
    if !RESTACKING.get() && (wp.flags & SWP_NOZORDER) == 0 {
        let progman = PROGMAN.get() as HWND;
        if h == host {
            if classic_stack_intact(progman) {
                wp.flags |= SWP_NOZORDER;
            } else {
                wp.hwndInsertAfter = HWND_BOTTOM;
                wp.flags |= SWP_NOOWNERZORDER;
            }
        } else if !host.is_null() && IsWindow(host) != 0 {
            wp.hwndInsertAfter = host;
            wp.flags |= SWP_NOOWNERZORDER;
        } else {
            wp.hwndInsertAfter = HWND_BOTTOM;
            wp.flags |= SWP_NOOWNERZORDER;
        }
    }
    true
}

/// Keeps `w_host`'s cross-process hit-test region in sync: empty when icons are hidden over a DX11/video wallpaper,
/// `screens \ cutouts` when icons are hidden over a CEF web wallpaper, `full \ cutouts` for interactive widgets,
/// or unrestricted when icons are visible with no widgets. Never hides `w_host` or alters `GetWindowRect`.
pub(super) unsafe fn sync_classic_host_region(passthrough: bool, screens: &[RECT], cutouts: &[RECT]) {
    let host = WPE_HOST.get() as HWND;
    if host.is_null() || IsWindow(host) == 0 { return; }
    let mut rc = RECT::default();
    GetClientRect(host, &mut rc);
    let rk = |r: &RECT| [r.left, r.top, r.right, r.bottom];
    let key = HostRgnKey {
        w: rc.right, h: rc.bottom, passthrough,
        screens: screens.iter().map(rk).collect(),
        cutouts: cutouts.iter().map(rk).collect(),
    };
    if LAST_HOST_RGN.with_borrow(|last| last.as_ref() == Some(&key)) { return; }
    if passthrough {
        let empty = CreateRectRgn(0, 0, 0, 0);
        if empty.is_null() { return; }
        if SetWindowRgn(host, empty, 1) == 0 { DeleteObject(empty); return; }
    } else if !screens.is_empty() {
        let rgn = wallpaper_region(screens, cutouts);
        if rgn.is_null() { return; }
        if SetWindowRgn(host, rgn, 1) == 0 { DeleteObject(rgn); return; }
    } else if !cutouts.is_empty() {
        let rgn = wallpaper_region(&[rc], cutouts);
        if rgn.is_null() { return; }
        if SetWindowRgn(host, rgn, 1) == 0 { DeleteObject(rgn); return; }
    } else {
        SetWindowRgn(host, ptr::null_mut(), 1);
    }
    LAST_HOST_RGN.with_borrow_mut(|last| *last = Some(key));
}

pub(super) unsafe fn invalidate_wall() {
    let wall = WPE_WALL.get() as HWND;
    if !wall.is_null() && IsWindow(wall) != 0 { InvalidateRect(wall, ptr::null(), 1); }
}

pub(super) unsafe fn destroy_classic_hosts() {
    for cell in [&WPE_HOST, &WPE_WALL] {
        let h = cell.replace(0) as HWND;
        if !h.is_null() && IsWindow(h) != 0 {
            super::shell_hint::clear_desktop_non_rude(h);
            DestroyWindow(h);
        }
    }
    PROGMAN.set(0);
    DEFVIEW.set(0);
    LAST_HOST_RGN.with_borrow_mut(|r| *r = None);
}

unsafe fn desktop_target(h: HWND) -> HWND {
    let pm = PROGMAN.get() as HWND;
    if !pm.is_null() { pm } else { GetParent(h) }
}

fn workerw_child_uses_noactivate(class_name: &str) -> bool {
    class_name.eq_ignore_ascii_case("WPEDesktopDX11Window")
        || class_name.eq_ignore_ascii_case("WPEVideoWallpaper")
}

unsafe fn workerw_needs_noactivate(h: HWND) -> bool {
    if h == wall_hwnd() { return true; }
    let mut child = GetWindow(h, GW_CHILD);
    for _ in 0..256 {
        if child.is_null() { break; }
        if IsWindowVisible(child) != 0 {
            let mut cls = [0u16; 64];
            let n = GetClassNameW(child, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
            if workerw_child_uses_noactivate(&String::from_utf16_lossy(&cls[..n])) {
                return true;
            }
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    false
}

unsafe fn restore_desktop_list_focus() {
    let list = ST.with_borrow(|st| st.list);
    if !list.is_null() && (GetWindowLongW(list, GWL_STYLE) as u32 & WS_VISIBLE) != 0 {
        edits::restore_focus();
    }
}

/// `WorkerW` paints the static wallpaper (clipped by `WS_CLIPCHILDREN` around live wallpaper children); `w_host`
/// never paints, forwards `WM_NOTIFY`/`WM_COMMAND` to `Progman`, and every `WM_CONTEXTMENU` replies immediately.
pub unsafe extern "system" fn workerw_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let host_like = is_host_hwnd(h) || (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP) != 0;
    match m {
        WM_SETCURSOR if (lp & 0xffff) as u32 == HTCLIENT => {
            SetCursor(LoadCursorW(ptr::null_mut(), IDC_ARROW));
            return 1;
        }
        WM_SIZE if is_classic_window(h) && wp == SIZE_MINIMIZED as usize => {
            ShowWindow(h, SW_SHOWNOACTIVATE);
            return 0;
        }
        WM_SETFOCUS if host_like => {
            restore_desktop_list_focus();
            return 0;
        }
        WM_WINDOWPOSCHANGING if lp != 0 && on_worker_poschanging(h, &mut *(lp as *mut WINDOWPOS)) => return 0,
        WM_WINDOWPOSCHANGED if lp != 0 && is_classic_window(h) && ((*(lp as *const WINDOWPOS)).flags & SWP_NOZORDER) == 0 => {
            restack_classic_hosts(PROGMAN.get() as HWND);
        }
        WM_MOUSEACTIVATE if !host_like && workerw_needs_noactivate(h) => return MA_NOACTIVATE as LRESULT,
        WM_CONTEXTMENU => {
            defer_context_menu(desktop_target(h), wp, lp);
            return 0;
        }
        WM_NOTIFY | WM_COMMAND if host_like => {
            let pm = PROGMAN.get() as HWND;
            if !pm.is_null() { return SendMessageW(pm, m, wp, lp); }
        }
        WM_CLOSE if host_like => { power::ask(); return 0; }
        WM_ERASEBKGND => {
            if host_like { return 1; }
            let (bmp, cw, ch) = WALL.get();
            if bmp != 0 { wall::paint(wp as _, bmp, cw, ch); }
            else { let mut r: RECT = std::mem::zeroed(); GetClientRect(h, &mut r); FillRect(wp as _, &r, windows_sys::Win32::Graphics::Gdi::GetSysColorBrush(1) as _); }
            return 1;
        }
        WM_PAINT if host_like => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            BeginPaint(h, &mut ps);
            EndPaint(h, &ps);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, wp, lp)
}

/// WndProc of `SHELLDLL_DefView`: hosts `SysListView32("FolderView")`, forwards `WM_NOTIFY`/`WM_COMMAND`
/// synchronously on the same UI thread to `Progman`, and defers `WM_CONTEXTMENU` asynchronously (#1306, #4706).
pub unsafe extern "system" fn defview_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            BeginPaint(h, &mut ps);
            EndPaint(h, &ps);
            return 0;
        }
        WM_SETFOCUS => {
            restore_desktop_list_focus();
            return 0;
        }
        WM_SETCURSOR if (lp & 0xffff) as u32 == HTCLIENT => {
            SetCursor(LoadCursorW(ptr::null_mut(), IDC_ARROW));
            return 1;
        }
        WM_NOTIFY | WM_COMMAND => {
            let target = desktop_target(h);
            if !target.is_null() { return SendMessageW(target, m, wp, lp); }
            return 0;
        }
        WM_CONTEXTMENU => {
            defer_context_menu(desktop_target(h), wp, lp);
            return 0;
        }
        WM_CLOSE => { power::ask(); return 0; }
        _ => {}
    }
    DefWindowProcW(h, m, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}, mpsc};
    use std::time::{Duration, Instant};

    #[test]
    fn ignored_zorder_and_noactivate_classifiers() {
        assert!(is_ignored_zorder_class("Progman"));
        assert!(is_ignored_zorder_class("WorkerW"));
        assert!(is_ignored_zorder_class("Shell_TrayWnd"));
        assert!(is_ignored_zorder_class("Shell_SecondaryTrayWnd"));
        assert!(!is_ignored_zorder_class("Notepad"));

        assert!(workerw_child_uses_noactivate("WPEDesktopDX11Window"));
        assert!(workerw_child_uses_noactivate("WPEVideoWallpaper"));
        assert!(!workerw_child_uses_noactivate("WPEDesktopCEFWindow"));
        assert!(!workerw_child_uses_noactivate("ViewBarSpotifyFundo"));
    }

    #[test]
    fn classic_host_height_enforces_wpe_minimum() {
        assert_eq!(classic_host_height(0), 300);
        assert_eq!(classic_host_height(-10), 300);
        assert_eq!(classic_host_height(256), 300);
        assert_eq!(classic_host_height(257), 300);
        assert_eq!(classic_host_height(1080), 1080);
    }

    #[test]
    fn reply_decision_only_replies_to_unreplied_sync_sends() {
        assert!(!should_reply_send_message(0));
        assert!(should_reply_send_message(ISMEX_SEND));
        assert!(!should_reply_send_message(ISMEX_SEND | ISMEX_REPLIED));
        assert!(!should_reply_send_message(ISMEX_REPLIED));
    }

    #[test]
    fn classic_pair_keeps_defview_listview_hierarchy_and_wall_after_host() {
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
            let inst = GetModuleHandleW(ptr::null());
            let ww_cls = w("WorkerW");
            let dv_cls = w("SHELLDLL_DefView");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(workerw_proc), hInstance: inst, lpszClassName: ww_cls.as_ptr(), ..std::mem::zeroed() });
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(defview_proc), hInstance: inst, lpszClassName: dv_cls.as_ptr(), ..std::mem::zeroed() });
            let pm = CreateWindowExW(WS_EX_TOOLWINDOW, w("STATIC").as_ptr(), w("Program Manager").as_ptr(), WS_POPUP, -32000, -32000, 320, 320, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let (host, wall) = create_classic_pair_at(-32000, -32000, 320, 100).expect("classic pair");
            let dv = CreateWindowExW(0, dv_cls.as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 320, 300, host, ptr::null_mut(), inst, ptr::null());
            let lv = CreateWindowExW(0, w("SysListView32").as_ptr(), w("FolderView").as_ptr(), WS_CHILD | WS_VISIBLE, 0, 0, 320, 300, dv, ptr::null_mut(), inst, ptr::null());
            PROGMAN.set(pm as isize);
            DEFVIEW.set(dv as isize);
            WPE_HOST.set(host as isize);
            WPE_WALL.set(wall as isize);
            restack_classic_hosts(pm);

            let mut wr = RECT::default();
            assert_ne!(GetWindowRect(wall, &mut wr), 0);
            assert!(wr.bottom - wr.top >= 300, "w_wall must stay >= 300px tall");
            assert_eq!(FindWindowExW(host, ptr::null_mut(), dv_cls.as_ptr(), ptr::null()), dv);
            assert_eq!(FindWindowExW(dv, ptr::null_mut(), w("SysListView32").as_ptr(), w("FolderView").as_ptr()), lv);
            assert_eq!(FindWindowExW(ptr::null_mut(), host, ww_cls.as_ptr(), ptr::null()), wall);
            assert!(is_window_above(host, wall), "w_host must sit above w_wall");
            assert!(is_window_above(wall, pm), "w_wall must sit above Progman");
            assert!(classic_stack_intact(pm), "restacked classic stack must report intact without Z-order churn");
            // w_wall returns MA_NOACTIVATE so clicks on WPEDesktopDX11Window never bounce activation,
            // whereas an empty Raised child WorkerW keeps normal activation for desktop keyboard focus.
            assert_eq!(SendMessageW(wall, WM_MOUSEACTIVATE, 0, 0), MA_NOACTIVATE as LRESULT);
            let empty_child = CreateWindowExW(0, ww_cls.as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE, 0, 0, 100, 100, pm, ptr::null_mut(), inst, ptr::null());
            assert!(!empty_child.is_null());
            assert_ne!(SendMessageW(empty_child, WM_MOUSEACTIVATE, 0, 0), MA_NOACTIVATE as LRESULT);
            DestroyWindow(empty_child);

            destroy_classic_hosts();
            DestroyWindow(pm);
        }
    }

    #[test]
    fn rebuilding_classic_hosts_after_wall_loss_preserves_defview_and_listview() {
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
            let inst = GetModuleHandleW(ptr::null());
            let ww_cls = w("WorkerW");
            let dv_cls = w("SHELLDLL_DefView");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(workerw_proc), hInstance: inst, lpszClassName: ww_cls.as_ptr(), ..std::mem::zeroed() });
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(defview_proc), hInstance: inst, lpszClassName: dv_cls.as_ptr(), ..std::mem::zeroed() });
            let pm = CreateWindowExW(WS_EX_TOOLWINDOW, w("STATIC").as_ptr(), w("Program Manager").as_ptr(), WS_POPUP, -32000, -32000, 320, 320, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let (old_host, old_wall) = create_classic_pair_at(-32000, -32000, 320, 300).expect("classic pair");
            let dv = CreateWindowExW(0, dv_cls.as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE, 0, 0, 320, 300, old_host, ptr::null_mut(), inst, ptr::null());
            let lv = CreateWindowExW(0, w("SysListView32").as_ptr(), w("FolderView").as_ptr(), WS_CHILD | WS_VISIBLE, 0, 0, 320, 300, dv, ptr::null_mut(), inst, ptr::null());
            PROGMAN.set(pm as isize);
            DEFVIEW.set(dv as isize);
            WPE_HOST.set(old_host as isize);
            WPE_WALL.set(old_wall as isize);

            // Simulate w_wall dying externally while w_host (holding SHELLDLL_DefView -> SysListView32) is still alive.
            DestroyWindow(old_wall);
            rebuild_classic_hosts_at(pm, -32000, -32000, 320, 300);

            let new_host = host_hwnd();
            let new_wall = wall_hwnd();
            assert!(!new_host.is_null() && new_host != old_host && IsWindow(new_host) != 0);
            assert!(!new_wall.is_null() && IsWindow(new_wall) != 0);
            assert_ne!(IsWindow(dv), 0, "SHELLDLL_DefView must survive w_host rebuild");
            assert_ne!(IsWindow(lv), 0, "SysListView32 must survive w_host rebuild");
            assert_eq!(GetParent(dv), new_host);
            assert_eq!(GetParent(lv), dv);

            destroy_classic_hosts();
            DestroyWindow(pm);
        }
    }

    #[test]
    fn cross_thread_sendmessage_contextmenu_returns_before_deferred_dispatch() {
        unsafe extern "system" fn progman_test_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if m == WM_CONTEXTMENU {
                defer_context_menu(h, wp, lp);
                return 0;
            }
            DefWindowProcW(h, m, wp, lp)
        }
        unsafe {
            let inst = GetModuleHandleW(ptr::null());
            let pm_cls = w("RxCtxTestProgman");
            let ww_cls = w("RxCtxTestWorkerW");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(progman_test_proc), hInstance: inst, lpszClassName: pm_cls.as_ptr(), ..std::mem::zeroed() });
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(workerw_proc), hInstance: inst, lpszClassName: ww_cls.as_ptr(), ..std::mem::zeroed() });
            let pm = CreateWindowExW(WS_EX_TOOLWINDOW, pm_cls.as_ptr(), w("Program Manager").as_ptr(), WS_POPUP, -32000, -32000, 200, 200, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let ww = CreateWindowExW(0, ww_cls.as_ptr(), ptr::null(), WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 200, 200, pm, ptr::null_mut(), inst, ptr::null());
            assert!(!pm.is_null() && !ww.is_null());
            PROGMAN.set(pm as isize);

            // Simulate wallpaper64.exe sending synchronous WM_CONTEXTMENU with wp = WPEDesktopDX11Window (!= ww).
            let fake_wpe: usize = 0x1234_5678;
            let lp: LPARAM = (120 << 16) | 80;
            let returned = Arc::new(AtomicBool::new(false));
            let ret_bg = Arc::clone(&returned);
            let (tx, rx) = mpsc::channel();
            let ww_raw = ww as usize;
            let sender = std::thread::spawn(move || {
                let start = Instant::now();
                let res = SendMessageW(ww_raw as HWND, WM_CONTEXTMENU, fake_wpe, lp);
                ret_bg.store(true, Relaxed);
                let _ = tx.send((res, start.elapsed()));
            });

            // Only service incoming SendMessages (PM_NOREMOVE | PM_QS_SENDMESSAGE) — do NOT dispatch posted WM_DESK_CONTEXTMENU yet!
            let deadline = Instant::now() + Duration::from_secs(2);
            while !returned.load(Relaxed) && Instant::now() < deadline {
                let mut msg = MSG::default();
                PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
                std::thread::sleep(Duration::from_millis(2));
            }
            let (res, elapsed) = rx.recv_timeout(Duration::from_secs(1)).expect("SendMessageW must unblock via ReplyMessage");
            sender.join().unwrap();
            assert_eq!(res, 0);
            assert!(elapsed < Duration::from_millis(500), "SendMessageW stalled for {elapsed:?}");

            // Now confirm WM_DESK_CONTEXTMENU is queued asynchronously on Progman with original wp/lp intact.
            let mut posted = MSG::default();
            assert_ne!(PeekMessageW(&mut posted, pm, wm::WM_DESK_CONTEXTMENU, wm::WM_DESK_CONTEXTMENU, PM_REMOVE), 0);
            assert_eq!(posted.wParam, fake_wpe);
            assert_eq!(posted.lParam, lp);

            PROGMAN.set(0);
            DestroyWindow(pm);
            UnregisterClassW(ww_cls.as_ptr(), inst);
            UnregisterClassW(pm_cls.as_ptr(), inst);
        }
    }
}
