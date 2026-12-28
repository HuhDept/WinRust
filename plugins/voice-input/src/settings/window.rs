use super::*;

pub(super) unsafe fn create() -> Option<Window> {
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let class = wide("WinRustVoiceSettings");
        let c = Class {
            style: 0,
            proc: Some(wnd),
            cls_extra: 0,
            wnd_extra: 0,
            instance: inst,
            icon: application_icon(inst),
            cursor: 0,
            background: 0,
            menu: std::ptr::null(),
            name: class.as_ptr(),
        };
        RegisterClassW(&c);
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
            wide(t!("Voice Input — настройки", "Voice Input — settings", tw: "語音輸入 — 設定")).as_ptr(),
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
        for label in ["WinRust", "Русский", "English (US)"] { add(ui_language, label); }
        send(ui_language, CB_SETCURSEL, ui_language::choice(), 0);
        let mirror = control(hwnd, "EDIT", "", 0x00010080, MIRROR);
        let alt_mirror = control(hwnd, "EDIT", "", 0x00010080, ALT_MIRROR);
        for h in [mirror, alt_mirror] {
            send(h, 0x00c5, 2048, 0);
        }
        let detail = control(hwnd, "STATIC", "", 0, DETAIL);
        let status = control(hwnd, "STATIC", "", 0, STATUS);
        let download = control(hwnd, "BUTTON", t!("Скачать", "Download", tw: "下載"), 0x0001000b, DOWNLOAD);
        let apply = control(hwnd, "BUTTON", t!("Использовать", "Use", tw: "使用"), 0x0001000b, USE);
        control(hwnd, "BUTTON", t!("Закрыть", "Close", tw: "關閉"), 0x0001000b, CLOSE);
        let exit = control(hwnd, "BUTTON", t!("Выход", "Exit", tw: "結束"), 0x0001000b, EXIT);
        layout(hwnd);
        for m in catalog::MODELS {
            add(
                model,
                &format!(
                    "Vosk {} · {:.1} MB",
                    m.id,
                    m.file.bytes as f64 / 1_000_000.0
                ),
            );
        }
        let index = catalog::selection()
            .and_then(|(m, _)| catalog::MODELS.iter().position(|v| v.id == m.id))
            .unwrap_or(0);
        send(model, CB_SETCURSEL, index, 0);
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
