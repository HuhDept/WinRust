//! topbar: short-lived CLI modes of `run()` (`--activate`, `--restore`, `--shot`, `--clip`, `--preview`, `--end-app`, `--edit`).
//! Returns `true` when a mode ran (the caller then exits); the bar itself is in `main_bar`.

use super::super::*;
use super::{init_dpi_awareness, main_bar_scale, run_priority_loop};

pub(super) unsafe fn try_cli_modes() -> bool {
    // `topbar --activate <app id>`: the short-lived helper of an elevated bar (see activate_app); no bar, no hooks
    let argv: Vec<String> = winrust_common::launch::args().collect();
    if let Some(id) = activate_request(&argv) {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        std::process::exit(if activate_here(id) { 0 } else { 1 }); // the exit code tells whether the app started
    }
    if winrust_common::launch::args().any(|a| a == "--restore") {
        show_taskbar(saved_taskbar_state().unwrap_or(ABS_ALWAYSONTOP as usize));
        forget_taskbar_state();
        barmon::apply();
        let [l, t, r, b] = barmon::rect();
        set_work_area(RECT { left: l, top: t, right: r, bottom: b }); // a killed bar's reserved strip
        second::restore_work_areas();
        announce(); // a killed bar took its tray icons with it; apps re-register with explorer
        return true;
    }
    if let Some(file) = winrust_common::launch::args().skip_while(|a| a != "--edit").nth(1) {
        shot::edit(std::path::Path::new(&file)); // a picture in the editor a screenshot's notice opens
        return true;
    }
    if winrust_common::launch::args().any(|a| a == "--shot") {
        init_dpi_awareness();
        barmon::apply();
        let s = main_bar_scale();
        SCALE.set(s);
        SCALE_BITS.store(s.to_bits(), Relaxed);
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, null_mut());
        screenshot();
        return true;
    }
    // `topbar --clip [video]`: the clipper of Win+Shift+S without a bar, until it and a recording it started are done
    if winrust_common::launch::args().any(|a| a == "--clip") {
        SetProcessDPIAware();
        winrust_common::style::load_private_fonts();
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, null_mut());
        clip::run(winrust_common::launch::args().any(|a| a == "video"));
        while rec::running() {
            thread::sleep(std::time::Duration::from_millis(50));
        }
        return true;
    }
    // `topbar --preview quick|wifi|start|menu|lang|month|settings`: one flyout (or the settings window) on its own (no bar, no hooks),
    // to look at a style change (`month`: the calendar the island's date opens); the process is closed by hand
    // `topbar --end-app <window handle> [dry]`: what "End process" does for that window's app, without a bar (to
    // check it on a window made for the test); with `dry` it only lists the processes in the trace file
    if let Some(h) = winrust_common::launch::args().skip_while(|a| a != "--end-app").nth(1).and_then(|h| h.parse::<isize>().ok()) {
        end_app(&[h as HWND], winrust_common::launch::args().any(|a| a == "dry"));
        return true;
    }
    if let Some(p) = winrust_common::launch::args().skip_while(|a| a != "--preview").nth(1) {
        init_dpi_awareness();
        barmon::apply();
        let s = main_bar_scale();
        SCALE.set(s);
        SCALE_BITS.store(s.to_bits(), Relaxed);
        let catalog = (p == "start").then(|| thread::Builder::new().spawn(fly::load_apps));
        winrust_common::style::load_private_fonts();
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, null_mut());
        fly::init(GetModuleHandleW(null()));
        fly::PREVIEW.store(true, Relaxed);
        // as the running bar sees it, so the tiles that depend on it look the same: its own tray host window is not Explorer's
        let pid = |h: HWND| {
            let mut p = 0;
            GetWindowThreadProcessId(h, &mut p);
            p
        };
        let (bar, class) = (FindWindowW(wide("topbar").as_ptr(), null()), wide("Shell_TrayWnd"));
        let mut h = null_mut();
        EXPLORER_UP.store(
            loop {
                h = FindWindowExW(null_mut(), h, class.as_ptr(), null());
                if h.is_null() || bar.is_null() || pid(h) != pid(bar) {
                    break !h.is_null();
                }
            },
            Relaxed,
        );
        if let Some(file) = std::env::var_os("OXID_PREVIEW_SHOT") {
            let _ = liquid::PICTURE.set(file.into());
        }
        if p == "settings" {
            settings::bar_settings();
        } else if p == "menu" {
            // an app button's menu with three windows, laid out like app_menu's; nothing in it acts
            let row = |t: &str| fly::MItem::new(t).closable();
            let items = vec![
                row("README.md - Notepad"),
                row("notes.txt - Notepad"),
                row("todo.txt - Notepad"),
                fly::MItem::new(t!("Новое окно", "New window", ja: "新しいウィンドウ", pt: "Nova janela", zh: "新建窗口", es: "Nueva ventana", de: "Neues Fenster", fr: "Nouvelle fenêtre", tr: "Yeni pencere", tw: "開啟新視窗", uk: "Нове вікно")).sep(),
                fly::MItem::new(t!("Завершить процесс", "End process", ja: "プロセスを終了", pt: "Finalizar processo", zh: "结束进程", es: "Finalizar proceso", de: "Prozess beenden", fr: "Terminer le processus", tr: "İşlemi sonlandır", tw: "結束處理程序", uk: "Завершити процес", cs: "Ukončit proces", ko: "프로세스 종료")).danger().sep(),
                fly::MItem::new(t!("Закрыть все окна", "Close all windows", ja: "すべてのウィンドウを閉じる", pt: "Fechar todas as janelas", zh: "关闭所有窗口", es: "Cerrar todas las ventanas", de: "Alle Fenster schließen", fr: "Fermer toutes les fenêtres", tr: "Tüm pencereleri kapat", tw: "關閉所有視窗", uk: "Закрити всі вікна", cs: "Zavřít všechna okna", ko: "모든 창 닫기")).hint("Alt+F4"),
            ];
            let sub = tf!("Запущено · {}", "Running · {}", ja: "実行中 · {}", pt: "Em execução · {}", zh: "运行中 · {}", es: "En ejecución · {}", de: "Aktiv · {}", fr: "En cours · {}", tr: "Çalışıyor · {}", tw: "執行中 · {}", uk: "Запущено · {}", windows_ru(3));
            fly::menu(barmon::width() / 2, Some((null_mut(), "\u{E8A5}", "Notepad".into(), sub)), items, |_| {});
            fly::menu_closer(|_| {});
        } else if p == "lang" {
            lang::preview_picker();
        } else if p == "month" {
            fly::toggle_month(barmon::left() + barmon::width() / 2, barmon::top() + sc(40));
        } else if p == "start" {
            fly::preview_start(catalog.and_then(|r| r.ok()));
            if let Ok(q) = std::env::var("OXID_PREVIEW_TYPE") {
                fly::preview_type(&q); // as if this had been typed into the search
            }
        } else {
            fly::toggle(match p.as_str() { "wifi" => fly::Kind::Wifi, "bt" => fly::Kind::Bt, _ => fly::Kind::Quick });
        }
        run_priority_loop(|msg| fly::start_admin_key(msg));
        return true;
    }
    false
}
