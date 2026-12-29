//! The Details column picker is a native modal dialog with standard checkbox and button controls.
use std::ptr::null;
use winapi::shared::{minwindef::{HIWORD, LOWORD}, windef::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, HWND}};
use winapi::um::{libloaderapi::GetModuleHandleW, winuser::*};

const FIRST_CHECK: u16 = 100;
#[cfg(test)]
const RUN_DIALOG_TEST: u32 = WM_APP + 1;

pub(super) fn title() -> &'static str {
    t!("Выбрать столбцы", "Select columns", ar: "تحديد الأعمدة", ja: "列の選択", pt: "Selecionar colunas", zh: "选择列", cs: "Vybrat sloupce", es: "Seleccionar columnas", de: "Spalten auswählen", fr: "Sélectionner les colonnes", tr: "Sütunları seç", tw: "選取欄位", ko: "열 선택", uk: "Вибрати стовпці", pl: "Wybierz kolumny")
}

struct Text {
    title: &'static str,
    ok: &'static str,
    cancel: &'static str,
    rtl: bool,
}

pub(super) fn select(owner: HWND, choices: &[(&str, bool)]) -> Option<Vec<bool>> {
    let text = Text {
        title: title(),
        ok: t!("ОК", "OK", ar: "موافق", ja: "OK", pt: "OK", zh: "确定", cs: "OK", es: "Aceptar", de: "OK", fr: "OK", tr: "Tamam", tw: "確定", ko: "확인", uk: "OK", pl: "OK"),
        cancel: t!("Отмена", "Cancel", ar: "إلغاء", ja: "キャンセル", pt: "Cancelar", zh: "取消", cs: "Zrušit", es: "Cancelar", de: "Abbrechen", fr: "Annuler", tr: "İptal", tw: "取消", ko: "취소", uk: "Скасувати", pl: "Anuluj"),
        rtl: lang!() == winrust_common::Lang::Ar,
    };
    let state = State {
        checked: choices.iter().map(|&(_, checked)| checked).collect(),
        #[cfg(test)]
        on_open: None,
    };
    show(owner, &text, choices, state)
}

fn check_id(i: usize) -> u16 {
    FIRST_CHECK + i as u16
}

fn put_text(template: &mut Vec<u16>, title: &str) {
    template.extend(title.encode_utf16().chain([0]));
}

fn put_button(template: &mut Vec<u16>, id: u16, style: u32, label: &str, rect: [u16; 4]) {
    if !template.len().is_multiple_of(2) {
        template.push(0); // each DLGITEMTEMPLATE starts on a DWORD boundary
    }
    let style = style | WS_CHILD | WS_VISIBLE;
    template.extend([LOWORD(style), HIWORD(style), 0, 0]);
    template.extend(rect);
    template.extend([id, 0xFFFF, 0x0080]); // predefined BUTTON class
    put_text(template, label);
    template.push(0); // no creation data
}

fn template(text: &Text, choices: &[(&str, bool)]) -> Vec<u32> {
    // The Win32 dialog manager scales dialog units and fonts, including across monitor DPI changes.
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME | DS_CENTER | DS_SETFONT;
    let ex = if text.rtl { WS_EX_LAYOUTRTL } else { 0 };
    let width = 204;
    let buttons_y = 12 + choices.len() as u16 * 15;
    let mut words = vec![LOWORD(style), HIWORD(style), LOWORD(ex), HIWORD(ex), choices.len() as u16 + 2,
        0, 0, width, buttons_y + 25, 0, 0]; // origin, extent, no menu, default dialog class
    put_text(&mut words, text.title);
    words.push(9); // point size
    put_text(&mut words, "Segoe UI");
    for (i, &(label, _)) in choices.iter().enumerate() {
        let flags = if i == 0 { WS_DISABLED } else { WS_TABSTOP };
        put_button(&mut words, check_id(i), BS_AUTOCHECKBOX | flags, label, [10, 8 + i as u16 * 15, width - 20, 12]);
    }
    put_button(&mut words, IDOK as u16, BS_DEFPUSHBUTTON | WS_TABSTOP, text.ok, [width - 112, buttons_y, 48, 15]);
    put_button(&mut words, IDCANCEL as u16, BS_PUSHBUTTON | WS_TABSTOP, text.cancel, [width - 58, buttons_y, 48, 15]);
    // The allocation itself also needs DWORD alignment for DialogBoxIndirectParamW.
    words.chunks(2).map(|pair| u32::from(pair[0]) | (u32::from(*pair.get(1).unwrap_or(&0)) << 16)).collect()
}

struct State {
    checked: Vec<bool>,
    #[cfg(test)]
    on_open: Option<unsafe fn(HWND)>,
}

