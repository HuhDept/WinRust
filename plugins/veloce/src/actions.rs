//! The launcher as a command bar, step 4: Tab on a row lists what can be done with it. Enter runs the first (open),
//! as before; Tab shows the rest, arrows pick one, Enter runs it, and Esc, Backspace, Shift+Tab or typing goes back to
//! the results. Which actions a row gets is pure and tested here; running them is `popup.rs`.

/// One thing to do with a launcher row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Open,
    OpenWith,
    RunAsAdmin,
    ShowInFolder,
    CopyPath,
    Pin,
    Unpin,
}

/// What is known about a row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Subject {
    /// A file from the search (not an app of the Start menu).
    pub file: bool,
    /// Its path on disk, when it has one (a Store app has none).
    pub path: Option<String>,
    /// Whether it is on the dock; `None` when it cannot be pinned.
    pub pinned: Option<bool>,
}

/// Files that start as programs, so "Run as administrator" makes sense.
fn runs(path: &str) -> bool {
    let l = path.to_ascii_lowercase();
    [".exe", ".lnk", ".bat", ".cmd", ".msc", ".ps1"].iter().any(|e| l.ends_with(e))
}

/// The actions of a row, the one Enter runs first.
pub fn of(s: &Subject) -> Vec<Act> {
    let mut v = vec![Act::Open];
    let path = s.path.as_deref().filter(|p| !p.is_empty());
    let folder = path.is_some_and(|p| p.ends_with('\\') || std::path::Path::new(p).extension().is_none() && s.file && !runs(p));
    if s.file && path.is_some() && !folder && !path.is_some_and(runs) {
        v.push(Act::OpenWith);
    }
    if path.is_some_and(runs) {
        v.push(Act::RunAsAdmin);
    }
    match s.pinned {
        Some(true) => v.push(Act::Unpin),
        Some(false) => v.push(Act::Pin),
        None => {}
    }
    if path.is_some() {
        v.push(Act::ShowInFolder);
        v.push(Act::CopyPath);
    }
    v
}

/// The icon (Segoe Fluent Icons) of an action.
pub fn glyph(a: Act) -> char {
    match a {
        Act::Open => '\u{E8A7}',
        Act::OpenWith => '\u{E7AC}',
        Act::RunAsAdmin => '\u{E7EF}',
        Act::ShowInFolder => '\u{E838}',
        Act::CopyPath => '\u{E8C8}',
        Act::Pin => '\u{E718}',
        Act::Unpin => '\u{E77A}',
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(file: bool, path: Option<&str>, pinned: Option<bool>) -> Subject {
        Subject { file, path: path.map(String::from), pinned }
    }

    #[test]
    fn a_document_opens_with_and_shows_in_its_folder() {
        assert_eq!(of(&sub(true, Some(r"C:\Docs\report.docx"), None)), [Act::Open, Act::OpenWith, Act::ShowInFolder, Act::CopyPath]);
    }

    #[test]
    fn a_program_runs_as_administrator_and_pins() {
        assert_eq!(
            of(&sub(true, Some(r"D:\Tools\putty.exe"), Some(false))),
            [Act::Open, Act::RunAsAdmin, Act::Pin, Act::ShowInFolder, Act::CopyPath]
        );
        assert_eq!(
            of(&sub(false, Some(r"C:\Start Menu\Programs\Code.lnk"), Some(true))),
            [Act::Open, Act::RunAsAdmin, Act::Unpin, Act::ShowInFolder, Act::CopyPath]
        );
    }

    #[test]
    fn a_store_app_only_opens_and_pins() {
        assert_eq!(of(&sub(false, None, Some(false))), [Act::Open, Act::Pin]);
    }

    #[test]
    fn a_folder_is_not_opened_with() {
        assert_eq!(of(&sub(true, Some(r"D:\Work"), None)), [Act::Open, Act::ShowInFolder, Act::CopyPath]);
    }
}
