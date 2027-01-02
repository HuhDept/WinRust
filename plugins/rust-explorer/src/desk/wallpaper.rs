use crate::*;
use super::{DRAG_FROM, work_area};
use super::wallpaper_input::wallpaper_input;
use super::wallpaper_we::{
    destroy_classic_hosts, ensure_classic_hosts, host_hwnd, invalidate_wall, is_classic_window,
    mark_classic_hosts_not_fullscreen, on_progman_poschanging_classic, restack_classic_hosts,
    size_classic_hosts, sync_classic_host_region, wall_hwnd,
};
pub use super::wallpaper_we::{defer_context_menu, defview_proc, workerw_proc};
pub(crate) use super::wallpaper_we::{defview_hwnd, progman_hwnd, set_defview_hwnd, set_progman_hwnd};
use std::cell::Cell;
use windows_sys::Win32::Graphics::Gdi::{HDC, ScreenToClient};
use windows_sys::Win32::UI::WindowsAndMessaging::WINDOWPOS;
use winrust_common::desktop::{DesktopTopology, desktop_topology, sink_shell_app_runtime_below};

thread_local! {
    static WORKERW: Cell<isize> = const { Cell::new(0) };
    static LIST_OFFSET: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    static CHECK_WORK_AREA: Cell<bool> = const { Cell::new(true) };
    static LAST_WORK_AREAS: std::cell::RefCell<Vec<RECT>> = const { std::cell::RefCell::new(Vec::new()) };
    static CONTEXT_MENU_OPEN: Cell<bool> = const { Cell::new(false) };
}

/// Parent window for `SHELLDLL_DefView`: `w_host` on Win10/23H2 (`ClassicWorkerW`), `Progman` on Win11 24H2+ (`Raised`).
pub(crate) unsafe fn defview_parent(progman: HWND) -> HWND {
    match desktop_topology() {
        DesktopTopology::ClassicWorkerW => {
            let host = host_hwnd();
            if !host.is_null() && IsWindow(host) != 0 { host } else { progman }
        }
        DesktopTopology::Raised => progman,
    }
}

