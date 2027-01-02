use super::*;

pub(super) unsafe fn create() -> Option<Window> {
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let class = wide("WinRustVoiceSettings");
        register_class(class.as_ptr(), wnd, inst, application_icon(inst), 0);
        let style = 0x00ca0000;
        let d = theme::GetDpiForSystem().max(96);
        let mut size = Rect {
            left: 0,
            top: 0,
            right: theme::scale(d, 720),
            bottom: theme::scale(d, 410),
        };
        theme::AdjustWindowRectExForDpi(&mut size, style, 0, 0, d);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide(t!("Voice Input — настройки", "Voice Input — settings", tw: "語音輸入 — 設定", zh: "语音输入 — 设置")).as_ptr(),
            style,
            i32::MIN,
            i32::MIN,
            size.right - size.left,
            size.bottom - size.top,
            0,
            0,
            inst,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            return None;
        }
        theme::apply(hwnd);
        let combo_style = 0x00210213;
        let language = control(hwnd, "COMBOBOX", "", combo_style, LANGUAGE);
        let ui_language = control(hwnd, "COMBOBOX", "", combo_style, UI_LANGUAGE);
        for h in [language, ui_language] {
            theme::dark_control(h);
        }
        for label in ui_language::labels() {
            add(ui_language, label);
        }
        send(ui_language, CB_SETCURSEL, ui_language::choice(), 0);
        let detail = control(hwnd, "STATIC", "", 0, DETAIL);
        let status = control(hwnd, "STATIC", "", 0, STATUS);
        let download = control(hwnd, "BUTTON", t!("Скачать", "Download", tw: "下載", zh: "下载"), 0x0001000b, DOWNLOAD);
        let apply = control(hwnd, "BUTTON", t!("Использовать", "Use", tw: "使用", zh: "使用"), 0x0001000b, USE);
        let remove = control(hwnd, "BUTTON", t!("Удалить", "Remove", tw: "移除", zh: "移除"), 0x0001000b, REMOVE);
        control(hwnd, "BUTTON", t!("Закрыть", "Close", tw: "關閉", zh: "关闭"), 0x0001000b, CLOSE);
        let exit = control(hwnd, "BUTTON", t!("Выход", "Exit", tw: "結束", zh: "退出"), 0x0001000b, EXIT);
        layout(hwnd);

        let initial_code = catalog::selection()
            .unwrap_or_else(catalog::suggested_default_language)
            .code
            .as_str();
        let index = catalog::languages()
            .iter()
            .position(|e| e.code == initial_code)
            .unwrap_or(0);
        fill_languages(language, index);

        let mut w = Window {
            hwnd,
            language,
            ui_language,
            detail,
            status,
            download,
            apply,
            remove,
            exit,
            downloading: false,
        };
        refresh(&mut w, false);
        Some(w)
    }
}

const LAYOUT: &[(usize, i32, i32, i32, i32)] = &[
    (UI_LANGUAGE, 500, 35, 176, 220),
    (LANGUAGE, 44, 158, 632, 260),
    (DETAIL, 44, 199, 632, 44),
    (STATUS, 67, 272, 609, 44),
    (DOWNLOAD, 24, 346, 136, 38),
    (USE, 170, 346, 136, 38),
    (REMOVE, 316, 346, 136, 38),
    (CLOSE, 488, 346, 96, 38),
    (EXIT, 596, 346, 100, 38),
];

pub(super) fn layout(hwnd: Handle) {
    let d = theme::dpi(hwnd);
    let f = theme::resources(d);
    for &(id, x, y, w, h) in LAYOUT {
        let child = unsafe { GetDlgItem(hwnd, id as i32) };
        if child == 0 {
            continue;
        }
        let s = |n| theme::scale(d, n);
        unsafe {
            SetWindowPos(child, 0, s(x), s(y), s(w), s(h), 0x0014);
            SendMessageW(
                child,
                0x0030,
                if id == DETAIL || id == STATUS { f.small } else { f.normal } as usize,
                1,
            );
            if [LANGUAGE, UI_LANGUAGE].contains(&id) {
                SendMessageW(child, 0x0153, 0, s(29) as isize);
                SendMessageW(child, 0x0153, usize::MAX, s(29) as isize);
            }
        }
    }
}
