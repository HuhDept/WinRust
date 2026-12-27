//! An update ends the folder windows. Each writes down its tabs when it is told so, and the windows come back with them:
//! the first one started without a folder takes one of those lists and starts the next window. Nothing is written otherwise.
use super::*;
use std::time::Duration;

/// `ENDSESSION_CLOSEAPP`: this program is to be replaced, the session goes on.
pub(crate) const CLOSEAPP: LPARAM = 1;

/// A list older than this belongs to an update after which no window was opened: those tabs are no longer expected.
const FRESH: Duration = Duration::from_secs(600);

fn folder() -> PathBuf { mixed_marker().with_file_name("kept-tabs") }

/// A line for each tab, `*` before the one in front.
fn to_text(tabs: &[PathBuf], active: usize) -> String {
    tabs.iter().enumerate().map(|(i, d)| format!("{}{}\n", if i == active { '*' } else { ' ' }, d.display())).collect()
}

fn from_text(s: &str) -> Option<(Vec<PathBuf>, usize)> {
    let lines: Vec<(bool, &str)> = s.lines().filter_map(|l| Some((l.starts_with('*'), l.strip_prefix(['*', ' '])?))).filter(|(_, d)| !d.is_empty()).collect();
    let active = lines.iter().position(|(front, _)| *front).unwrap_or(0);
    (!lines.is_empty()).then(|| (lines.into_iter().map(|(_, d)| d.into()).collect(), active))
}

/// This window is about to be ended for an update.
pub(crate) fn keep(h: HWND) {
    save_place(h);
    let text = ST.with_borrow(|st| to_text(&st.tabs.iter().map(|t| t.dir.clone()).collect::<Vec<_>>(), st.active));
    let _ = fs::create_dir_all(folder());
    let _ = fs::write(folder().join(format!("{}.txt", std::process::id())), text);
}

/// The lists in `at` no window has taken yet; those that are too old go.
fn lists(at: &Path) -> Vec<PathBuf> {
    let Ok(files) = fs::read_dir(at) else { return vec![] };
    let mut v: Vec<PathBuf> = files.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "txt")).collect();
    v.retain(|p| {
        let fresh = fs::metadata(p).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|d| d < FRESH));
        if !fresh { let _ = fs::remove_file(p); }
        fresh
    });
    v
}

/// Takes one list. Two windows starting at once never get the same: only one of them can rename the file.
fn take(at: &Path) -> Option<(Vec<PathBuf>, usize)> {
    lists(at).into_iter().find_map(|p| {
        let mine = p.with_extension("taken");
        fs::rename(&p, &mine).ok()?;
        let text = fs::read_to_string(&mine);
        let _ = fs::remove_file(&mine);
        from_text(&text.ok()?)
    })
}

/// Whether this start is for no folder in particular: one with a folder shows that folder and leaves the lists alone.
fn no_folder_asked() -> bool { startup::start_args().all(|a| a == "--new-window") }

/// This start is to be a window of its own, though all folders share one.
pub(crate) fn waiting() -> bool { no_folder_asked() && !lists(&folder()).is_empty() }

/// Gives this new window the tabs of one that an update ended; returns the folder to show.
pub(crate) fn bring() -> Option<PathBuf> {
    if !no_folder_asked() { return None; }
    let (tabs, active) = take(&folder())?;
    if lists(&folder()).is_empty() { let _ = fs::remove_dir(folder()); } else { let _ = tabs::new_window(Path::new("")); }
    let dir = tabs[active].clone();
    ST.with_borrow_mut(|st| { st.tabs = tabs.into_iter().map(Tab::new).collect(); st.active = active; });
    Some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_gives_the_same_tabs_and_the_one_in_front() {
        let tabs: Vec<PathBuf> = vec![r"C:\a".into(), r"C:\b ü".into(), crate::home::HOME.into()];
        for active in 0..tabs.len() { assert_eq!(from_text(&to_text(&tabs, active)), Some((tabs.clone(), active))); }
        assert_eq!(from_text(" C:\\a\n C:\\b\n"), Some((vec![r"C:\a".into(), r"C:\b".into()], 0)));
        for none in ["", "\n", "*\n", "x"] { assert_eq!(from_text(none), None); }
    }

    #[test]
    fn every_window_takes_a_list_of_its_own_and_old_ones_go() {
        let at = env::temp_dir().join(format!("rx-kept-{}", std::process::id()));
        let _ = fs::remove_dir_all(&at);
        assert_eq!(take(&at), None);
        fs::create_dir_all(&at).unwrap();
        for (n, d) in [("1.txt", r"C:\a"), ("2.txt", r"C:\b"), ("3.txt", r"C:\old"), ("notes.md", r"C:\n")] { fs::write(at.join(n), format!("*{d}\n")).unwrap(); }
        let old = fs::File::options().write(true).open(at.join("3.txt")).unwrap();
        old.set_modified(std::time::SystemTime::now() - FRESH * 2).unwrap();
        drop(old);
        let mut got: Vec<PathBuf> = std::iter::from_fn(|| take(&at)).flat_map(|(tabs, _)| tabs).collect();
        got.sort();
        assert_eq!(got, [PathBuf::from(r"C:\a"), r"C:\b".into()]);
        assert_eq!(fs::read_dir(&at).unwrap().flatten().map(|f| f.file_name()).collect::<Vec<_>>(), ["notes.md"]);
        fs::remove_dir_all(&at).unwrap();
    }
}
