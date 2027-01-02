//! Quick in-place file rename (F2) with a native modal input dialog.
use crate::{APP, frame, menu, title, wide};
use std::{
    cell::Cell,
    path::Path,
    ptr::{null, null_mut},
    sync::Once,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::{COLOR_BTNFACE, CreateFontW, DeleteObject, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, SetFocus},
        WindowsAndMessaging::*,
    },
};
use winrust_common::{tr, trf};

const EM_SETSEL: u32 = 0x00B1;
const ES_AUTOHSCROLL: u32 = 0x0080;
const BS_DEFPUSHBUTTON: u32 = 0x0001;
const ID_EDIT: usize = 100;

thread_local!(static RESULT: Cell<i32> = const { Cell::new(0) }); // 0 open, 1 OK, 2 cancel
static CLASS_INIT: Once = Once::new();

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NameError {
    Empty,
    InvalidChars,
    TrailingDotOrSpace,
    Reserved,
    TooLong,
}

/// Validates a single Windows filename (no directory separators, forbidden characters, or reserved device names).
pub(crate) fn validate_filename(name: &str) -> Result<(), NameError> {
    if name.trim().is_empty() {
        return Err(NameError::Empty);
    }
    if name.encode_utf16().count() > 255 {
        return Err(NameError::TooLong);
    }
    if name == "." || name == ".." || name.ends_with('.') || name.ends_with(' ') {
        return Err(NameError::TrailingDotOrSpace);
    }
    if name.chars().any(|c| c < '\x20' || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')) {
        return Err(NameError::InvalidChars);
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    if is_reserved_device(stem) {
        return Err(NameError::Reserved);
    }
    Ok(())
}

fn is_reserved_device(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    )
}

/// Returns the UTF-16 length of the filename stem so the rename box selects the name without its extension.
pub(crate) fn stem_utf16_len(filename: &str) -> usize {
    match filename.rfind('.') {
        Some(dot) if dot > 0 => filename[..dot].encode_utf16().count(),
        _ => filename.encode_utf16().count(),
    }
}

unsafe extern "system" fn dialog_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND if (wp & 0xffff) == IDOK as usize || (wp & 0xffff) == IDCANCEL as usize => {
            RESULT.set(if (wp & 0xffff) == IDOK as usize { 1 } else { 2 });
            0
        }
        WM_CLOSE => {
            RESULT.set(2);
            0
        }
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

fn read_window_text(h: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(h);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) as usize;
        String::from_utf16_lossy(&buf[..n])
    }
}

fn prompt_rename(owner: HWND, initial: &str) -> Option<String> {
    let dpi = APP.with_borrow(|a| a.dpi).max(96);
    let px = |v: i32| v * dpi / 96;
    let class = wide("WinRustPhotoRename");
    let inst = unsafe { GetModuleHandleW(null()) };
    CLASS_INIT.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(dialog_proc),
            hInstance: inst,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as _,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
    });
    let (w, h_px) = (px(400), px(136));
    let dlg = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            class.as_ptr(),
            wide(tr!("photoview.rename.title")).as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            0, 0, w, h_px,
            owner,
            null_mut(),
            inst,
            null(),
        )
    };
    if dlg.is_null() {
        return None;
    }
    frame::apply(dlg);
    let font = unsafe { CreateFontW(-px(14), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(winrust_common::style::sans_face()).as_ptr()) };
    let mut crc: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(dlg, &mut crc) };
    let (cx, cy) = (crc.right, crc.bottom);
    let mk = |cls: &str, text: &str, style: u32, ex: u32, id: usize, x: i32, y: i32, cw: i32, ch: i32| unsafe {
        let ctl = CreateWindowExW(
            ex,
            wide(cls).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            x, y, cw, ch,
            dlg,
            id as HMENU,
            inst,
            null(),
        );
        if !ctl.is_null() && !font.is_null() {
            SendMessageW(ctl, WM_SETFONT, font as WPARAM, 1);
        }
        ctl
    };
    let edit = mk("EDIT", initial, WS_TABSTOP | ES_AUTOHSCROLL, WS_EX_CLIENTEDGE, ID_EDIT, px(12), px(16), cx - px(24), px(26));
    let _ok = mk("BUTTON", tr!("photoview.rename.ok"), WS_TABSTOP | BS_DEFPUSHBUTTON, 0, IDOK as usize, cx - px(196), cy - px(40), px(90), px(28));
    let _cancel = mk("BUTTON", tr!("photoview.rename.cancel"), WS_TABSTOP, 0, IDCANCEL as usize, cx - px(100), cy - px(40), px(90), px(28));
    if edit.is_null() {
        unsafe {
            DestroyWindow(dlg);
            if !font.is_null() { DeleteObject(font as _); }
        }
        return None;
    }
    struct ModalGuard { owner: HWND, dlg: HWND, font: windows_sys::Win32::Graphics::Gdi::HFONT }
    impl Drop for ModalGuard {
        fn drop(&mut self) {
            unsafe {
                EnableWindow(self.owner, 1);
                DestroyWindow(self.dlg);
                if !self.font.is_null() {
                    DeleteObject(self.font as _);
                }
                SetForegroundWindow(self.owner);
            }
        }
    }
    unsafe {
        let mut orc: RECT = std::mem::zeroed();
        GetWindowRect(owner, &mut orc);
        let mut x = orc.left + ((orc.right - orc.left) - w) / 2;
        let mut y = orc.top + ((orc.bottom - orc.top) - h_px) / 2;
        let mon = MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST);
        if !mon.is_null() {
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(mon, &mut mi) != 0 {
                let wa = mi.rcWork;
                x = x.clamp(wa.left, (wa.right - w).max(wa.left));
                y = y.clamp(wa.top, (wa.bottom - h_px).max(wa.top));
            }
        }
        SetWindowPos(dlg, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
        RESULT.set(0);
        EnableWindow(owner, 0);
        let _guard = ModalGuard { owner, dlg, font };
        ShowWindow(dlg, SW_SHOW);
        SetFocus(edit);
        SendMessageW(edit, EM_SETSEL, 0, stem_utf16_len(initial) as isize);
        let mut m: MSG = std::mem::zeroed();
        while RESULT.get() == 0 && winrust_common::msg::next(&mut m) {
            if IsDialogMessageW(dlg, &m) == 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        if RESULT.get() == 0 {
            PostQuitMessage(m.wParam as i32);
        }
        (RESULT.get() == 1).then(|| read_window_text(edit))
    }
}

