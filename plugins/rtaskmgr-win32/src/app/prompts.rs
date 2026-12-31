//! Use the shared modal painter, but keep Task Manager's light/dark override.
use super::*;
use winrust_common::dialog::{self, ButtonLayout, DialogButton, DialogSpec, DialogTheme, Tone, BTN_CANCEL, BTN_PRIMARY, BTN_SECONDARY};

fn appearance(t: Theme) -> DialogTheme {
    DialogTheme {
        bg: t.bg.c(), card: t.field.c(), sep: t.border.c(), hover: t.hover.c(),
        accent: t.accent.c(), fg: t.text.c(), dim: t.dim.c(), light: !t.dark,
        square: t.square, glass: false, glows: None, accent_primary_buttons: true, use_style_backdrop: false,
    }
}

pub(crate) fn cancel() -> &'static str {
    t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消", cs: "Zrušit", es: "Cancelar", de: "Abbrechen", fr: "Annuler", tr: "İptal", tw: "取消", ko: "취소", uk: "Скасувати", ar: "إلغاء", pl: "Anuluj")
}

fn prompt(heading: &str, body: &str, primary: &str, tray: bool) -> DialogSpec {
    let mut buttons = vec![DialogButton::new(BTN_PRIMARY, primary, Some(if tray { Tone::Accent } else { Tone::Danger }))];
    if tray {
        let exit = t!("Выход", "Exit", ja: "終了", pt: "Sair", zh: "退出", cs: "Ukončit", es: "Salir", de: "Beenden", fr: "Quitter", tr: "Çıkış", tw: "結束", ko: "종료", uk: "Вихід", ar: "خروج", pl: "Zakończ");
        buttons.push(DialogButton::new(BTN_SECONDARY, exit, None));
    }
    buttons.push(DialogButton::new(BTN_CANCEL, cancel(), None));
    DialogSpec {
        title: frame::title_text().into(), brand: frame::title_text().into(),
        heading: heading.into(), body: body.into(), bullets: vec![],
        icon: if tray { "\u{E9D9}" } else { "\u{E7BA}" },
        icon_tone: if tray { Tone::Accent } else { Tone::Warn },
        layout: ButtonLayout::Row, default_id: BTN_CANCEL, buttons,
    }
}

impl App {
    fn ask(&self, spec: DialogSpec) -> i32 {
        let Some(hwnd) = self.win.handle.hwnd() else { return BTN_CANCEL };
        let theme = appearance(self.ui.borrow().th);
        dialog::ask_with_theme(hwnd.cast(), &spec, Some(theme))
    }

    pub(super) fn confirm(&self, text: &str) -> bool {
        let label = t!("Продолжить", "Continue", ja: "続行", pt: "Continuar", zh: "继续", cs: "Pokračovat", es: "Continuar", de: "Fortfahren", fr: "Continuer", tr: "Devam et", tw: "繼續", ko: "계속", uk: "Продовжити", ar: "متابعة", pl: "Kontynuuj");
        let heading = page_title(self.ui.borrow().page);
        self.ask(prompt(heading, text, label, false)) == BTN_PRIMARY
    }