fn show(owner: HWND, text: &Text, choices: &[(&str, bool)], mut state: State) -> Option<Vec<bool>> {
    let template = template(text, choices);
    unsafe {
        let dpi = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let result = DialogBoxIndirectParamW(GetModuleHandleW(null()), template.as_ptr().cast(), owner, Some(dialog_proc), (&raw mut state) as isize);
        if !dpi.is_null() {
            SetThreadDpiAwarenessContext(dpi);
        }
        (result == IDOK as isize).then_some(state.checked)
    }
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        match msg {
            WM_INITDIALOG => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, l);
                let state = &*(l as *const State);
                for (i, &checked) in state.checked.iter().enumerate() {
                    CheckDlgButton(hwnd, check_id(i) as i32, if checked || i == 0 { BST_CHECKED } else { BST_UNCHECKED } as u32);
                }
                #[cfg(test)]
                if state.on_open.is_some() {
                    PostMessageW(hwnd, RUN_DIALOG_TEST, 0, 0);
                }
                1 // let the dialog manager focus the first enabled tab stop
            }
            #[cfg(test)]
            RUN_DIALOG_TEST => {
                let state = &*(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State);
                if let Some(on_open) = state.on_open {
                    on_open(hwnd);
                }
                1
            }
            WM_COMMAND if HIWORD(w as u32) == 0 => match LOWORD(w as u32) as i32 {
                IDOK => {
                    let state = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State);
                    for (i, checked) in state.checked.iter_mut().enumerate() {
                        *checked = i == 0 || IsDlgButtonChecked(hwnd, check_id(i) as i32) == BST_CHECKED as u32;
                    }
                    EndDialog(hwnd, IDOK as isize);
                    1
                }
                IDCANCEL => {
                    EndDialog(hwnd, IDCANCEL as isize);
                    1
                }
                _ => 0,
            },
            WM_CLOSE => {
                EndDialog(hwnd, IDCANCEL as isize);
                1
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    const ENGLISH: Text = Text { title: "Select columns", ok: "OK", cancel: "Cancel", rtl: false };

    fn run(choices: &[(&str, bool)], on_open: unsafe fn(HWND)) -> Option<Vec<bool>> {
        show(null_mut(), &ENGLISH, choices, State {
            checked: choices.iter().map(|&(_, checked)| checked).collect(),
            on_open: Some(on_open),
        })
    }

    unsafe fn accept(hwnd: HWND) {
        unsafe {
            let name = GetDlgItem(hwnd, check_id(0) as i32);
            let pid = GetDlgItem(hwnd, check_id(1) as i32);
            let handles = GetDlgItem(hwnd, check_id(2) as i32);
            let tab_order_is_valid = !name.is_null() && IsWindowEnabled(name) == 0
                && GetNextDlgTabItem(hwnd, null_mut(), 0) == pid
                && GetNextDlgTabItem(hwnd, pid, 0) == handles;
            if tab_order_is_valid {
                PostMessageW(pid, BM_CLICK, 0, 0);
                PostMessageW(handles, BM_CLICK, 0, 0);
                PostMessageW(handles, WM_KEYDOWN, VK_RETURN as usize, 1);
            }
            PostMessageW(hwnd, WM_CLOSE, 0, 0); // a bad Enter or tab order must fail without hanging the test
        }
    }

    unsafe fn cancel(hwnd: HWND) {
        unsafe {
            let pid = GetDlgItem(hwnd, check_id(1) as i32);
            PostMessageW(pid, BM_CLICK, 0, 0);
            PostMessageW(pid, WM_KEYDOWN, VK_ESCAPE as usize, 1);
            PostMessageW(hwnd, WM_COMMAND, IDOK as usize, 0); // a missed Escape must fail the test
        }
    }

    #[test]
    fn select_columns_keyboard_accepts_multiple_checks_and_cancels_changes() {
        let choices = [("Name", true), ("PID", true), ("Handles", false)];
        assert_eq!(run(&choices, accept), Some(vec![true, false, true]));
        assert_eq!(run(&choices, cancel), None);
    }

    unsafe extern "system" fn close_preview(hwnd: HWND, _: u32, timer: usize, _: u32) {
        unsafe {
            KillTimer(hwnd, timer);
            EndDialog(hwnd, IDCANCEL as isize);
        }
    }

    unsafe fn preview(hwnd: HWND) {
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            SetTimer(hwnd, 1, 15_000, Some(close_preview));
        }
    }

    #[test]
    #[ignore = "opens the English dialog on a Windows desktop for capture"]
    fn select_columns_dialog_preview() {
        let choices = [("Name", true), ("PID", true), ("Status", true), ("CPU", true), ("Memory", true),
            ("Commit size", true), ("Disk", true), ("Command line", true), ("Handles", false)];
        assert_eq!(run(&choices, preview), None);
    }
}
