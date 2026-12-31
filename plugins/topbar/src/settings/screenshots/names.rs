//! Simple file names use the same template as the advanced text editor and the capture path.
use super::*;

const STYLES: [&str; 3] = ["%Y-%m-%d %H-%M-%S", "%Y%m%d_%H%M%S", "%window %Y-%m-%d %H-%M-%S"];

/// Only split the literal prefix. Keep any custom placeholders and escaped percent signs intact.
fn parts(name: &str) -> (String, &str) {
    let name = if name.is_empty() { shotcfg::DEFAULT_NAME } else { name };
    let mut rest = name;
    while let Some((_, tail)) = rest.split_once('%') {
        if let Some(next) = tail.strip_prefix('%') {
            rest = next;
        } else {
            let cut = name.len() - tail.len() - 1;
            return (name[..cut].replace("%%", "%"), &name[cut..]);
        }
    }
    (name.replace("%%", "%"), "")
}

fn template(prefix: &str, suffix: &str) -> String {
    let mut result = prefix.replace('%', "%%");
    result.push_str(suffix);
    result
}

fn save(prefix: &str, suffix: &str) -> Result<(), String> {
    let name = template(prefix, suffix);
    let error = || tr!("topbar.could_not_save_screenshot_settings").to_string();
    let text = shot_text().ok_or_else(error)?;
    winrust_common::user_fs::write(shot::cfg_file(), shotcfg::with_line(&text, "name", &name)).map_err(|_| error())
}

pub(in crate::settings) fn save_prefix(prefix: &str) -> Result<(), String> {
    save(prefix, parts(&shot::cfg().name).1)
}

pub(super) unsafe fn rows(rows: &mut Vec<Row>, name: &str) {
    let (mut prefix, suffix) = parts(name);
    let mut t: SYSTEMTIME = zeroed();
    GetLocalTime(&mut t);
    let date = [t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond];
    let ext = ["png", "jpg", "webp"][crate::opt(Opt::ShotFormat).min(2) as usize];
    rows.push(head(tr!("topbar.screenshot_file_name")));
    for style in STYLES {
        let current = prefix.clone();
        rows.push(radio(shotcfg::file_name(style, date, "WinRust"), style == suffix, move || {
            let _ = save(&current, style);
        }));
    }
    let editing = FIELD.with_borrow(|f| {
        f.as_ref().filter(|f| f.mode == FieldMode::ShotPrefix).map(|f| (f.line.text.clone(), f.error.clone()))
    });
    if let Some((text, error)) = editing {
        prefix = text;
        let hint = if error.is_empty() { tr!("topbar.enter_save_esc_cancel_2").to_string() } else { error };
        rows.push(Row::new(prefix.clone(), Kind::Field, |_| {}).hint(hint));
    } else {
        let edit = prefix.clone();
        rows.push(Row::new(tr!("topbar.file_name_prefix"), Kind::Action, move |_| open_field(FieldMode::ShotPrefix, edit.clone())).hint(&prefix));
    }
    let example = shotcfg::file_name(&template(&prefix, suffix), date, "WinRust");
    rows.push(Row::new(format!("{example}.{ext}"), Kind::Note, |_| {}));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_follows_the_open_prefix_editor() {
        open_field(FieldMode::ShotPrefix, "旧".into());
        FIELD.with_borrow_mut(|f| {
            let line = &mut f.as_mut().unwrap().line;
            for unit in "新% ".encode_utf16() {
                line.character(unit, 60);
            }
        });
        let mut page = Vec::new();
        unsafe { rows(&mut page, "旧%window"); }
        FIELD.take();
        assert!(page.iter().any(|r| matches!(r.kind, Kind::Field) && r.label == "新% "));
        assert!(page.last().unwrap().label.starts_with("新% WinRust."));
    }

    #[test]
    fn editing_a_prefix_keeps_placeholders_and_treats_percent_as_text() {
        let (prefix, suffix) = parts("");
        assert_eq!(template(&prefix, suffix), shotcfg::DEFAULT_NAME);
        let name = template("100% ", "%window-%H");
        assert_eq!(parts(&name), ("100% ".into(), "%window-%H"));
        assert_eq!(shotcfg::file_name(&name, [2026, 12, 24, 9, 0, 0], "Editor"), "100% Editor-09");
        assert_eq!(parts("literal").1, "");
        assert_eq!(parts(STYLES[1]).0, "");
    }
}
