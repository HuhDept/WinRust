//! A dialog at the scale of the monitor it is on. `SCALE` is the main window's, and a dialog of the same thread can be on a
//! monitor with another one: its frame took the new size there, and what is in it kept the old.
use super::*;

/// Runs `f` with `sc` and the fonts at `dpi`. For layout and painting only: a message the main window handled inside it
/// would see the dialog's scale.
pub(crate) fn at_dpi<T>(dpi: u32, f: impl FnOnce() -> T) -> T {
    if dpi == 0 { return f(); } // the window is gone
    let main = SCALE.replace(dpi as f32 / 96.0);
    let out = f();
    SCALE.set(main);
    out
}

/// `at_dpi` with the DPI of the window `h`.
pub(crate) fn at_dpi_of<T>(h: HWND, f: impl FnOnce() -> T) -> T {
    at_dpi(unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h) }, f)
}

/// A dialog's `WM_DPICHANGED`: it takes the place Windows suggests and is painted again.
pub(crate) unsafe fn take_dpi_rect(h: HWND, lp: LPARAM) {
    if lp != 0 {
        let r = &*(lp as *const RECT);
        SetWindowPos(h, ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    InvalidateRect(h, ptr::null(), 0);
}

/// Puts a dialog's edit box at `r`, in the font of the look at the scale in force.
pub(crate) unsafe fn fit_edit(edit: HWND, r: RECT) {
    SendMessageW(edit, WM_SETFONT, kept_font(14, 400, ui_face()) as usize, 1);
    MoveWindow(edit, r.left, r.top, r.right - r.left, r.bottom - r.top, 1);
}

#[test]
fn a_dialog_has_its_own_scale_and_the_main_window_keeps_its() {
    set_dpi(144);
    let (new_w, desktop) = (NEW_W.replace(77), dpi_gen());
    assert_eq!(at_dpi(96, || (sc(10), at_dpi(192, || sc(10)), sc(10))), (10, 20, 10));
    assert_eq!(sc(10), 15);
    assert_eq!((NEW_W.replace(new_w), dpi_gen()), (77, desktop), "what is cached for the main window stays");
    assert_eq!(at_dpi(0, || sc(10)), 15); // GetDpiForWindow of a window that is gone
}
