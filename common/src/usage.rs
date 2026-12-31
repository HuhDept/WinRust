//! How often each app was started: `%APPDATA%\topbar-usage.txt`, one "name<TAB>count" line per app, by lower-case name
//! (a shortcut's file name, an Apps folder entry's display name). Start (topbar) and the search card (rs-launcher) both
//! rank apps by it and both count launches into it, so each process rereads the file when the other one changed it,
//! counts on top of what is on disk, and replaces the file in one step. When each app was last started is read from
//! topbar's own corpus, `%APPDATA%\topbar-recent.txt` (one "name<TAB>unix seconds" line per app, [`last_file`]):
//! topbar writes it for its launches and, in its macOS style, for the app in front; this card only reads it, so the
//! counts file and its format stay exactly as they were.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};

const FILE: &str = "topbar-usage.txt";
/// How long a read is trusted before the file's time is checked again: sorting asks for hundreds of counts in a row.
const RECHECK: Duration = Duration::from_secs(1);

pub fn file() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(FILE)
}

/// Topbar's own last-used corpus: when each app was last started, unix seconds, by the same lower-case name
/// [`file`] counts use — `%APPDATA%\topbar-recent.txt`. Written by topbar alone (its launches and, in its macOS
/// style, the app in front); read here read-only, so it works with any topbar version and with none.
pub fn last_file() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("topbar-recent.txt")
}

/// The counts in the file's text; lines that do not parse are skipped.
pub fn parse(text: &str) -> HashMap<String, u32> {
    text.lines().filter_map(|l| l.rsplit_once('\t')).filter_map(|(k, n)| Some((k.to_string(), n.trim().parse().ok()?))).collect()
}

/// The file's text for `counts`, sorted by name so it does not change order on every write.
pub fn format(counts: &HashMap<String, u32>) -> String {
    let mut v: Vec<_> = counts.iter().collect();
    v.sort();
    v.into_iter().map(|(k, n)| format!("{k}\t{n}\n")).collect()
}

/// The stamps in the last-used file's text; lines that do not parse are skipped.
pub fn parse_last(text: &str) -> HashMap<String, u64> {
    text.lines().filter_map(|l| l.rsplit_once('\t')).filter_map(|(k, n)| Some((k.to_string(), n.trim().parse().ok()?))).collect()
}

/// All the last-started stamps, read fresh: a sort asks once per list, not per row like [`count`].
pub fn last_all() -> HashMap<String, u64> {
    last_all_at(&last_file())
}

/// [`last_all`] on a given file: the existing corpus format, "name<TAB>unix seconds" lines.
fn last_all_at(path: &Path) -> HashMap<String, u64> {
    parse_last(&crate::style::read_or_missing(path).unwrap_or_default())
}

#[derive(Default)]
struct Cache {
    counts: HashMap<String, u32>,
    modified: Option<SystemTime>, // of the file when it was read
    checked: Option<Instant>,
}

impl Cache {
    fn modified(path: &Path) -> Option<SystemTime> {
        std::fs::metadata(path).and_then(|m| m.modified()).ok()
    }

    /// False when the file is there but cannot be read: the counts stay as they were.
    fn reload(&mut self, path: &Path) -> bool {
        let modified = Self::modified(path);
        let Ok(text) = crate::style::read_or_missing(path) else { return false };
        self.modified = modified;
        self.counts = parse(&text);
        self.checked = Some(Instant::now());
        true
    }

