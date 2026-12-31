//! Clock right-click menu and shared string/plural helpers for `appmenu`.

use super::*;

pub(crate) fn wstr_of(w: &[u16]) -> String {
    String::from_utf16_lossy(&w[..w.iter().position(|&c| c == 0).unwrap_or(w.len())])
}

/// "1 окно", "3 окна", "5 окон"; "1 window", "2 windows"; "3 个窗口" (no plural in Chinese).
pub(crate) fn windows_ru(n: usize) -> String {
    use i18n::{Lang, plural::{PluralForm, category}};
    let lang = lang!();
    let form = category(lang, n as u64);
    let w = match lang {
        Lang::En | Lang::Cs => if n == 1 { "window" } else { "windows" },
        Lang::Pt => if n == 1 { "janela" } else { "janelas" },
        Lang::Ja => "ウィンドウ",
        Lang::Zh => "个窗口",
        Lang::ZhTw => "個視窗",
        Lang::Tr => "pencere",
        Lang::Ko => "개 창",
        Lang::Fr => if n == 1 { "fenêtre" } else { "fenêtres" },
        Lang::De => "Fenster",
        Lang::Es => if n == 1 { "ventana" } else { "ventanas" },
        Lang::Ca => if n == 1 { "finestra" } else { "finestres" },
        Lang::Ru => match form {
            PluralForm::One => "окно",
            PluralForm::Few => "окна",
            _ => "окон",
        },
        Lang::Uk => match form {
            PluralForm::One => "вікно",
            PluralForm::Few => "вікна",
            _ => "вікон",
        },
        Lang::Pl => match form {
            PluralForm::One => "okno",
            PluralForm::Few => "okna",
            _ => "okien",
        },
        Lang::Id => "jendela",
        Lang::Nl => if n == 1 { "venster" } else { "vensters" },
        Lang::It => if n == 1 { "finestra" } else { "finestre" },
        Lang::Lo => "ໜ້າຕ່າງ",
        Lang::Ar => return windows_ar(n),
    };
    format!("{n} {w}")
}

/// One and two are said by the noun itself, so Arabic drops the digit for them.
fn windows_ar(n: usize) -> String {
    use i18n::{Lang, plural::{PluralForm, category}};
    let w = match category(Lang::Ar, n as u64) {
        PluralForm::One => return "نافذة واحدة".into(),
        PluralForm::Two => return "نافذتان".into(),
        PluralForm::Few => "نوافذ",
        PluralForm::Many => "نافذةً",
        PluralForm::Zero | PluralForm::Other => "نافذة",
    };
    format!("{n} {w}")
}

/// Right-click menu of the clock: the date and time and the notification settings (#126), opening at screen x `cx`.
pub(crate) unsafe fn clock_menu(cx: i32) {
    let mut items = vec![
        fly::MItem::new(tr!("topbar.adjust_date_and_time")),
        fly::MItem::new(tr!("topbar.notification_settings")),
    ];
    if !mac() {
        items.push(fly::MItem::new(tr!("topbar.show_seconds")).on(settings::clock_format::seconds()));
    }
    fly::menu(cx, None, items, |i| {
        if i == 0 {
            // the classic applet opens at once with or without Explorer; the Settings page needs Explorer started first
            let _ = Command::new("control.exe").arg("timedate.cpl").creation_flags(NO_WINDOW).spawn();
        } else if i == 2 {
            toggle_seconds();
        } else {
            open(&wide("ms-settings:notifications"));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::windows_ar;

    #[test]
    fn arabic_one_and_two_windows_have_no_digit() {
        assert_eq!(windows_ar(1), "نافذة واحدة");
        assert_eq!(windows_ar(2), "نافذتان");
        assert_eq!(windows_ar(3), "3 نوافذ");
        assert_eq!(windows_ar(11), "11 نافذةً");
        assert_eq!(windows_ar(100), "100 نافذة");
    }
}
