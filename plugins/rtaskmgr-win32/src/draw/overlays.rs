use crate::{app::*, ui::*};

impl App {
    pub fn draw_run_dialog(&self, g: &G, ui: &Ui, lay: &Lay) {
        if !ui.run {
            return;
        }
        let th = g.th;
        let p = lay.run_panel;
        // затемняем рабочую область: окно читается как модальное
        g.fill(lay.body, th.bg.lerp(Rgb(0, 0, 0), if th.dark { 0.45 } else { 0.10 }));
        g.round(p, g.dp(tok::diameter::GROUP), th.banner, th.contrast.then_some(th.text));
        g.text(R::new(p.l + g.dp(tok::space::PAGE), p.t + g.dp(tok::space::PANEL), p.r - g.dp(tok::space::PAGE), p.t + g.px(42.0)), t!("Запустить новую задачу", "Run new task", ar: "تشغيل مهمة جديدة", ja: "新しいタスクの実行", pt: "Executar nova tarefa", zh: "运行新任务", es: "Ejecutar nueva tarea", de: "Neuen Task ausführen", fr: "Exécuter une nouvelle tâche", tr: "Yeni görev çalıştır", tw: "執行新工作", uk: "Запустити нове завдання", pl: "Uruchom nowe zadanie"), Font::Section, th.text);
        g.text_right(lay.run_label, t!("Открыть:", "Open:", ar: "فتح:", ja: "開く:", pt: "Abrir:", zh: "打开:", es: "Abrir:", tw: "開啟：", uk: "Відкрити:", fr: "Ouvrir :", de: "Öffnen:", tr: "Aç:", pl: "Otwórz:"), Font::Ui, th.text);
        // рамка поля ввода: сам контрол лежит поверх неё (place_run_input)
        g.round(lay.run_input, g.dp(tok::diameter::CONTROL), th.field, th.contrast.then_some(th.text));
        let hint = R::new(lay.run_input.l, lay.run_input.b + g.px(6.0), p.r - g.dp(tok::space::PAGE), lay.run_ok.t - g.dp(tok::space::TIGHT));
        g.text_wrapped(hint, t!("Имя программы, папки, документа или веб-адреса", "A program, folder, document or web address", ar: "برنامج أو مجلد أو مستند أو عنوان ويب", ja: "プログラム、フォルダー、ドキュメント、または Web アドレス", pt: "Um programa, pasta, documento ou endereço web", zh: "程序、文件夹、文档或网址", es: "Un programa, carpeta, documento o dirección web", tw: "程式、資料夾、檔案或網址", uk: "Ім'я програми, теки, документа або вебадреси", fr: "Un programme, un dossier, un document ou une adresse web", de: "Ein Programm, Ordner, Dokument oder eine Webadresse", tr: "Program, klasör, belge veya web adresi", pl: "Program, folder, dokument lub adres internetowy"), Font::Small, th.dim);
        let buttons = [
            (lay.run_ok, t!("ОК", "OK", ar: "موافق", ja: "OK", pt: "OK", zh: "确定", es: "Aceptar", tw: "確定", uk: "ОК", de: "OK", pl: "OK"), Hit::RunOk, true),
            (lay.run_cancel, prompts::cancel(), Hit::RunCancel, false),
            (lay.run_browse, t!("Обзор…", "Browse…", ar: "استعراض…", ja: "参照…", pt: "Procurar…", zh: "浏览…", es: "Examinar…", tw: "瀏覽…", uk: "Огляд…", fr: "Parcourir…", de: "Durchsuchen…", tr: "Gözat…", pl: "Przeglądaj…"), Hit::RunBrowse, false),
        ];
        for (r, label, hit, primary) in buttons {
            let hov = ui.hit == hit;
            if primary {
                let bg = if hov { th.accent.lerp(th.text, tok::surface::OPTION_HOVER) } else { th.accent };
                g.round(r, g.dp(tok::diameter::CONTROL), bg, None);
                g.text_center(r, label, Font::Ui, th.on_accent.readable_on(bg));
            } else {
                let bg = if hov { th.field.lerp(th.text, tok::surface::OPTION_HOVER) } else { th.field };
                g.round(r, g.dp(tok::diameter::CONTROL), bg, th.contrast.then_some(th.text));
                g.text_center(r, label, Font::Ui, th.text);
            }
        }
    }

    pub fn draw_overlay(&self, g: &G, ui: &Ui, client: R) {
        let th = g.th;
        if let Some((text, (mx, my))) = &ui.tip {
            let w = (g.text_w(text, Font::Small) + g.px(26.0)).min(g.px(430.0));
            let h = g.wrap_h(text, Font::Small, w - g.dp(tok::space::PAGE)) + g.px(20.0);
            let mut x = mx + g.px(14.0);
            let mut y = my + g.px(20.0);
            if x + w > client.r {
                x = client.r - w - g.px(6.0);
            }
            if y + h > client.b {
                y = my - h - g.dp(tok::space::COMPACT);
            }
            let r = R::new(x, y, x + w, y + h);
            g.round(r, g.dp(tok::diameter::CONTROL), th.banner, Some(th.border));
            g.text_wrapped(R::new(r.l + g.dp(tok::space::CONTROL), r.t + g.dp(tok::space::COMPACT), r.r - g.dp(tok::space::CONTROL), r.b - g.dp(tok::space::COMPACT)), text, Font::Small, th.text);
        }
        if let Some((msg, _)) = &ui.toast {
            let pad = g.dp(tok::FORM_PAD);
            let w = (g.text_w(msg, Font::Ui) + 2 * pad).min(g.dp(tok::banner::WIDTH)).min(client.w() - 2 * pad);
            let h = g.wrap_h(msg, Font::Ui, w - 2 * pad) + 2 * g.dp(tok::space::CONTROL);
            let l = (client.w() - w) / 2;
            let r = R::new(l, client.b - pad - h, l + w, client.b - pad);
            g.round(r, g.dp(tok::diameter::GROUP), th.banner, Some(th.border));
            g.text_in(R::new(r.l + pad, r.t + g.dp(tok::space::CONTROL), r.r - pad, r.b), msg, Font::Ui, th.text, winapi::um::winuser::DT_CENTER | winapi::um::winuser::DT_WORDBREAK);
        }
    }
}