    /// The first close: keep running in the tray, or quit? `None` = cancelled, the window stays.
    pub fn ask_tray(&self) -> Option<bool> {
        let text = t!(
            "Оставить диспетчер задач работать в трее при закрытии окна?\n\nВ трее он продолжает собирать историю и применять правила. Изменить это можно в настройках или в меню значка в трее.",
            "Keep Task Manager running in the tray when you close the window?\n\nIn the tray it keeps collecting history and applying rules. You can change this later in Settings or in the tray icon's menu.", ar: "هل تبقي إدارة المهام تعمل في علبة النظام عند إغلاق النافذة؟\n\nفي علبة النظام تواصل جمع السجل وتطبيق القواعد. يمكنك تغيير هذا لاحقًا في الإعدادات أو في قائمة أيقونة علبة النظام.",
            ja: "ウィンドウを閉じたときにタスク マネージャーをトレイで動作させたままにしますか?\n\nトレイでは履歴の収集とルールの適用を続けます。この設定は後で [設定] またはトレイ アイコンのメニューで変更できます。",
            pt: "Manter o Gerenciador de Tarefas em execução na bandeja ao fechar a janela?\n\nNa bandeja ele continua coletando o histórico e aplicando as regras. Você pode mudar isso depois em Configurações ou no menu do ícone da bandeja.",
            zh: "关闭窗口时让任务管理器继续在托盘中运行吗？\n\n在托盘中它会继续收集历史记录并执行规则。以后可以在设置或托盘图标的菜单中更改。", es: "¿Mantener el Administrador de tareas en la bandeja al cerrar la ventana?\n\nEn la bandeja sigue guardando el historial y aplicando las reglas. Puedes cambiarlo después en Configuración o en el menú del icono de la bandeja.", de: "Task-Manager im Infobereich weiterlaufen lassen, wenn Sie das Fenster schließen?\n\nIm Infobereich sammelt er weiter den Verlauf und wendet Regeln an. Sie können das später in den Einstellungen oder im Menü des Symbols im Infobereich ändern.", fr: "Garder le Gestionnaire des tâches actif dans la zone de notification après la fermeture de la fenêtre ?\n\nDans la zone de notification, il continue à collecter l’historique et à appliquer les règles. Vous pourrez modifier ce choix plus tard dans Paramètres ou dans le menu de l’icône de notification.", tr: "Pencereyi kapattığında Görev Yöneticisi tepside çalışmaya devam etsin mi?\n\nTepside geçmiş toplamayı ve kuralları uygulamayı sürdürür. Bunu sonra Ayarlar'dan veya tepsi simgesinin menüsünden değiştirebilirsin.", tw: "關閉視窗時，讓工作管理員繼續在系統匣中執行嗎？\n\n在系統匣中它會持續收集歷程記錄並套用規則。您之後可於「設定」或系統匣圖示的右鍵選單中變更此選項。", uk: "Залишити Диспетчер завдань працювати в треї після закриття вікна?\n\nУ треї він продовжує збирати історію та застосовувати правила. Змінити це можна в параметрах або в меню значка в треї.", pl: "Czy po zamknięciu okna Menedżer zadań ma dalej działać w zasobniku?\n\nW zasobniku nadal zbiera historię i stosuje reguły. Możesz to później zmienić w Ustawieniach lub w menu ikony w zasobniku."
        );
        let to_tray = self.tray_choice(text)?;
        {
            let mut d = self.data.borrow_mut();
            d.cfg.to_tray = to_tray;
            d.cfg.tray_asked = true;
        }
        Some(to_tray)
    }

    fn tray_choice(&self, text: &str) -> Option<bool> {
        let label = t!("Оставить в трее", "Keep in tray", ja: "トレイに残す", pt: "Manter na bandeja", zh: "保留在托盘", cs: "Ponechat v oznamovací oblasti", es: "Mantener en la bandeja", de: "Im Infobereich behalten", fr: "Garder dans la zone de notification", tr: "Tepside tut", tw: "保留在系統匣", ko: "트레이에 유지", uk: "Залишити в треї", ar: "إبقاء في علبة النظام", pl: "Pozostaw w zasobniku");
        let (heading, body) = text.split_once("\n\n").unwrap_or((text, ""));
        match self.ask(prompt(heading, body, label, true)) {
            BTN_PRIMARY => Some(true),
            BTN_SECONDARY => Some(false),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_without_a_focused_button_cancels_both_prompts() {
        for tray in [false, true] {
            let spec = prompt("Title", "Body", "Go", tray);
            assert_eq!(spec.buttons.len(), if tray { 3 } else { 2 });
            assert_eq!(dialog::answer(1, 0, spec.default_id), BTN_CANCEL);
            assert_eq!(dialog::answer(1, BTN_PRIMARY, spec.default_id), BTN_PRIMARY);
        }
    }
}
