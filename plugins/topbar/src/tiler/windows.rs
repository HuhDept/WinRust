//! What the tiler asks of Windows about one window, and does to it.
use super::*;
use super::layout::Rect;
use windows_sys::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONULL, MonitorFromRect};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext};

/// Real pixels on every monitor while this lives: the bar is only system-DPI-aware, and in that mode a window on a
/// monitor with another scale is read and placed in scaled coordinates.
pub(crate) struct Aware(DPI_AWARENESS_CONTEXT);

impl Aware {
    pub(crate) fn new() -> Self {
        Self(unsafe { SetThreadDpiAwarenessContext(-4isize as _) }) // PER_MONITOR_AWARE_V2
    }
}

impl Drop for Aware {
    fn drop(&mut self) {
        unsafe { SetThreadDpiAwarenessContext(self.0) };
    }
}

/// The monitor `w` is on (or heading for): its rectangle, its work area and its DPI.
pub(super) unsafe fn monitor(w: HWND) -> Option<(Rect, Rect, i32)> {
    match super::anim::heading(w) {
        Some(to) => monitor_at(to),
        None => about(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST)),
    }
}

/// Like `monitor`, for the monitor nearest to a rectangle.
pub(super) unsafe fn monitor_at([left, top, right, bottom]: Rect) -> Option<(Rect, Rect, i32)> {
    about(MonitorFromRect(&RECT { left, top, right, bottom }, MONITOR_DEFAULTTONEAREST))
}

/// `w` is outside every monitor (or on its way there).
pub(super) unsafe fn off_screen(w: HWND) -> bool {
    let [left, top, right, bottom] = super::anim::heading(w).unwrap_or_else(|| visible(w));
    MonitorFromRect(&RECT { left, top, right, bottom }, MONITOR_DEFAULTTONULL).is_null()
}

/// The rectangles of all monitors.
pub(super) unsafe fn screens() -> Vec<Rect> {
    crate::barmon::all().into_iter().map(|m| m.1).collect()
}

unsafe fn about(m: HMONITOR) -> Option<(Rect, Rect, i32)> {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..zeroed() };
    let (mut dpi, mut dy) = (96u32, 96u32);
    if GetMonitorInfoW(m, &mut mi) == 0 {
        return None;
    }
    GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
    let r = |r: RECT| [r.left, r.top, r.right, r.bottom];
    Some((r(mi.rcMonitor), r(mi.rcWork), dpi as i32))
}

/// Where the pointer is, in real pixels.
pub(super) unsafe fn pointer() -> Option<(i32, i32)> {
    #[cfg(test)]
    if let Some(p) = POINTER.get() {
        return Some(p);
    }
    let mut p: POINT = zeroed();
    (GetCursorPos(&mut p) != 0).then_some((p.x, p.y))
}

pub(super) unsafe fn visible(w: HWND) -> Rect {
    let f = frame(w);
    [f.left, f.top, f.right, f.bottom]
}

/// A window of another program that can take any size: not a dialog, an always-on-top overlay or a full screen one.
pub(super) unsafe fn tileable(w: HWND) -> bool {
    let mut class = [0u16; 8];
    let n = GetClassNameW(w, class.as_mut_ptr(), 8).max(0) as usize;
    if IsWindow(w) == 0 || IsWindowVisible(w) == 0 || IsIconic(w) != 0 || IsHungAppWindow(w) != 0
        || GetWindowLongW(w, GWL_STYLE) as u32 & WS_THICKFRAME == 0
        // the test windows are topmost on purpose: a running bar then leaves them to the test
        || (!cfg!(test) && GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0)
        || String::from_utf16_lossy(&class[..n]) == "#32770"
        || pid_of(w) == std::process::id()
    {
        return false;
    }
    let f = visible(w);
    IsZoomed(w) != 0 || monitor(w).is_some_and(|(s, ..)| f[0] > s[0] || f[1] > s[1] || f[2] < s[2] || f[3] < s[3])
}

#[cfg(test)]
thread_local! {
    /// The only windows the tests see: those of whoever runs them are left alone.
    pub(super) static ONLY: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
    /// A fake pointer, so as not to move the real one.
    pub(super) static POINTER: std::cell::Cell<Option<(i32, i32)>> = const { std::cell::Cell::new(None) };
}

pub(super) fn open_windows() -> Vec<HWND> {
    let mut v: Vec<HWND> = Vec::new();
    unsafe { EnumWindows(Some(collect), &mut v as *mut _ as LPARAM) };
    #[cfg(test)]
    ONLY.with_borrow(|only| v.retain(|w| only.contains(w)));
    v
}

/// Sends a window so that its visible frame fills `to` (Windows 10/11 windows have invisible borders around it).
pub(crate) unsafe fn put(w: HWND, to: Rect) {
    if let Some(outer) = framed_to(w, to) {
        super::anim::glide(w, outer);
    }
}

/// As `put`, with no animation: for a window that follows the mouse.
pub(super) unsafe fn put_now(w: HWND, to: Rect) {
    if let Some(outer) = framed_to(w, to) {
        super::anim::cancel(w);
        super::anim::place(w, outer);
    }
}

/// The outer rectangle whose visible frame is `to`.
unsafe fn framed_to(w: HWND, to: Rect) -> Option<Rect> {
    let (mut outer, seen): (RECT, RECT) = (zeroed(), frame(w));
    if GetWindowRect(w, &mut outer) == 0 {
        return None;
    }
    // clamped: read while the window moves, the two rectangles can be a step apart
    let side = |d: i32| d.clamp(0, 32);
    let l = to[0] - side(seen.left - outer.left);
    let t = to[1] - side(seen.top - outer.top);
    let r = to[2] + side(outer.right - seen.right);
    let b = to[3] + side(outer.bottom - seen.bottom);
    Some([l, t, r, b])
}

/// A floating window: in the middle of the screen, above the tiles.
pub(super) unsafe fn lift(w: HWND, [width, height]: [i32; 2], work: Rect) {
    let x = work[0] + (work[2] - work[0] - width).max(0) / 2;
    let y = work[1] + (work[3] - work[1] - height).max(0) / 2;
    put(w, [x, y, x + width, y + height]);
    SetWindowPos(w, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
}

/// Gives the window Windows' own border colour back.
pub(super) unsafe fn plain_border(w: HWND) {
    let default = 0xFFFF_FFFFu32;
    windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(w, 34, &default as *const u32 as _, 4); // DWMWA_BORDER_COLOR
}

/// Puts a window back as it was before tiling, without raising or un-minimizing it.
pub(super) unsafe fn give_back(w: HWND, pid: u32, mut place: WINDOWPLACEMENT) {
    if pid_of(w) != pid {
        return;
    }
    super::anim::cancel(w);
    if IsIconic(w) != 0 {
        place.showCmd = SW_SHOWMINNOACTIVE as u32;
    } else if IsZoomed(w) != 0 {
        place.showCmd = SW_SHOWMAXIMIZED as u32;
    } else if place.showCmd != SW_SHOWMAXIMIZED as u32 {
        place.showCmd = SW_SHOWNOACTIVATE as u32;
    }
    place.flags |= WPF_ASYNCWINDOWPLACEMENT;
    SetWindowPlacement(w, &place);
}
