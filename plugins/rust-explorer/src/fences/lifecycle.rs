use super::*;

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
        apply_opacity(hwnd);
    }
}

/// The fence background opacity reaches the fence through its own paint (the body's alpha), so a change just
/// repaints it. A see-through body also gets what is behind it blurred (frosted glass); an opaque one has
/// nothing to blur, and a fence set fully transparent has nothing to blur either (see `fence_blur_enabled`).
/// Called from `show()` and from every `refresh_look()` — the desktop's 2 s timer, a style change, and the
/// background-opacity menu. The blur and corner attributes are reapplied on each call, as since #4312: while
/// following the bar, the glass state can flip on any tick when the bar crosses 100 %, and reapplying is two
/// attribute calls per fence per tick. Reading the choice here does no file IO (memory after its one load).
pub(crate) fn apply_opacity(hwnd: HWND) {
    let glass = fence_blur_enabled(fence_opacity_setting(), style::bar_opacity());
    let r = style::resolved();
    let mut attrs = winrust_common::chrome::lite::chrome_lite_attrs(&r);
    // Windows 11 rounds the window like the body's painted corners, or the blur would show square ones; 1 = square
    attrs.corner_preference = if glass && r.corners != style::CornerMode::Square {
        winrust_common::chrome::lite::DWMWCP_ROUND
    } else {
        winrust_common::chrome::lite::DWMWCP_DONOTROUND
    };
    let tier = style::effective_tier(&style::system_theme_context(), r.material_tier, false, false);
    let req = if glass {
        winrust_common::materials::BackdropRequest::Acrylic
    } else {
        winrust_common::materials::BackdropRequest::None
    };
    let act = winrust_common::materials::select_os_backdrop(
        winrust_common::windows_build(),
        req,
        tier,
        false,
        false,
        r.extended_palette.window_client.to_colorref(),
    );
    unsafe {
        let _ = winrust_common::materials::apply_os_backdrop(hwnd as isize, act);
        winrust_common::chrome::lite::apply_chrome_lite_attrs(hwnd as isize, &attrs);
        InvalidateRect(hwnd, ptr::null(), 0);
    }
}

/// Every fence takes the current colours and background opacity (the bar's, while a fence follows it): the
/// desktop's 2 s tick calls it, and the background menu calls it after the opacity choice changes.
pub(crate) fn refresh_look(h: HWND) {
    if load() { // their file could not be read at the start
        show_missing(h);
        unsafe { PostMessageW(h, WM_DESKCHANGED, 0, 0) }; // their icons leave the open desktop
    }
    poll_folder_sheets();
    prune_missing_item_members(); // Shell delete/cut/rename from an item menu removes or renames the real desktop file
    let hwnds: Vec<isize> = FENCES.lock().map(|f| f.iter().map(|f| f.hwnd.get()).collect()).unwrap_or_default();
    for hwnd in hwnds { if hwnd != 0 { lower_fence(hwnd as *mut _); apply_opacity(hwnd as *mut _); } }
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
