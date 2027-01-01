//! The line the island shows for a copy (pure, tested).

use super::Content;

const G_COPY: &str = "\u{E8C8}";
const G_IMAGE: &str = "\u{EB9F}";
const G_FILE: &str = "\u{E8A5}";
const MAX_CHARS: usize = 80; // more than the island has room for: it cuts the line itself

/// The icon and the text, or nothing when there is nothing to read in the copy.
pub(super) fn line(c: &Content) -> Option<(&'static str, String)> {
    match c {
        Content::Text(s) => {
            let row = s.lines().map(str::trim).find(|l| !l.is_empty())?;
            Some((G_COPY, row.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_CHARS).collect()))
        }
        Content::Image { w, h, .. } => Some((G_IMAGE, format!("{w} × {}", h.abs()))), // a DIB kept top-down has a negative height
        Content::Files(paths) => {
            let first = paths.first()?.trim_end_matches(['\\', '/']);
            let name = first.rsplit(['\\', '/']).next().unwrap_or(first);
            Some((G_FILE, if paths.len() > 1 { format!("{name} +{}", paths.len() - 1) } else { name.into() }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Option<String> {
        line(&Content::Text(s.into())).map(|l| l.1)
    }

    #[test]
    fn a_text_is_its_first_row_with_something_in_it() {
        assert_eq!(text("\r\n  \n  привет\tмир  \nдальше").as_deref(), Some("привет мир"));
        assert_eq!(text(&"я".repeat(500)).unwrap().chars().count(), MAX_CHARS);
        assert_eq!(text(" \n\t"), None);
    }

    #[test]
    fn files_are_named_without_their_folder() {
        let files = |v: &[&str]| line(&Content::Files(v.iter().map(|s| s.to_string()).collect())).map(|l| l.1);
        assert_eq!(files(&["C:\\a\\отчёт.pdf"]).as_deref(), Some("отчёт.pdf"));
        assert_eq!(files(&["C:\\a\\b\\", "C:\\c", "C:\\d"]).as_deref(), Some("b +2"));
        assert_eq!(files(&["D:\\"]).as_deref(), Some("D:"));
        assert_eq!(files(&[]), None);
    }
}
