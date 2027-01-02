use super::*;
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND};

// ---------- showing ----------

/// Called once the desktop window exists: shows the saved fences (and reads their file the first time).
pub(crate) fn load_and_show(h: HWND) {
    // the background opacity choice is read once, here, so no paint ever touches its file
    let _ = fence_opacity_setting();
    load();
    refresh_folder_sheets(); // a mirror sheet's items are a runtime cache of its saved folder; fill it before painting
    prune_missing_item_members();
    show_missing(h);
}

/// Makes the windows of the fences that have none.
fn show_missing(h: HWND) {
    let idxs: Vec<usize> = FENCES.lock().map(|f| (0..f.len()).filter(|&i| unsafe { IsWindow(f[i].hwnd.get() as HWND) } == 0).collect()).unwrap_or_default();
    for i in idxs { show(h, i); }
}

/// Reads the saved fences once, behind those made meanwhile. False = nothing new: they are read already, or cannot be now.
fn load() -> bool {
    if LOADED.load(Relaxed) { return false; }
    let Some(text) = saved_text(&file()) else { return false };
    if let Ok(mut f) = FENCES.lock() { f.extend(load_text(&text)); }
    LOADED.store(true, Relaxed);
    save(); // normalize: a fresh install writes an empty file, so a later first save has something to grow from
    true
}

/// The initial position is a virtual-screen point: the menu passes screen coordinates and `show` creates an owned popup.
fn new_fence(n: usize, at: Option<Option<POINT>>) -> Fence {
    let pt = at.flatten().unwrap_or(POINT { x: sc(160), y: sc(120) });
    let (fw, fh) = (sc(320), sc(260));
    let title = tr!("rust_explorer.fence").to_string();
    Fence { sheets: vec![Sheet::new(&format!("{title} {}", n + 1))], active: 0, x: pt.x, y: pt.y, w: fw, h: fh, locked: false, hwnd: std::cell::Cell::new(0), sel: std::cell::RefCell::new(Selection::default()) }
}

/// The background menu's "New fence": an empty items sheet near the pointer.
pub(crate) fn create(h: HWND, at: Option<Option<POINT>>) {
    let n = FENCES.lock().map(|f| f.len()).unwrap_or(0);
    let fence = new_fence(n, at);
    if let Ok(mut f) = FENCES.lock() { f.push(fence); }
    let i = FENCES.lock().map(|f| f.len() - 1).unwrap_or(0);
    show(h, i);
    save();
}

/// Where the window of a fence opens: at its own place, or at the same spot of the nearest monitor when no monitor shows its
/// title bar (it was unplugged). Only the window goes there: the saved place comes back with the monitor.
fn shown_at(x: i32, y: i32, fw: i32, fh: i32) -> (i32, i32) {
    let title = RECT { left: x, top: y, right: x.saturating_add(fw), bottom: y.saturating_add(title_h()) };
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..unsafe { std::mem::zeroed() } };
    let gone = unsafe { MonitorFromRect(&title, MONITOR_DEFAULTTONULL).is_null() && GetMonitorInfoW(MonitorFromRect(&title, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 };
    if !gone { return (x, y); }
    let RECT { left, top, right, bottom } = mi.rcWork;
    // not just the nearest edge: fences that stood side by side would all land on top of each other
    let (x, y) = (left + x.saturating_sub(left).rem_euclid(right - left), top + y.saturating_sub(top).rem_euclid(bottom - top));
    detached_position(x, y, fw, fh, left, top, right, bottom)
}

pub(crate) fn show(h: HWND, i: usize) {
    register_class();
    let (fx, fy, fw, fh, title) = FENCES.lock().map(|f| {
        let f = &f[i];
        (f.x, f.y, f.w, f.h, format!("icon group {i}"))
    }).unwrap_or((0, 0, 0, 0, String::new()));
    let (fx, fy) = shown_at(fx, fy, fw, fh);
    let inst = unsafe { GetModuleHandleW(ptr::null()) };
    // an owned popup, not a child: the owner contract keeps the fence above the desktop (whose own reloads raise the
    // full-screen icon list and would fight a sibling) and below every normal application window, like Fences does.
    // Layered: the body's alpha is the fence background opacity (its own choice, or the bar's while following it).
    // Activatable: the inline rename box needs the keyboard,
    // and a WS_EX_NOACTIVATE host loses the focus the moment the box takes it.
    let hwnd = unsafe {
        CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW, w("WinRustFence").as_ptr(), w(&title).as_ptr(), WS_POPUP | WS_VISIBLE,
            fx, fy, fw, fh, h, ptr::null_mut(), inst, ptr::null())
    };
    if !hwnd.is_null() {
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, i as isize) };
        lower_fence(hwnd);
        register_drop(hwnd as isize);
        if let Ok(f) = FENCES.lock() && let Some(f) = f.get(i) { f.hwnd.set(hwnd as isize); }
        apply_opacity(hwnd, false);
    }
}

/// Cache the last painted inputs per window. Reapplying blur every two seconds can
/// flash a layered window even when the bitmap and the glass mode are unchanged.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    opacity: u8,
    glass: bool,
    palette: [u32; 4],
}

thread_local! {
    static LOOKS: std::cell::RefCell<std::collections::HashMap<isize, Look>> = std::cell::RefCell::default();
}