fn warn(hwnd: HWND, msg: &str) {
    unsafe { MessageBoxW(hwnd, wide(msg).as_ptr(), wide(tr!("photoview.rename.title")).as_ptr(), MB_OK | MB_ICONWARNING) };
}

/// Prompts for a new filename for the currently shown picture and renames it in place.
pub(crate) fn rename_current(hwnd: HWND) {
    let Some(old_path) = menu::shown() else { return };
    let Some(parent) = old_path.parent() else { return };
    let Some(current_name) = old_path.file_name().and_then(|n| n.to_str()).map(str::to_string) else { return };
    let Some(new_name) = prompt_rename(hwnd, &current_name) else { return };
    if new_name == current_name {
        return;
    }
    if validate_filename(&new_name).is_err() {
        warn(hwnd, tr!("photoview.rename.invalid"));
        return;
    }
    let new_path = parent.join(&new_name);
    if current_name.to_lowercase() != new_name.to_lowercase() && Path::new(&new_path).exists() {
        warn(hwnd, tr!("photoview.rename.exists"));
        return;
    }
    if let Err(e) = std::fs::rename(&old_path, &new_path) {
        warn(hwnd, &trf!("photoview.rename.failed", e));
        return;
    }
    APP.with_borrow_mut(|a| {
        if a.files.get(a.idx).is_some_and(|p| p == &old_path) {
            a.files[a.idx] = new_path.clone();
            a.shown_stamp = crate::ahead::stamp(&new_path);
        }
    });
    title(hwnd);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_windows_filenames() {
        assert_eq!(validate_filename("photo.jpg"), Ok(()));
        assert_eq!(validate_filename("vacation 2026 (1).png"), Ok(()));
        assert_eq!(validate_filename(""), Err(NameError::Empty));
        assert_eq!(validate_filename("   "), Err(NameError::Empty));
        assert_eq!(validate_filename(".."), Err(NameError::TrailingDotOrSpace));
        assert_eq!(validate_filename("a."), Err(NameError::TrailingDotOrSpace));
        assert_eq!(validate_filename("a "), Err(NameError::TrailingDotOrSpace));
        for bad in ["a/b.png", r"a\b.png", "a:b.png", "a*b.png", "a?b.png", "a|b.png", "a\"b.png", "a<b.png", "a>b.png", "a\nb.png"] {
            assert_eq!(validate_filename(bad), Err(NameError::InvalidChars), "{bad}");
        }
        assert_eq!(validate_filename(&"a".repeat(256)), Err(NameError::TooLong));
        for res in ["CON", "CONIN$", "nul.png", "Com1.jpg", "LPT9.webp"] {
            assert_eq!(validate_filename(res), Err(NameError::Reserved), "{res}");
        }
    }

    #[test]
    fn selects_stem_without_extension() {
        assert_eq!(stem_utf16_len("photo.jpg"), 5);
        assert_eq!(stem_utf16_len("my.vacation.png"), 11);
        assert_eq!(stem_utf16_len(".gitignore"), 10);
        assert_eq!(stem_utf16_len("noext"), 5);
        assert_eq!(stem_utf16_len("😀.png"), 2);
    }
}
