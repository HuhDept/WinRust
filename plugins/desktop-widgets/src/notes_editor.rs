//! A small native editor window for the Notes widget (multiline edit control, Save button, Ctrl+Enter saves).

use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, DEFAULT_GUI_FONT, GetStockObject};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winrust_common::t;
use crate::providers::notes;

const ID_SAVE: usize = 101;
const ID_EDIT: usize = 102;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

unsafe fn layout(hwnd: HWND) {
    unsafe {
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        let pad = 10;
        let btn_w = 120;
        let btn_h = 30;
        let edit = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as HWND;
        if !edit.is_null() {
            MoveWindow(edit, pad, pad, (w - pad * 2).max(50), (h - pad * 3 - btn_h).max(50), 1);
        }
        let btn = GetDlgItem(hwnd, ID_SAVE as i32);
        if !btn.is_null() {
            MoveWindow(btn, w - pad - btn_w, h - pad - btn_h, btn_w, btn_h, 1);
        }
    }
}

unsafe fn save(hwnd: HWND) {
    unsafe {
        let edit = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as HWND;
        if edit.is_null() {
            return;
        }
        let len = GetWindowTextLengthW(edit).max(0) as usize;
        let mut buf = vec![0u16; len + 1];
        let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        let text = String::from_utf16_lossy(&buf[..n]);
        match notes::save_raw(&text) {
            Ok(()) => {
                DestroyWindow(hwnd);
            }
            Err(e) => {
                let msg = wide(&e);
                let title = wide("WinRust Notes");
                MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
            }
        }
    }
}

unsafe extern "system" fn editor_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                let font = GetStockObject(DEFAULT_GUI_FONT);
                let style = WS_CHILD | WS_VISIBLE | WS_VSCROLL | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | ES_WANTRETURN as u32;
                let edit = CreateWindowExW(0, wide("EDIT").as_ptr(), null(), style, 10, 10, 100, 100, hwnd, ID_EDIT as HMENU, GetModuleHandleW(null()), null());
                if !edit.is_null() {
                    SendMessageW(edit, WM_SETFONT, font as usize, 1);
                    let text = wide(&notes::load_raw());
                    SetWindowTextW(edit, text.as_ptr());
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, edit as isize);
                    SetFocus(edit);
                }
                let save_label = wide(t!("Сохранить", "Save", ja: "保存", pt: "Salvar", zh: "保存", es: "Guardar", de: "Speichern", fr: "Enregistrer", tr: "Kaydet", tw: "儲存", ko: "저장", uk: "Зберегти"));
                let btn = CreateWindowExW(0, wide("BUTTON").as_ptr(), save_label.as_ptr(), WS_CHILD | WS_VISIBLE | BS_DEFPUSHBUTTON as u32, 0, 0, 100, 30, hwnd, ID_SAVE as HMENU, GetModuleHandleW(null()), null());
                if !btn.is_null() {
                    SendMessageW(btn, WM_SETFONT, font as usize, 1);
                }
                layout(hwnd);
                0
            }
            WM_SIZE => {
                layout(hwnd);
                0
            }
            WM_COMMAND => {
                if (wparam & 0xFFFF) == ID_SAVE && (wparam >> 16) == BN_CLICKED as usize {
                    save(hwnd);
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Opens (or focuses) the single notes editor window.
pub fn open(owner: HWND) {
    unsafe {
        let class = wide("WinRustNotesEditor");
        if let Some(existing) = std::ptr::NonNull::new(FindWindowW(class.as_ptr(), null())) {
            ShowWindow(existing.as_ptr(), SW_SHOW);
            SetForegroundWindow(existing.as_ptr());
            return;
        }
        let hinst = GetModuleHandleW(null());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(editor_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as _,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        let title = wide(t!("Заметки", "Notes", ja: "メモ", pt: "Notas", zh: "笔记", es: "Notas", de: "Notizen", fr: "Notes", tr: "Notlar", tw: "筆記", ko: "메모", uk: "Нотатки"));
        let p = winrust_common::place::centered(560, 430);
        let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_OVERLAPPEDWINDOW | WS_VISIBLE, p.x, p.y, p.w, p.h, owner, null_mut(), hinst, null());
        if !hwnd.is_null() {
            SetForegroundWindow(hwnd);
        }
    }
}