pub(crate) fn forget_look(h: HWND) {
    LOOKS.with_borrow_mut(|looks| { looks.remove(&(h as isize)); });
}

fn apply_opacity(hwnd: HWND, force_paint: bool) {
    let (setting, bar) = (fence_opacity_setting(), style::bar_opacity());
    let p = style::pal();
    let look = Look {
        opacity: effective_fence_opacity_for(setting, bar),
        glass: fence_blur_enabled(setting, bar),
        palette: [p.bg, p.text, p.dim, p.accent],
    };
    update_look(hwnd, look, force_paint);
}

fn update_look(hwnd: HWND, look: Look, force_paint: bool) {
    let old = LOOKS.with_borrow_mut(|looks| looks.insert(hwnd as isize, look));
    if old.is_none_or(|prev| prev.glass != look.glass) {
        let corner: i32 = if look.glass { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
        unsafe {
            style::set_blur(hwnd, look.glass);
            DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const corner).cast(), size_of::<i32>() as u32);
        }
    }
    if force_paint || old != Some(look) { unsafe { InvalidateRect(hwnd, ptr::null(), 0); } }
}

/// Explicit changes (including file extension visibility) may affect more than colours.
pub(crate) fn refresh_look(h: HWND) { refresh(h, true); }
pub(crate) fn poll_look(h: HWND) { refresh(h, false); }

fn refresh(h: HWND, force_paint: bool) {
    if load() { // their file could not be read at the start
        show_missing(h);
        unsafe { PostMessageW(h, WM_DESKCHANGED, 0, 0) }; // their icons leave the open desktop
    }
    poll_folder_sheets();
    prune_missing_item_members(); // Shell delete/cut/rename from an item menu removes or renames the real desktop file
    let hwnds: Vec<isize> = FENCES.lock().map(|f| f.iter().map(|f| f.hwnd.get()).collect()).unwrap_or_default();
    for hwnd in hwnds { if hwnd != 0 { lower_fence(hwnd as *mut _); apply_opacity(hwnd as *mut _, force_paint); } }
}

// (the former self-probe on the 2 s timer is gone: the UI thread probing itself proved nothing; the independent
// watchdog thread below is the real hang detector)

pub(crate) fn register_class() {
    if CLASS.swap(true, Relaxed) { return; }
    let cls = w("WinRustFence"); // the wide name must outlive the class registration
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS, // without it a second click within the double-click time never becomes WM_LBUTTONDBLCLK
        lpfnWndProc: Some(fence_proc),
        hInstance: unsafe { GetModuleHandleW(ptr::null()) },
        hCursor: unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW) },
        lpszClassName: cls.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { RegisterClassExW(&wc) };
}

/// Tells the desktop to relist its rows (a fence took or gave back names). The fence is an owned popup: the
/// message goes to its owner, the desktop window.
pub(crate) fn reload_desktop(h: HWND) { unsafe { let owner = GetWindow(h, GW_OWNER); if !owner.is_null() { let _ = PostMessageW(owner, WM_DESKCHANGED, 0, 0); } } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_tick_does_not_repaint_an_unchanged_fence() {
        unsafe {
            let h = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w("STATIC").as_ptr(), ptr::null(), WS_POPUP | WS_VISIBLE,
                -90000, -90000, 100, 100, ptr::null_mut(), ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
            assert!(!h.is_null()); ValidateRect(h, ptr::null());
            apply_opacity(h, false);
            let first = GetUpdateRect(h, ptr::null_mut(), 0);
            ValidateRect(h, ptr::null());
            apply_opacity(h, false);
            let idle = GetUpdateRect(h, ptr::null_mut(), 0);
            apply_opacity(h, true);
            let explicit = GetUpdateRect(h, ptr::null_mut(), 0);
            forget_look(h);
            DestroyWindow(h);
            assert_ne!(explicit, 0);
            assert_ne!(first, 0);
            assert_eq!(idle, 0);
        }
    }


    #[test]
    fn new_fences_keep_screen_coordinates_through_persistence() {
        for (x, y) in [(100, 500), (1200, -700), (-500, 100), (-400, -300), (0, 0)] {
            let f = new_fence(0, Some(Some(POINT { x, y })));
            assert_eq!((f.x, f.y), (x, y));
            let saved = load_text(&save_text(&[f]));
            assert_eq!((saved[0].x, saved[0].y), (x, y));
        }
    }

    #[test]
    fn new_fence_without_point_keeps_primary_screen_default() {
        for at in [None, Some(None)] {
            let f = new_fence(0, at);
            assert_eq!((f.x, f.y), (sc(160), sc(120)));
        }
    }

    #[test]
    fn a_fence_of_a_missing_monitor_opens_on_one_that_is_there() {
        let (w, h) = (sc(320), sc(260));
        let monitor = |(x, y): (i32, i32)| unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) };
        assert_eq!(shown_at(5, 7, w, h), (5, 7), "the primary monitor starts at 0, 0");
        for (x, y) in [(90_000, 200), (-90_000, 200), (200, 90_000), (200, -90_000)] {
            let at = shown_at(x, y, w, h);
            assert!(!monitor(at).is_null(), "{x}, {y} opens at {at:?}");
            assert_eq!(shown_at(at.0, at.1, w, h), at);
        }
    }
}
