//! Native picker listing installed Start Menu and Apps folder apps for the Favorite Apps widget.

use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, DEFAULT_GUI_FONT, GetStockObject};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winrust_common::t;
use crate::providers::{apps, apps_view, lock};

const ID_ADD: i32 = 1;
const ID_CANCEL: i32 = 2;
const ID_SEARCH: i32 = 101;
const ID_LIST: i32 = 102;
const ID_SEARCH_LABEL: i32 = 103;
const WM_APPS_READY: u32 = WM_APP + 20;

static ITEMS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static SHOWN: Mutex<Vec<String>> = Mutex::new(Vec::new());
static GEN: AtomicU64 = AtomicU64::new(0);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn fits_query(name: &str, query: &str) -> bool {
    let name = name.to_lowercase();
    query.split_whitespace().all(|word| name.contains(&word.to_lowercase()))
}

unsafe fn add_control(parent: HWND, class: &str, text: &str, style: u32, id: i32, font: isize) -> HWND {
    unsafe {
        let cls = wide(class);
        let txt = wide(text);
        let h = CreateWindowExW(0, cls.as_ptr(), txt.as_ptr(), style | WS_CHILD | WS_VISIBLE, 0, 0, 10, 10, parent, id as usize as HMENU, GetModuleHandleW(null()), null());
        if !h.is_null() && font != 0 {
            SendMessageW(h, WM_SETFONT, font as usize, 1);
        }
        h
    }
}

fn text_of(hwnd: HWND, id: i32) -> String {
    unsafe {
        let c = GetDlgItem(hwnd, id);
        if c.is_null() {
            return String::new();
        }
        let len = GetWindowTextLengthW(c).max(0) as usize;
        let mut buf = vec![0u16; len + 1];
        let n = GetWindowTextW(c, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&buf[..n])
    }
}

unsafe fn layout(hwnd: HWND) {
    unsafe {
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        let pad = 12;
        let place = |id: i32, x: i32, y: i32, ww: i32, hh: i32| {
            let c = GetDlgItem(hwnd, id);
            if !c.is_null() {
                MoveWindow(c, x, y, ww, hh, 1);
            }
        };
        place(ID_SEARCH_LABEL, pad, 17, 64, 18);
        let edit_x = pad + 68;
        place(ID_SEARCH, edit_x, 12, (w - pad - edit_x).max(60), 24);
        let btns_y = h - pad - 28;
        let list_h = (btns_y - 8 - 44).max(40);
        place(ID_LIST, pad, 44, (w - pad * 2).max(60), list_h);
        let bw = 88;
        place(ID_ADD, w - pad - bw * 2 - 8, btns_y, bw, 28);
        place(ID_CANCEL, w - pad - bw, btns_y, bw, 28);
    }
}

fn update_add(hwnd: HWND) {
    unsafe {
        let list = GetDlgItem(hwnd, ID_LIST);
        let add = GetDlgItem(hwnd, ID_ADD);
        let picked = !list.is_null() && SendMessageW(list, LB_GETCURSEL, 0, 0) as isize >= 0;
        if !add.is_null() {
            EnableWindow(add, i32::from(picked));
        }
    }
}

fn refresh_list(hwnd: HWND) {
    unsafe {
        let query = text_of(hwnd, ID_SEARCH);
        let matched: Vec<(String, String)> = lock(&ITEMS).iter().filter(|(name, _)| fits_query(name, &query)).cloned().collect();
        let list = GetDlgItem(hwnd, ID_LIST);
        *lock(&SHOWN) = matched.iter().map(|(_, row)| row.clone()).collect();
        if !list.is_null() {
            SendMessageW(list, LB_RESETCONTENT, 0, 0);
            for (name, _) in &matched {
                let w = wide(name);
                SendMessageW(list, LB_ADDSTRING, 0, w.as_ptr() as LPARAM);
            }
            if !matched.is_empty() {
                SendMessageW(list, LB_SETCURSEL, 0, 0);
            }
        }
        update_add(hwnd);
    }
}

fn add_selected(hwnd: HWND) {
    unsafe {
        let shown = lock(&SHOWN).clone();
        let list = GetDlgItem(hwnd, ID_LIST);
        let picked = if list.is_null() { -1 } else { SendMessageW(list, LB_GETCURSEL, 0, 0) as isize };
        let index = if picked < 0 { 0 } else { picked as usize };
        let Some(row) = shown.get(index).cloned() else { return };
        apps::add_paths(vec![row]);
        DestroyWindow(hwnd);
    }
}

