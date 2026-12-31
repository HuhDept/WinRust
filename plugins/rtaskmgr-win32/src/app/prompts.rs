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
    tr!("rtaskmgr.cancel")
}

fn prompt(heading: &str, body: &str, primary: &str, tray: bool) -> DialogSpec {
    let mut buttons = vec![DialogButton::new(BTN_PRIMARY, primary, Some(if tray { Tone::Accent } else { Tone::Danger }))];
    if tray {
        let exit = tr!("rtaskmgr.exit_2");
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
        let label = tr!("rtaskmgr.continue");
        let heading = page_title(self.ui.borrow().page);
        self.ask(prompt(heading, text, label, false)) == BTN_PRIMARY
    }

    /// The first close: keep running in the tray, or quit? `None` = cancelled, the window stays.
    pub fn ask_tray(&self) -> Option<bool> {
        let text = tr!("rtaskmgr.keep_task_manager_running_in_the_tray_wh");
        let to_tray = self.tray_choice(text)?;
        {
            let mut d = self.data.borrow_mut();
            d.cfg.to_tray = to_tray;
            d.cfg.tray_asked = true;
        }
        Some(to_tray)
    }

    fn tray_choice(&self, text: &str) -> Option<bool> {
        let label = tr!("rtaskmgr.keep_in_tray");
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
