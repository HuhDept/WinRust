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
            bottom: theme::scale(d, 610),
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
        let model = control(hwnd, "COMBOBOX", "", combo_style, MODEL);
        let language = control(hwnd, "COMBOBOX", "", combo_style, LANGUAGE);
        let ui_language = control(hwnd, "COMBOBOX", "", combo_style, UI_LANGUAGE);
        let provider = control(hwnd, "COMBOBOX", "", combo_style, PROVIDER);
        for h in [model, language, ui_language, provider] {
            theme::dark_control(h);
        }
        for label in ui_language::labels() { add(ui_language, label); }
        send(ui_language, CB_SETCURSEL, ui_language::choice(), 0);
        let mirror = control(hwnd, "EDIT", "", 0x00010080, MIRROR);
        let alt_mirror = control(hwnd, "EDIT", "", 0x00010080, ALT_MIRROR);
        for h in [mirror, alt_mirror] {
            send(h, 0x00c5, 2048, 0);
        }
        let detail = control(hwnd, "STATIC", "", 0, DETAIL);
        let status = control(hwnd, "STATIC", "", 0, STATUS);
        let download = control(hwnd, "BUTTON", t!("Скачать", "Download", tw: "下載", zh: "下载"), 0x0001000b, DOWNLOAD);
        let apply = control(hwnd, "BUTTON", t!("Использовать", "Use", tw: "使用", zh: "使用"), 0x0001000b, USE);
        control(hwnd, "BUTTON", "Hugging Face…", 0x0001000b, HF);
        control(hwnd, "BUTTON", t!("Закрыть", "Close", tw: "關閉", zh: "关闭"), 0x0001000b, CLOSE);
        let exit = control(hwnd, "BUTTON", t!("Выход", "Exit", tw: "結束", zh: "退出"), 0x0001000b, EXIT);
        layout(hwnd);
        let index = catalog::selection()
            .and_then(|(m, _)| catalog::MODELS.iter().position(|v| v.id == m.id))
            .unwrap_or(0);
        fill_models(model, index);
        let config = providers::Config::load();
        for label in providers::labels() {
            add(provider, label);
        }
        send(provider, CB_SETCURSEL, config.index, 0);
        set(mirror, &config.alhoster);
        set(alt_mirror, &config.alt_hoster);
        let mut w = Window {
            hwnd,
            model,
            language,
            ui_language,
            provider,
            mirror,
            alt_mirror,
            detail,
            status,
            download,
            apply,
            exit,
            languages: Vec::new(),
            downloading: false,
        };
        refresh(&mut w, true);
        Some(w)
    }
}

const LAYOUT: &[(usize, i32, i32, i32, i32)] = &[
    (UI_LANGUAGE, 500, 35, 176, 220),
    (MODEL, 44, 158, 405, 260),
    (LANGUAGE, 467, 158, 209, 220),
    (DETAIL, 44, 199, 632, 40),
    (PROVIDER, 44, 316, 632, 220),
    (MIRROR, 54, 373, 612, 25),
    (ALT_MIRROR, 54, 428, 612, 25),
    (STATUS, 67, 486, 609, 44),
    (DOWNLOAD, 24, 551, 142, 38),
    (USE, 176, 551, 154, 38),
    (HF, 340, 551, 140, 38),
    (CLOSE, 490, 551, 94, 38),
    (EXIT, 596, 551, 100, 38),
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
                if id == DETAIL || id == STATUS {
                    f.small
                } else {
                    f.normal
                } as usize,
                1,
            );
            if [MODEL, LANGUAGE, PROVIDER, UI_LANGUAGE].contains(&id) {
                SendMessageW(child, 0x0153, 0, s(29) as isize);
                SendMessageW(child, 0x0153, usize::MAX, s(29) as isize);
            }
        }
    }
}