unsafe extern "system" fn picker_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                let font = GetStockObject(DEFAULT_GUI_FONT) as isize;
                let s_static = 0u32;
                let s_edit = WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32;
                let s_list = WS_CHILD | WS_VISIBLE | WS_BORDER | WS_VSCROLL | WS_TABSTOP | LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32;
                let search_label = t!(
                    "Поиск:",
                    "Search:",
                    ar: "بحث:",
                    cs: "Hledat:",
                    ja: "検索:",
                    pt: "Pesquisar:",
                    zh: "搜索：",
                    es: "Buscar:",
                    de: "Suchen:",
                    fr: "Rechercher :",
                    tr: "Ara:",
                    tw: "搜尋：",
                    ko: "검색:",
                    uk: "Пошук:"
                );
                let cancel_text = t!(
                    "Отмена",
                    "Cancel",
                    ar: "إلغاء",
                    cs: "Zrušit",
                    ja: "キャンセル",
                    pt: "Cancelar",
                    zh: "取消",
                    es: "Cancelar",
                    de: "Abbrechen",
                    fr: "Annuler",
                    tr: "İptal",
                    tw: "取消",
                    ko: "취소",
                    uk: "Скасувати"
                );
                add_control(hwnd, "STATIC", search_label, s_static, ID_SEARCH_LABEL, font);
                let search = add_control(hwnd, "EDIT", "", s_edit, ID_SEARCH, font);
                add_control(hwnd, "LISTBOX", "", s_list, ID_LIST, font);
                add_control(hwnd, "BUTTON", apps_view::add_label(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32, ID_ADD, font);
                add_control(hwnd, "BUTTON", cancel_text, WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32, ID_CANCEL, font);
                let add = GetDlgItem(hwnd, ID_ADD);
                if !add.is_null() {
                    EnableWindow(add, 0);
                }
                layout(hwnd);
                if !search.is_null() {
                    SetFocus(search);
                }
                0
            }
            WM_SIZE => {
                layout(hwnd);
                0
            }
            WM_APPS_READY => {
                if wparam as u64 == GEN.load(Ordering::Acquire) {
                    refresh_list(hwnd);
                }
                0
            }
            WM_COMMAND => {
                let id = (wparam & 0xFFFF) as i32;
                let code = ((wparam >> 16) & 0xFFFF) as u32;
                if id == ID_CANCEL {
                    DestroyWindow(hwnd);
                } else if id == ID_ADD && code == BN_CLICKED {
                    add_selected(hwnd);
                } else if id == ID_SEARCH && code == EN_CHANGE {
                    refresh_list(hwnd);
                } else if id == ID_LIST && code == LBN_DBLCLK {
                    add_selected(hwnd);
                } else if id == ID_LIST && code == LBN_SELCHANGE {
                    update_add(hwnd);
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

/// Opens (or focuses) the single installed-apps picker window.
pub fn open(owner: HWND) {
    unsafe {
        let class = wide("WinRustAppPicker");
        if let Some(existing) = std::ptr::NonNull::new(FindWindowW(class.as_ptr(), null())) {
            ShowWindow(existing.as_ptr(), SW_SHOW);
            SetForegroundWindow(existing.as_ptr());
            return;
        }
        lock(&ITEMS).clear();
        lock(&SHOWN).clear();
        let token = GEN.fetch_add(1, Ordering::AcqRel) + 1;
        let hinst = GetModuleHandleW(null());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(picker_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_WINDOW + 1) as _,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        let title = wide(t!(
            "Добавить приложение",
            "Add app",
            ar: "إضافة تطبيق",
            cs: "Přidat aplikaci",
            ja: "アプリを追加",
            pt: "Adicionar app",
            zh: "添加应用",
            es: "Añadir app",
            de: "App hinzufügen",
            fr: "Ajouter une app",
            tr: "Uygulama ekle",
            tw: "新增應用程式",
            ko: "앱 추가",
            uk: "Додати програму"
        ));
        let p = winrust_common::place::centered(380, 480);
        let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE, p.x, p.y, p.w, p.h, owner, null_mut(), hinst, null());
        if !hwnd.is_null() {
            SetForegroundWindow(hwnd);
            let hwnd_val = hwnd as isize;
            let _ = std::thread::Builder::new().name("widgets-app-picker".into()).spawn(move || {
                let items = apps::installed();
                if GEN.load(Ordering::Acquire) == token {
                    *lock(&ITEMS) = items;
                    PostMessageW(hwnd_val as HWND, WM_APPS_READY, token as usize, 0);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_every_word_case_insensitively() {
        assert!(fits_query("Google Chrome", ""));
        assert!(fits_query("Google Chrome", "chr"));
        assert!(fits_query("Google Chrome", "GOOGLE ch"));
        assert!(!fits_query("Google Chrome", "firefox"));
    }
}
