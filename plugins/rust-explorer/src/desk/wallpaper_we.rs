//! Wallpaper Engine (Windows 10) anchor pair, adopted wallpaper host and the stand-in DefView wndproc;
//! used by `wallpaper.rs`.

use crate::*;
use std::cell::Cell;
use std::sync::OnceLock;
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BLENDFUNCTION, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, GetLayeredWindowAttributes, ULW_ALPHA, UpdateLayeredWindow,
};

thread_local! {
    /// Top-level anchor pair for Wallpaper Engine on Windows 10: a `WorkerW` holding a `SHELLDLL_DefView`
    /// child (`w_host`), immediately followed down the top-level Z order by another tall `WorkerW` (`w_wall`).
    /// WE's Win10 attach callback checks `FindWindowExW(NULL, w_host, "WorkerW")` and rejects any `w_wall`
    /// shorter than 257px, so nothing (e.g. ShellAppRuntime's 37px `WorkerW`s) may sit between them.
    static WPE_HOST: Cell<isize> = const { Cell::new(0) };
    static WPE_WALL: Cell<isize> = const { Cell::new(0) };
    pub(super) static WPE_ADOPTED: Cell<isize> = const { Cell::new(0) }; // the wallpaper host reparented under rs-desktop
    static WPE_PAINTED_RECT: Cell<Option<(i32, i32, i32, i32)>> = const { Cell::new(None) };
    static WPE_REQUESTED: Cell<bool> = const { Cell::new(false) };
    static WPE_REPAIRING: Cell<bool> = const { Cell::new(false) };
    static WPE_TOGGLING_LAYERED: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn request_wpe_anchor() { WPE_REQUESTED.set(true); }

pub(super) fn wpe_anchor_requested() -> bool { WPE_REQUESTED.get() }

pub(super) fn should_ensure_wpe_pair(requested: bool, wpe_at_boot: bool) -> bool {
    requested || wpe_at_boot
}

/// Scans the process list once per desktop session (single snapshot) to catch a Wallpaper Engine instance
/// that started before `rs-desktop`. A Wallpaper Engine launched later sends `0x052C`, which calls `request_wpe_anchor()`.
pub(super) fn wpe_running_at_boot() -> bool {
    static BOOT_FOUND: OnceLock<bool> = OnceLock::new();
    *BOOT_FOUND.get_or_init(|| {
        winrust_common::proc::list().iter().any(|(_, name)| {
            name.eq_ignore_ascii_case("wallpaper32.exe") || name.eq_ignore_ascii_case("wallpaper64.exe")
        })
    })
}

const WS_EX_NOACTIVATE_U: u32 = 0x0800_0000;
const WS_EX_TRANSPARENT_U: u32 = 0x0000_0020;
const WPE_ANCHOR_EX: u32 = WS_EX_TRANSPARENT_U | WS_EX_LAYERED | WS_EX_NOACTIVATE_U;
const MIN_WPE_W: i32 = 64;
const MIN_WPE_H: i32 = 300;

/// Keeps top-level Wallpaper Engine anchors click-through, layered, and non-activating so they never turn into
/// an opaque black sheet or absorb desktop clicks during logon or style churn.
pub(super) fn enforce_wpe_anchor_exstyle(ex: u32) -> u32 {
    ex | WPE_ANCHOR_EX
}

pub(super) fn wpe_toggling_layered() -> bool {
    WPE_TOGGLING_LAYERED.get()
}

pub(super) fn wpe_anchor_missing_exstyle(ex: u32) -> bool {
    ex & WPE_ANCHOR_EX != WPE_ANCHOR_EX
}

/// Immediately restores a top-level anchor's alpha-0 ULW surface after an external style change (`WM_STYLECHANGED`),
/// guarded against re-entrancy from our own `SetWindowLongW` calls inside `paint_wpe_transparent`.
pub(super) unsafe fn repair_wpe_anchor_if_needed(hwnd: HWND) {
    if WPE_REPAIRING.get() || hwnd.is_null() || IsWindow(hwnd) == 0 || !GetParent(hwnd).is_null() {
        return;
    }
    if needs_wpe_transparent(hwnd) {
        WPE_REPAIRING.set(true);
        let _ = paint_wpe_transparent(hwnd);
        WPE_REPAIRING.set(false);
    }
}

/// Give an anchor a ULW surface made of pure alpha-0 pixels (not just LWA_ALPHA constant alpha). WE's attach code and
/// window style churn can clear SetLayeredWindowAttributes flags, which turns a plain layered window into an opaque black
/// sheet; a ULW alpha-0 surface stays invisible unless someone replaces the ULW surface itself.
unsafe fn paint_wpe_transparent(hwnd: HWND) -> bool {
    if hwnd.is_null() || IsWindow(hwnd) == 0 { return false; }
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    let has_lwa = GetLayeredWindowAttributes(hwnd, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) != 0;
    let want_ex = enforce_wpe_anchor_exstyle(ex);
    if has_lwa {
        // Per Win32 docs, UpdateLayeredWindow fails after SetLayeredWindowAttributes until WS_EX_LAYERED is toggled off and back on.
        WPE_TOGGLING_LAYERED.set(true);
        SetWindowLongW(hwnd, GWL_EXSTYLE, (want_ex & !WS_EX_LAYERED) as i32);
        WPE_TOGGLING_LAYERED.set(false);
    }
    if has_lwa || ex != want_ex {
        SetWindowLongW(hwnd, GWL_EXSTYLE, want_ex as i32);
        SetWindowPos(hwnd, ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut r);
    let w = (r.right - r.left).max(MIN_WPE_W);
    let h = (r.bottom - r.top).max(MIN_WPE_H);
    let scr = GetDC(ptr::null_mut());
    let dc = CreateCompatibleDC(scr);
    let mut bits: *mut core::ffi::c_void = ptr::null_mut();
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h; // top-down
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    let mut ok = false;
    if !bmp.is_null() {
        if !bits.is_null() { ptr::write_bytes(bits as *mut u8, 0, (w as usize) * (h as usize) * 4); }
        let old = SelectObject(dc, bmp as _);
        let dst = POINT { x: r.left, y: r.top };
        let sz = windows_sys::Win32::Foundation::SIZE { cx: w, cy: h };
        let src = POINT { x: 0, y: 0 };
        let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        ok = UpdateLayeredWindow(hwnd, scr, &dst, &sz, dc, &src, 0, &bf, ULW_ALPHA) != 0;
        SelectObject(dc, old);
        DeleteObject(bmp as _);
    }
    DeleteDC(dc);
    ReleaseDC(ptr::null_mut(), scr);
    ok
}

/// True when an anchor lost its ULW alpha-0 surface or click-through style (WS_EX_LAYERED / WS_EX_TRANSPARENT /
/// WS_EX_NOACTIVATE cleared, switched to LWA_ALPHA, moved, or resized).
unsafe fn needs_wpe_transparent(hwnd: HWND) -> bool {
    if hwnd.is_null() || IsWindow(hwnd) == 0 { return false; }
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if wpe_anchor_missing_exstyle(ex) { return true; }
    // GetLayeredWindowAttributes succeeds only when SetLayeredWindowAttributes was used instead of ULW.
    if GetLayeredWindowAttributes(hwnd, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) != 0 { return true; }
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut r);
    let cur = (r.left, r.top, (r.right - r.left).max(MIN_WPE_W), (r.bottom - r.top).max(MIN_WPE_H));
    WPE_PAINTED_RECT.get() != Some(cur)
}

/// Anchor pair is WS_VISIBLE (so WE's visibility checks and GetWindowRect pass) yet alpha-0 layered +
/// WS_EX_TRANSPARENT: 100% see-through and click-through on screen until w_wall is folded into rs-desktop.
unsafe fn defer_wpe_pair_bottom(host: HWND, wall: HWND, vx: i32, vy: i32, vw: i32, h: i32, flags: u32) {
    let hdwp = BeginDeferWindowPos(2);
    if !hdwp.is_null() {
        let hdwp = DeferWindowPos(hdwp, host, HWND_BOTTOM, vx, vy, vw, h, flags);
        if !hdwp.is_null() {
            let hdwp = DeferWindowPos(hdwp, wall, HWND_BOTTOM, vx, vy, vw, h, flags);
            if !hdwp.is_null() && EndDeferWindowPos(hdwp) != 0 { return; }
        }
    }
    SetWindowPos(host, HWND_BOTTOM, vx, vy, vw, h, flags);
    SetWindowPos(wall, HWND_BOTTOM, vx, vy, vw, h, flags);
}

unsafe fn place_wpe_pair_bottom(host: HWND, wall: HWND) {
    let (vx, vy, vw, vh) = virt();
    let (w, h) = (vw.max(MIN_WPE_W), vh.max(MIN_WPE_H));
    defer_wpe_pair_bottom(host, wall, vx, vy, vw, h, SWP_NOACTIVATE | SWP_NOREDRAW);
    if paint_wpe_transparent(host) && paint_wpe_transparent(wall) {
        WPE_PAINTED_RECT.set(Some((vx, vy, w, h)));
    } else {
        WPE_PAINTED_RECT.set(None);
    }
    // ULW resets the window rect to psize at dst; re-assert bottom Z order (host then wall -> wall directly below host).
    defer_wpe_pair_bottom(host, wall, vx, vy, vw, h, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOREDRAW);
}

unsafe fn create_wpe_pair() {
    let inst = GetModuleHandleW(ptr::null());
    let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE_U | WS_EX_TRANSPARENT_U | WS_EX_LAYERED;
    let host = CreateWindowExW(ex, w("WorkerW").as_ptr(), w("rs-wpe-host").as_ptr(),
        WS_POPUP | WS_VISIBLE, 0, 0, 64, 64, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
    if host.is_null() { return; }
    let wall = CreateWindowExW(ex, w("WorkerW").as_ptr(), w("rs-wpe-wall").as_ptr(),
        WS_POPUP | WS_VISIBLE, 0, 0, 64, 64, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
    if wall.is_null() { DestroyWindow(host); return; }
    CreateWindowExW(0, w("SHELLDLL_DefView").as_ptr(), ptr::null(), WS_CHILD, 0, 0, 64, 64, host, 0 as _, inst, ptr::null());
    place_wpe_pair_bottom(host, wall);
    WPE_HOST.set(host as isize);
    WPE_WALL.set(wall as isize);
}

/// Once WE's wallpaper lives inside rs-desktop, the top-level rs-wpe-host anchor is an empty stand-in. Keep it hidden so
/// it can never drift above rs-desktop and paint a black sheet over both the wallpaper and the icons.
pub(super) unsafe fn hide_wpe_host() {
    let host = WPE_HOST.get() as HWND;
    if !host.is_null() && IsWindow(host) != 0 && IsWindowVisible(host) != 0 {
        ShowWindow(host, SW_HIDE);
    }
}

pub(super) unsafe fn ensure_wpe_pair() {
    let host = WPE_HOST.get() as HWND;
    let wall = WPE_WALL.get() as HWND;
    if !wall.is_null() && IsWindow(wall) != 0 {
        if !GetParent(wall).is_null() {
            // w_wall was already folded into rs-desktop: never create a second pair over it just because WE briefly
            // hid its child window (e.g. while switching wallpapers). Keep the empty top-level host hidden.
            hide_wpe_host();
            return;
        }
        if !host.is_null() && IsWindow(host) != 0 {
            if GetWindow(host, GW_HWNDNEXT) != wall {
                place_wpe_pair_bottom(host, wall);
                return;
            }
            // Only re-upload the ULW alpha-0 surface if style/LWA/size actually drifted instead of churning DIBs every 2s.
            if needs_wpe_transparent(host) || needs_wpe_transparent(wall) {
                place_wpe_pair_bottom(host, wall);
            }
            return;
        }
        DestroyWindow(wall); // orphaned top-level wall without a valid host
        WPE_WALL.set(0);
    }
    create_wpe_pair();
}

unsafe fn has_wpe_content(wall: HWND) -> bool {
    if wall.is_null() || IsWindow(wall) == 0 { return false; }
    if !GetPropW(wall, w("WallpaperEngineParent").as_ptr()).is_null() { return true; }
    let mut c = GetWindow(wall, GW_CHILD);
    while !c.is_null() {
        if IsWindowVisible(c) != 0 { return true; }
        c = GetWindow(c, GW_HWNDNEXT);
    }
    false
}

/// Once WE has mounted a wallpaper into `w_wall`, move `w_wall` into `rs-desktop` just below the icon
/// list and above the static wallpaper `WorkerW`. `check_live` keeps the icon list ARGB-transparent so
/// the stack is: WE wallpaper (bottom) -> icons -> topbar, never covered by rs-desktop's static picture.
pub(super) unsafe fn adopt_wpe_wall(h: HWND, list: HWND) {
    let wall = WPE_WALL.get() as HWND;
    if wall.is_null() || IsWindow(wall) == 0 || !GetParent(wall).is_null() { return; }
    if !has_wpe_content(wall) { return; }
    if SetParent(wall, h).is_null() { return; }
    let style = GetWindowLongW(wall, GWL_STYLE) as u32;
    SetWindowLongW(wall, GWL_STYLE, ((style | WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS) & !(WS_POPUP | WS_CAPTION)) as i32);
    // make the folded-in wallpaper host opaque again so WE's renderer shows at full strength above the static picture
    let ex = GetWindowLongW(wall, GWL_EXSTYLE) as u32;
    SetWindowLongW(wall, GWL_EXSTYLE, (ex & !(WS_EX_LAYERED | WS_EX_TRANSPARENT_U)) as i32);
    SetWindowPos(wall, ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    WPE_ADOPTED.set(wall as isize);
    hide_wpe_host(); // the top-level anchor host is now an empty stand-in: remove it from the screen entirely
    layout_wpe_wall(h, list);
}

pub(super) unsafe fn layout_wpe_wall(h: HWND, list: HWND) {
    let wall = WPE_ADOPTED.get() as HWND;
    if wall.is_null() || IsWindow(wall) == 0 || GetParent(wall) != h { return; }
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    let (cw, ch) = (r.right, r.bottom);
    if IsWindowVisible(wall) == 0 { ShowWindow(wall, SW_SHOWNOACTIVATE); }
    // directly below the icon list (above the static WorkerW which sits at HWND_BOTTOM)
    let need_z = !list.is_null() && GetWindow(list, GW_HWNDNEXT) != wall;
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(wall, &mut wr);
    let mut tl = POINT { x: wr.left, y: wr.top };
    ScreenToClient(h, &mut tl);
    let need_rect = tl.x != 0 || tl.y != 0 || (wr.right - wr.left) != cw || (wr.bottom - wr.top) != ch;
    if need_z || need_rect {
        let mut flags = SWP_NOACTIVATE | SWP_NOREDRAW;
        if !need_z { flags |= SWP_NOZORDER; }
        if !need_rect { flags |= SWP_NOMOVE | SWP_NOSIZE; }
        SetWindowPos(wall, if need_z { list } else { ptr::null_mut() }, 0, 0, cw, ch, flags);
    }
    // The windows inside are WE's to place, one per monitor: stretching them over the wall offset every monitor but the first.
}

/// WndProc of the stand-in SHELLDLL_DefView child under `rs-desktop`. It exists only to catch mouse input over a live
/// wallpaper when our icon list is hidden, and to be findable by apps that look for a DefView under Progman. Plain
/// DefWindowProc drops WM_CONTEXTMENU (sent to DefView itself, never to Progman), which made right-clicking the desktop
/// over Wallpaper Engine do nothing (#1306). Forward menu requests to the real desktop window so desk::context_menu runs.
pub unsafe extern "system" fn defview_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => return 1,
        WM_SETCURSOR => {
            if (lp & 0xffff) as u32 == HTCLIENT {
                SetCursor(LoadCursorW(ptr::null_mut(), IDC_ARROW));
                return 1;
            }
        }
        WM_CONTEXTMENU => {
            let parent = GetParent(h);
            if !parent.is_null() {
                PostMessageW(parent, WM_CONTEXTMENU, h as WPARAM, lp);
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, wp, lp)
}

#[test]
fn wpe_anchor_is_lazy_until_requested_or_running_at_boot() {
    assert!(!should_ensure_wpe_pair(false, false));
    assert!(should_ensure_wpe_pair(true, false));
    assert!(should_ensure_wpe_pair(false, true));
    assert!(should_ensure_wpe_pair(true, true));
}

#[test]
fn layout_keeps_each_monitors_wallpaper_where_wallpaper_engine_put_it() {
    unsafe {
        let inst = GetModuleHandleW(ptr::null());
        let cls = w("WPETestView");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: inst, lpszClassName: cls.as_ptr(), ..std::mem::zeroed() });
        let make = |style, x, y, cx, cy, parent| CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE_U, cls.as_ptr(), ptr::null(), style | WS_VISIBLE, x, y, cx, cy, parent, ptr::null_mut(), inst, ptr::null());
        // off screen, but visible: the layout looks at visible windows only
        let desktop = make(WS_POPUP, -32000, -32000, 800, 300, ptr::null_mut());
        let wall = make(WS_CHILD, 0, 0, 64, 64, desktop);
        let second = make(WS_CHILD, 400, 50, 200, 100, wall); // the wallpaper of a second monitor
        assert!(!second.is_null());
        WPE_ADOPTED.set(wall as isize);
        layout_wpe_wall(desktop, ptr::null_mut());
        WPE_ADOPTED.set(0);
        let rect = |c| { let mut r: RECT = std::mem::zeroed(); GetWindowRect(c, &mut r); (r.left + 32000, r.top + 32000, r.right - r.left, r.bottom - r.top) };
        let (host, view) = (rect(wall), rect(second));
        DestroyWindow(desktop);
        assert_eq!(host, (0, 0, 800, 300)); // the host still covers the desktop
        assert_eq!(view, (400, 50, 200, 100));
    }
}

#[test]
fn wpe_anchor_enforces_click_through_layered_style_and_recovers_from_lwa() {
    assert!(wpe_anchor_missing_exstyle(0));
    assert!(wpe_anchor_missing_exstyle(WS_EX_LAYERED));
    assert!(wpe_anchor_missing_exstyle(WS_EX_LAYERED | WS_EX_NOACTIVATE_U));
    assert!(!wpe_anchor_missing_exstyle(enforce_wpe_anchor_exstyle(WS_EX_TOOLWINDOW)));
    assert_eq!(enforce_wpe_anchor_exstyle(WS_EX_TOOLWINDOW) & WPE_ANCHOR_EX, WPE_ANCHOR_EX);

    unsafe {
        let inst = GetModuleHandleW(ptr::null());
        let cls = w("WPEAnchorGuardTest");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(super::wallpaper::workerw_proc), hInstance: inst, lpszClassName: cls.as_ptr(), ..std::mem::zeroed() });
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WPE_ANCHOR_EX, cls.as_ptr(), ptr::null(), WS_POPUP,
            -32000, -32000, 128, 300, ptr::null_mut(), ptr::null_mut(), inst, ptr::null(),
        );
        assert!(!hwnd.is_null());
        // Top-level anchor always reports HTTRANSPARENT so it can never swallow clicks.
        assert_eq!(SendMessageW(hwnd, windows_sys::Win32::UI::WindowsAndMessaging::WM_NCHITTEST, 0, 0), windows_sys::Win32::UI::WindowsAndMessaging::HTTRANSPARENT as LRESULT);
        // Attempting to strip WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE is rejected in WM_STYLECHANGING.
        SetWindowLongW(hwnd, GWL_EXSTYLE, WS_EX_TOOLWINDOW as i32);
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        assert!(!wpe_anchor_missing_exstyle(ex), "exstyle was stripped: {ex:#x}");
        // Even if external code switches the anchor to LWA_ALPHA, paint_wpe_transparent toggles WS_EX_LAYERED and restores ULW alpha-0.
        assert_ne!(SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA), 0);
        assert!(paint_wpe_transparent(hwnd), "ULW must succeed after LWA_ALPHA reset");
        assert_eq!(GetLayeredWindowAttributes(hwnd, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()), 0);
        DestroyWindow(hwnd);
        UnregisterClassW(cls.as_ptr(), inst);
    }
}