pub(crate) unsafe fn ensure_raised_workerw(h: HWND) {
    let ww = WORKERW.get() as HWND;
    if !ww.is_null() && IsWindow(ww) != 0 {
        if !GetWindow(ww, GW_HWNDNEXT).is_null() {
            SetWindowPos(ww, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        return;
    }
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    // Clipped to what the icon surface leaves free; created hidden and shown at HWND_BOTTOM so it never flashes (#3771).
    let ww = CreateWindowExW(
        0, w("WorkerW").as_ptr(), ptr::null(), WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
        0, 0, r.right, r.bottom, h, 0 as _, GetModuleHandleW(ptr::null()), ptr::null(),
    );
    if !ww.is_null() {
        SetWindowPos(ww, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        WORKERW.set(ww as isize);
    }
}

pub(crate) unsafe fn init_hosts(h: HWND) {
    match desktop_topology() {
        DesktopTopology::ClassicWorkerW => ensure_classic_hosts(h),
        DesktopTopology::Raised => { let _ = sink_shell_app_runtime_below(h); }
    }
}

pub(crate) unsafe fn on_desktop_shown(h: HWND) {
    super::shell_hint::mark_desktop_not_fullscreen(h);
    match desktop_topology() {
        DesktopTopology::ClassicWorkerW => {
            mark_classic_hosts_not_fullscreen();
            restack_classic_hosts(h);
            invalidate_wall();
        }
        DesktopTopology::Raised => { let _ = sink_shell_app_runtime_below(h); }
    }
}

pub(crate) unsafe fn on_taskbar_created(h: HWND) {
    super::shell_hint::mark_desktop_not_fullscreen(h);
    if desktop_topology() == DesktopTopology::ClassicWorkerW {
        mark_classic_hosts_not_fullscreen();
    }
}

pub unsafe fn spawn_workerw(h: HWND) {
    match desktop_topology() {
        DesktopTopology::ClassicWorkerW => ensure_classic_hosts(h),
        DesktopTopology::Raised => {
            ensure_raised_workerw(h);
            sink_shell_app_runtime_below(h);
        }
    }
    SetTimer(h, 9, 150, None);
}

pub unsafe fn size_workerw(h: HWND, cw: i32, ch: i32) {
    match desktop_topology() {
        DesktopTopology::ClassicWorkerW => size_classic_hosts(h),
        DesktopTopology::Raised => {
            let ww = WORKERW.get() as HWND;
            if !ww.is_null() && IsWindow(ww) != 0 { MoveWindow(ww, 0, 0, cw, ch, 1); }
        }
    }
}

pub(crate) unsafe fn invalidate_wallpaper_host() {
    match desktop_topology() {
        DesktopTopology::ClassicWorkerW => invalidate_wall(),
        DesktopTopology::Raised => {
            let ww = WORKERW.get() as HWND;
            if !ww.is_null() && IsWindow(ww) != 0 { InvalidateRect(ww, ptr::null(), 1); }
        }
    }
}

pub(crate) unsafe fn destroy_hosts() {
    match desktop_topology() {
        DesktopTopology::ClassicWorkerW => destroy_classic_hosts(),
        DesktopTopology::Raised => { set_progman_hwnd(ptr::null_mut()); set_defview_hwnd(ptr::null_mut()); WORKERW.set(0); }
    }
}

pub(crate) fn is_desktop_hwnd(root: HWND, progman: HWND) -> bool {
    !root.is_null() && (root == progman || is_classic_window(root))
}

/// True when `hwnd` is one of the desktop's own non-editor surface windows (the icon list, `SHELLDLL_DefView`,
/// `Progman`, classic `w_host`/`w_wall`, or the raised child `WorkerW`), excluding child controls such as the
/// F2 inline-rename `EDIT` box.
pub(crate) fn is_desktop_surface_hwnd(hwnd: HWND, list: HWND, desktop: HWND) -> bool {
    if hwnd.is_null() { return false; }
    let ww = WORKERW.get() as HWND;
    hwnd == list || hwnd == defview_hwnd() || (!ww.is_null() && hwnd == ww) || is_desktop_hwnd(hwnd, desktop)
}

pub(crate) unsafe fn on_windowposchanging(h: HWND, wp: *mut WINDOWPOS) {
    let wp = &mut *wp;
    match desktop_topology() {
        DesktopTopology::ClassicWorkerW => on_progman_poschanging_classic(h, wp),
        DesktopTopology::Raised => { wp.hwndInsertAfter = HWND_BOTTOM; wp.flags |= SWP_NOACTIVATE; }
    }
}

pub(crate) unsafe fn on_windowposchanged(h: HWND, wp: *const WINDOWPOS) {
    let flags = (*wp).flags;
    match desktop_topology() {
        DesktopTopology::ClassicWorkerW => {
            if (flags & SWP_NOMOVE) == 0 {
                size_classic_hosts(h);
            } else if (flags & SWP_NOZORDER) == 0 {
                restack_classic_hosts(h);
            }
        }
        DesktopTopology::Raised => {
            if (flags & SWP_NOZORDER) == 0 {
                sink_shell_app_runtime_below(h);
            }
        }
    }
}

/// Pure classifier for whether a fullscreen live wallpaper needs `SHELLDLL_DefView` as a hit-catching
/// surface when desktop icons are hidden: Chromium (`WPEDesktopCEFWindow`) and third-party direct `Progman`
/// hosts (`frame-rust`) consume right-clicks, whereas Wallpaper Engine's native DX11/video renderers forward
/// context menus and require direct mouse hits when icons are hidden (#4706).
pub(super) fn needs_defview_input_surface(direct_progman_child: bool, class_name: &str) -> bool {
    if class_name.eq_ignore_ascii_case("WPEDesktopCEFWindow") { return true; }
    if class_name.eq_ignore_ascii_case("WPEDesktopDX11Window") || class_name.eq_ignore_ascii_case("WPEVideoWallpaper") {
        return false;
    }
    direct_progman_child
}

unsafe fn foreign(child: HWND) -> bool {
    let mut pid = 0;
    GetWindowThreadProcessId(child, &mut pid);
    pid != 0 && pid != std::process::id()
}

unsafe fn scan_live_host(host: HWND, h: HWND, mons: &[RECT], live: &mut bool, cutouts: &mut Vec<RECT>, screens: &mut Vec<RECT>) {
    if host.is_null() || IsWindow(host) == 0 { return; }
    let mut child = GetWindow(host, GW_CHILD);
    while !child.is_null() {
        if IsWindowVisible(child) != 0 && (host != h || foreign(child)) {
            *live = true;
            let mut wr: RECT = std::mem::zeroed();
            if GetWindowRect(child, &mut wr) != 0 && wr.right > wr.left && wr.bottom > wr.top {
                let (mut tl, mut br) = (POINT { x: wr.left, y: wr.top }, POINT { x: wr.right, y: wr.bottom });
                ScreenToClient(h, &mut tl); ScreenToClient(h, &mut br);
                let cr = RECT { left: tl.x, top: tl.y, right: br.x, bottom: br.y };
                if !mons.iter().any(|&m| desk_alpha::covers_monitor(cr, m)) {
                    cutouts.push(cr);
                } else {
                    let mut cls = [0u16; 64];
                    let len = GetClassNameW(child, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
                    let name = String::from_utf16_lossy(&cls[..len]);
                    if needs_defview_input_surface(host == h, &name) { screens.push(cr); }
                }
            }
        }
        child = GetWindow(child, GW_HWNDNEXT);
    }
}

/// Checks for visible live wallpapers and updates live-alpha mode, widget cutouts, and hidden-icon input handling.
pub unsafe fn check_live(h: HWND, list: HWND) {
    let (vx, vy, ..) = virt();
    let mons = super::wall::monitors(vx, vy);
    let (mut live, mut raw_cutouts, mut screens) = (false, vec![], vec![]);
    let (dx, dy) = list_offset();
    match desktop_topology() {
        DesktopTopology::ClassicWorkerW => {
            ensure_classic_hosts(h);
            scan_live_host(wall_hwnd(), h, &mons, &mut live, &mut raw_cutouts, &mut screens);
            let list_hidden = list.is_null() || (GetWindowLongW(list, GWL_STYLE) as u32 & WS_VISIBLE) == 0;
            sync_classic_host_region(list_hidden && screens.is_empty(), if list_hidden { &screens } else { &[] }, &raw_cutouts);
            let mut cutouts = raw_cutouts.clone();
            for r in &mut cutouts { r.left -= dx; r.right -= dx; r.top -= dy; r.bottom -= dy; }
            desk_alpha::set_live(list, true, cutouts);
            wallpaper_input(h, list, &screens, &raw_cutouts);
        }
        DesktopTopology::Raised => {
            sink_shell_app_runtime_below(h);
            let ww = WORKERW.get() as HWND;
            if !ww.is_null() && IsWindow(ww) != 0 {
                if !GetWindow(ww, GW_HWNDNEXT).is_null() {
                    SetWindowPos(ww, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                scan_live_host(ww, h, &mons, &mut live, &mut raw_cutouts, &mut screens);
            }
            scan_live_host(h, h, &mons, &mut live, &mut raw_cutouts, &mut screens);
            let surface = desk_alpha::surface_hwnd(list);
            if live && !surface.is_null() && IsWindowVisible(surface) != 0 && GetParent(surface) == h && GetWindow(h, GW_CHILD) != surface {
                SetWindowPos(surface, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            let mut cutouts = raw_cutouts.clone();
            for r in &mut cutouts { r.left -= dx; r.right -= dx; r.top -= dy; r.bottom -= dy; }
            desk_alpha::set_live(list, live, cutouts);
            wallpaper_input(h, list, &screens, &raw_cutouts);
        }
    }
}

/// The desktop's static picture background. false = none to paint.
pub unsafe fn erase(dc: HDC, _h: HWND) -> bool {
    if desktop_topology() == DesktopTopology::ClassicWorkerW && !wall_hwnd().is_null() { return true; }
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
    let desktop = window_for(list);
    if !is_desktop_surface_hwnd(msg.hwnd, list, desktop) || focus_is_text_input(GetAncestor(msg.hwnd, GA_ROOT)) {
        return false;
    }
    if down && msg.lParam & (1 << 30) == 0 {
        PostMessageW(desktop, wm::WM_DESK_CONTEXTMENU, msg.hwnd as usize, -1);
    }
    true
}

/// The desktop's own context menu. An empty click is not an item click even if a previous selection remains.
pub unsafe fn context_menu(h: HWND, list: HWND, lp: LPARAM) {
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    if CONTEXT_MENU_OPEN.replace(true) { return; }
    struct MenuGuard;
    impl Drop for MenuGuard { fn drop(&mut self) { CONTEXT_MENU_OPEN.set(false); } }
    let _guard = MenuGuard;

    let (row, at) = if lp == -1 {
        let mut row = -1;
        if IsWindowVisible(list) != 0 {
            row = put(list, LVM_GETNEXTITEM, usize::MAX, (LVNI_FOCUSED | LVNI_SELECTED) as isize);
            if row < 0 { row = put(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize); }
        }
        let mut rc = RECT { left: LVIR_LABEL as i32, ..Default::default() };
        let mut at = POINT { x: desk_sides().0 + ui::sc(12), y: desk_top() };
        if row >= 0 && put(list, LVM_GETITEMRECT, row as usize, &mut rc as *mut _ as isize) != 0 {
            if let Some(tile) = desk_alpha::scaled_tile(row) { rc = tile; }
            at = POINT { x: rc.left, y: rc.bottom };
            ClientToScreen(list, &mut at);
        } else { ClientToScreen(h, &mut at); }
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
    } else if let Some(name) = ST.with_borrow(|st| st.rows.get(row as usize).map(|r| r.name.clone())).filter(|n| is_special_row(n)) {
        let path = PathBuf::from(&name);
        let one = std::slice::from_ref(&path);
        let extra: Vec<(u32, &str)> = can_shortcut_to_desktop(one).then_some((MENU_SHORTCUT_DESKTOP, send_to_desktop_label())).into_iter().collect();
        match sh::show(h, one, &extra, Some(at), false) {
            Ok(sh::MenuChoice::Custom(MENU_PROPERTIES)) => properties(&path),
            Ok(sh::MenuChoice::Custom(MENU_SHORTCUT_DESKTOP)) => crate::shortcuts_on_desktop(h, one),
            Ok(sh::MenuChoice::EmptyBin) => recycle::empty_from_menu(h),
            _ => {}
        }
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

pub fn list_offset() -> (i32, i32) { LIST_OFFSET.get() }

fn work_bounds(areas: &[RECT], width: i32, height: i32) -> RECT {
    let mut b = RECT { left: width, top: height, right: 0, bottom: 0 };
    for a in areas {
        b.left = b.left.min(a.left); b.top = b.top.min(a.top);
        b.right = b.right.max(a.right); b.bottom = b.bottom.max(a.bottom);
    }
    if b.left >= b.right || b.top >= b.bottom { RECT { left: 0, top: 0, right: width, bottom: height } } else { b }
}

fn current_areas(vx: i32, vy: i32) -> Vec<RECT> {
    let mut monitors = super::wall::monitors(vx, vy);
    monitors.sort_by_key(|m| (m.left, m.top) != (-vx, -vy));
    monitors.iter().map(|m| work_area(*m, (vx, vy))).collect()
}

fn same_rect(a: RECT, b: RECT) -> bool {
    (a.left, a.top, a.right, a.bottom) == (b.left, b.top, b.right, b.bottom)
}

fn placement_matches(last: &[RECT], now: &[RECT], actual: RECT, width: i32, height: i32) -> bool {
    last.len() == now.len() && last.iter().zip(now).all(|(&a, &b)| same_rect(a, b))
        && same_rect(work_bounds(now, width, height), actual)
}

// Keep the bounding surface (`SHELLDLL_DefView`), icon list, and LVM_SETWORKAREAS in sync.
pub fn place_list(list: HWND) {
    let (vx, vy, width, height) = virt();
    let mut areas = current_areas(vx, vy);
    LAST_WORK_AREAS.with_borrow_mut(|last| last.clone_from(&areas));
    let b = work_bounds(&areas, width, height);
    let (w, h) = (b.right - b.left, b.bottom - b.top);
    LIST_OFFSET.set((b.left, b.top));
    unsafe {
        let surface = desk_alpha::surface_hwnd(list);
        if surface != list {
            MoveWindow(surface, b.left, b.top, w, h, 1);
            MoveWindow(list, 0, 0, w, h, 1);
        } else {
            MoveWindow(list, b.left, b.top, w, h, 1);
        }
    }
    for a in &mut areas { a.left -= b.left; a.right -= b.left; a.top -= b.top; a.bottom -= b.top; }
    if !areas.is_empty() && areas.len() <= 16 { put(list, LVM_SETWORKAREAS, areas.len(), areas.as_ptr() as isize); }
}

pub fn work_area_changed() { CHECK_WORK_AREA.set(true); }

pub fn check_work_area(list: HWND) {
    if list.is_null() || DRAG_FROM.get().is_some() || RENAMING.load(Relaxed)
        || unsafe { (GetWindowLongW(list, GWL_STYLE) as u32 & WS_VISIBLE) == 0 }
    {
        return;
    }
    if !CHECK_WORK_AREA.get() {
        let (vx, vy, width, height) = virt();
        let areas = current_areas(vx, vy);
        let mut r = RECT::default();
        if areas.is_empty() || unsafe { GetWindowRect(list, &mut r) } == 0 { return; }
        let actual = RECT { left: r.left - vx, top: r.top - vy, right: r.right - vx, bottom: r.bottom - vy };
        if LAST_WORK_AREAS.with_borrow(|last| placement_matches(last, &areas, actual, width, height)) { return; }
    }
    CHECK_WORK_AREA.set(false);
    super::place_desk_list(list);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defview_input_surface_skips_native_wpe_scenes_and_keeps_cef_and_third_party_hosts() {
        assert!(needs_defview_input_surface(false, "WPEDesktopCEFWindow"));
        assert!(needs_defview_input_surface(true, "WPEDesktopCEFWindow"));
        assert!(!needs_defview_input_surface(false, "WPEDesktopDX11Window"));
        assert!(!needs_defview_input_surface(true, "WPEDesktopDX11Window"));
        assert!(!needs_defview_input_surface(false, "WPEVideoWallpaper"));
        assert!(!needs_defview_input_surface(true, "WPEVideoWallpaper"));
        assert!(!needs_defview_input_surface(false, "SomeWorkerWChild"));
        assert!(needs_defview_input_surface(true, "FrameRustHost"));
    }

    #[test]
    fn late_bar_resize_recovers_even_if_the_grid_pitch_or_union_is_unchanged() {
        let old = RECT { left: 0, top: 0, right: 1920, bottom: 984 };
        let new = RECT { bottom: 1032, ..old };
        assert!(!placement_matches(&[old], &[new], old, 1920, 1080));
        assert!(!placement_matches(&[new], &[new], old, 1920, 1080));
        assert!(placement_matches(&[new], &[new], new, 1920, 1080));
        let right = RECT { left: 1920, top: 0, right: 4480, bottom: 1440 };
        let union = RECT { left: 0, ..right };
        assert!(!placement_matches(&[old, right], &[new, right], union, 4480, 1440));
        assert!(placement_matches(&[new, right], &[new, right], union, 4480, 1440));
        for moved in [RECT { top: 48, ..new }, RECT { left: 48, ..new }, RECT { right: 1872, ..new }] {
            assert!(!placement_matches(&[new], &[moved], new, 1920, 1080));
            assert!(placement_matches(&[moved], &[moved], moved, 1920, 1080));
        }
    }

    #[test]
    fn reserve_each_monitor_edge_before_native_placement() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let bounds = |v: &[RECT]| {
            let b = work_bounds(v, 4480, 1440);
            (b.left, b.top, b.right, b.bottom)
        };
        for edges in [(0,48,4480,1440), (0,0,4480,1392), (48,0,4480,1440), (0,0,4432,1440)] {
            let (l,t,x,y) = edges;
            assert_eq!(bounds(&[r(l,t,x,y)]), edges);
        }
        assert_eq!(bounds(&[r(0,48,1920,1080), r(1920,48,4480,1440)]), (0,48,4480,1440));
        assert_eq!(bounds(&[r(60,0,1920,1080), r(1920,72,4480,1440)]), (60,0,4480,1440));
        assert_eq!(bounds(&[r(0,0,1920,1080), r(1920,48,4480,1440)]), (0,0,4480,1440));
        assert_eq!(bounds(&[]), (0,0,4480,1440));
        assert_eq!(bounds(&[r(0,0,1920,1080)]), (0,0,1920,1080));
    }

    #[test]
    fn raised_hierarchy_matches_explorer_and_forwards_notify_to_progman() {
        use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
        static NOTIFY_CODE: AtomicU32 = AtomicU32::new(0);
        unsafe extern "system" fn progman_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if m == WM_NOTIFY && lp != 0 {
                NOTIFY_CODE.store((*(lp as *const NMHDR)).code, Relaxed);
                return 7;
            }
            DefWindowProcW(h, m, wp, lp)
        }
        unsafe {
            NOTIFY_CODE.store(0, Relaxed);
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
            let inst = GetModuleHandleW(ptr::null());
            let pm_cls = w("RxRaisedTestProgman");
            let dv_cls = w("SHELLDLL_DefView");
            let ww_cls = w("WorkerW");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(progman_proc), hInstance: inst, lpszClassName: pm_cls.as_ptr(), ..std::mem::zeroed() });
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(defview_proc), hInstance: inst, lpszClassName: dv_cls.as_ptr(), ..std::mem::zeroed() });
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(workerw_proc), hInstance: inst, lpszClassName: ww_cls.as_ptr(), ..std::mem::zeroed() });

            let pm = CreateWindowExW(WS_EX_TOOLWINDOW, pm_cls.as_ptr(), w("Program Manager").as_ptr(), super::super::DESKTOP_STYLE | WS_CLIPSIBLINGS, -32000, -32000, 400, 300, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            set_progman_hwnd(pm);
            let dv = CreateWindowExW(0, dv_cls.as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 20, 400, 280, pm, ptr::null_mut(), inst, ptr::null());
            set_defview_hwnd(dv);
            let lv = CreateWindowExW(0, w("SysListView32").as_ptr(), w("FolderView").as_ptr(), WS_CHILD | WS_VISIBLE | super::super::LIST_VIEW, 0, 0, 400, 280, dv, ptr::null_mut(), inst, ptr::null());
            ensure_raised_workerw(pm);
            let ww = WORKERW.get() as HWND;
            assert!(!pm.is_null() && !dv.is_null() && !lv.is_null() && !ww.is_null());

            // Exact Windows 11 24H2+ discovery chain used by Wallpaper Engine for mouse interaction (#4706).
            assert_eq!(FindWindowExW(pm, ptr::null_mut(), dv_cls.as_ptr(), ptr::null()), dv);
            assert_eq!(FindWindowExW(dv, ptr::null_mut(), w("SysListView32").as_ptr(), w("FolderView").as_ptr()), lv);
            assert_eq!(GetParent(lv), dv);
            assert_eq!(desk_alpha::surface_hwnd(lv), dv);
            assert_eq!(GetWindowLongW(lv, GWL_EXSTYLE) as u32 & WS_EX_LAYERED, 0);
            assert_eq!(GetWindow(dv, GW_HWNDNEXT), ww);

            // WM_NOTIFY sent by SysListView32 to its SHELLDLL_DefView parent forwards synchronously to Progman.
            let nm = NMHDR { hwndFrom: lv, idFrom: 0, code: LVN_ITEMACTIVATE };
            assert_eq!(SendMessageW(dv, WM_NOTIFY, 0, &nm as *const _ as LPARAM), 7);
            assert_eq!(NOTIFY_CODE.load(Relaxed), LVN_ITEMACTIVATE);

            WORKERW.set(0);
            set_defview_hwnd(ptr::null_mut());
            set_progman_hwnd(ptr::null_mut());
            DestroyWindow(pm);
            UnregisterClassW(pm_cls.as_ptr(), inst);
        }
    }

    #[test]
    fn context_key_and_backtick_surface_ignore_inline_rename_edit_child() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_APPS;
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
            let inst = GetModuleHandleW(ptr::null());
            let dv_cls = w("SHELLDLL_DefView");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(defview_proc), hInstance: inst, lpszClassName: dv_cls.as_ptr(), ..std::mem::zeroed() });
            let pm = CreateWindowExW(WS_EX_TOOLWINDOW, w("STATIC").as_ptr(), w("Program Manager").as_ptr(), WS_POPUP, -32000, -32000, 300, 200, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let dv = CreateWindowExW(0, dv_cls.as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE, 0, 0, 300, 200, pm, ptr::null_mut(), inst, ptr::null());
            let lv = CreateWindowExW(0, w("SysListView32").as_ptr(), w("FolderView").as_ptr(), WS_CHILD | WS_VISIBLE, 0, 0, 300, 200, dv, ptr::null_mut(), inst, ptr::null());
            let edit = CreateWindowExW(0, w("EDIT").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE, 0, 0, 120, 24, lv, ptr::null_mut(), inst, ptr::null());
            assert!(!pm.is_null() && !dv.is_null() && !lv.is_null() && !edit.is_null());

            let prev_list = ST.with_borrow_mut(|st| std::mem::replace(&mut st.list, lv));
            set_progman_hwnd(pm);
            set_defview_hwnd(dv);

            assert!(is_desktop_surface_hwnd(lv, lv, pm));
            assert!(is_desktop_surface_hwnd(dv, lv, pm));
            assert!(is_desktop_surface_hwnd(pm, lv, pm));
            assert!(!is_desktop_surface_hwnd(edit, lv, pm), "inline rename EDIT must not match desktop surface (backtick/context_key)");

            let edit_msg = MSG { hwnd: edit, message: WM_KEYDOWN, wParam: VK_APPS as usize, lParam: 0, ..std::mem::zeroed() };
            assert!(!context_key(&edit_msg), "VK_APPS in rename EDIT must stay with the edit control");
            let mut posted = MSG::default();
            assert_eq!(PeekMessageW(&mut posted, pm, wm::WM_DESK_CONTEXTMENU, wm::WM_DESK_CONTEXTMENU, PM_REMOVE), 0);

            let list_msg = MSG { hwnd: lv, message: WM_KEYDOWN, wParam: VK_APPS as usize, lParam: 0, ..std::mem::zeroed() };
            assert!(context_key(&list_msg), "VK_APPS on desktop list must open desktop context menu");
            assert_ne!(PeekMessageW(&mut posted, pm, wm::WM_DESK_CONTEXTMENU, wm::WM_DESK_CONTEXTMENU, PM_REMOVE), 0);
            assert_eq!(posted.wParam, lv as usize);

            ST.with_borrow_mut(|st| st.list = prev_list);
            set_defview_hwnd(ptr::null_mut());
            set_progman_hwnd(ptr::null_mut());
            DestroyWindow(pm);
        }
    }
}