    fn fresh(&mut self) -> &HashMap<String, u32> {
        if self.checked.is_none_or(|t| t.elapsed() >= RECHECK) {
            let path = file();
            if self.checked.is_none() || Self::modified(&path) != self.modified {
                self.reload(&path);
            }
            self.checked = Some(Instant::now());
        }
        &self.counts
    }
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// Runs `f` on the counts (read again if the file changed since).
pub fn with<R>(f: impl FnOnce(&HashMap<String, u32>) -> R) -> R {
    f(CACHE.lock().unwrap().get_or_insert_with(Cache::default).fresh())
}

/// Launches of the app called `name` (lower case).
pub fn count(name: &str) -> u32 {
    with(|m| m.get(name).copied().unwrap_or(0))
}

fn write_at(path: &Path, counts: &HashMap<String, u32>) -> bool {
    crate::user_fs::write_atomic(path, format(counts).as_bytes()).is_ok()
}

/// Counts one launch of the app called `name`: on top of the file as it is now (the other program may have counted
/// since), written to a per-process side file and moved over the old one, so a reader never sees half a file.
pub fn bump(name: &str) {
    let mut g = CACHE.lock().unwrap();
    bump_at(g.get_or_insert_with(Cache::default), &file(), name);
}

fn bump_at(c: &mut Cache, path: &Path, name: &str) {
    if !c.reload(path) {
        return; // writing now would replace every count in the file
    }
    let entry = c.counts.entry(name.to_lowercase()).or_insert(0);
    *entry = entry.saturating_add(1);
    if write_at(path, &c.counts) {
        c.modified = Cache::modified(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format_round_trip() {
        let m = parse("visual studio code\t12\nbroken line\noutlook\t3\nbad\tx\n");
        assert_eq!(m.len(), 2);
        assert_eq!(m["visual studio code"], 12);
        assert_eq!(format(&m), "outlook\t3\nvisual studio code\t12\n");
        assert_eq!(parse(&format(&m)), m);
    }

    #[test]
    fn a_name_may_contain_tabs_the_count_is_after_the_last() {
        assert_eq!(parse("odd\tname\t4\n")["odd\tname"], 4);
    }

    #[test]
    fn a_launch_does_not_overwrite_an_unreadable_file() {
        let path = std::env::temp_dir().join(format!("winrust-usage-unreadable-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut c = Cache::default();
        bump_at(&mut c, &path, "App");
        bump_at(&mut c, &path, "App");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "app\t2\n", "a missing file is created");

        let other = b"\xff\xfea\0p\0p\0\t\x009\0"; // UTF-16
        std::fs::write(&path, other).unwrap();
        bump_at(&mut c, &path, "App");
        let left = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(left, other);
        assert_eq!(c.counts["app"], 2, "the counts read before stay in use");
    }

    #[test]
    fn write_at_replaces_file_without_leaving_temp_file() {
        let dir = std::env::temp_dir().join(format!("winrust-usage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("topbar-usage.txt");
        let counts = HashMap::from([("app".to_string(), 3)]);
        assert!(write_at(&path, &counts));
        assert_eq!(parse(&std::fs::read_to_string(&path).unwrap()), counts);

        // When target path is a directory, replacement fails and the temp file must be removed.
        let bad_dir = dir.join("target-is-dir");
        std::fs::create_dir_all(&bad_dir).unwrap();
        assert!(!write_at(&bad_dir, &counts));

        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");
    }

    #[test]
    fn old_count_lines_keep_their_exact_meaning() {
        // the counts file keeps its two-field format, so a version that knows only it reads it as before
        let m = parse("visual studio code\t12\noutlook\t3\n");
        assert_eq!(m, HashMap::from([("visual studio code".to_string(), 12), ("outlook".to_string(), 3)]));
        assert_eq!(format(&m), "outlook\t3\nvisual studio code\t12\n", "written back sorted, as before");
    }

    #[test]
    fn last_stamps_parse_the_existing_corpus_format() {
        // topbar-recent.txt as topbar writes it: "name<TAB>unix seconds", bad lines skipped
        let m = parse_last("notepad\t1700000000\nbroken line\noutlook\tnotanumber\nodd\tname\t42\n");
        assert_eq!(m.len(), 2);
        assert_eq!(m["notepad"], 1700000000);
        assert_eq!(m["odd\tname"], 42, "the seconds stand after the last tab, like the counts");
    }

    #[test]
    fn the_existing_topbar_corpus_is_read() {
        // the real corpus path: topbar's own file, directly in %APPDATA%, not a companion of ours
        let f = last_file();
        assert_eq!(f.file_name().unwrap(), "topbar-recent.txt");
        assert_eq!(f.parent().unwrap(), std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).as_path());

        // a corpus file in topbar's exact write format is read through the helper last_all uses
        let path = std::env::temp_dir().join(format!("winrust-topbar-recent-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&path);
        std::fs::write(&path, "notepad\t1700000000\nvisual studio code\t1700000100\n").unwrap();
        let m = last_all_at(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(m.len(), 2);
        assert_eq!(m["notepad"], 1700000000);
        assert_eq!(m["visual studio code"], 1700000100);
        assert!(last_all_at(&path).is_empty(), "a missing corpus reads as empty");
    }
}
