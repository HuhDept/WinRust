//! Finding the settings files and noticing when they change. Pure std (no Windows call), tested.
//!
//! A settings file is looked up in the working directory first, then in `%ProgramData%\WinRust\`; the first one that
//! exists is the one used. `Watch` compares each candidate's modification time and size once per tick; a change is
//! reported only once the file has stayed the same for a whole tick, so a save that is still being written is not
//! read half-way.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Where `name` is looked for, in order: the working folder (a developer's checkout), the user's own copy, then the
/// defaults the installer put down (read-only for the user).
pub fn candidates(name: &str) -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from(name)];
    v.extend(user_file(name));
    if let Some(pd) = std::env::var_os("ProgramData") {
        v.push(PathBuf::from(pd).join("WinRust").join(name));
    }
    v
}

/// The user's own copy of `name`: `%APPDATA%\WinRust\name`, written when a file in use cannot be.
pub fn user_file(name: &str) -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("WinRust").join(name))
}

/// The outcome of looking for a settings file.
#[derive(Debug, PartialEq)]
pub enum Found<T> {
    /// The first existing file, read; with warnings about parts that were skipped.
    Parsed { value: T, path: PathBuf, warnings: Vec<String> },
    /// The first existing file could not be read or parsed.
    Invalid { path: PathBuf, error: String },
    /// No candidate exists.
    Missing,
}

/// Reads the first existing file of `paths` with `parse`.
pub fn find<T>(paths: &[PathBuf], parse: impl Fn(&str) -> Result<(T, Vec<String>), String>) -> Found<T> {
    for path in paths {
        if !path.is_file() {
            continue;
        }
        return match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| parse(&t)) {
            Ok((value, warnings)) => Found::Parsed { value, path: path.clone(), warnings },
            Err(error) => Found::Invalid { path: path.clone(), error },
        };
    }
    Found::Missing
}

/// The value to use. A broken file keeps `current` (at startup there is none: the defaults); a removed file brings
/// back the defaults. Prints what it skipped.
pub fn settle<T: Default>(found: Found<T>, current: Option<T>) -> T {
    match found {
        Found::Parsed { value, path, warnings } => {
            for w in warnings {
                eprintln!("veloce: {}: {w}", path.display());
            }
            value
        }
        Found::Invalid { path, error } => {
            let keep = if current.is_some() { "kept the previous settings" } else { "using the defaults" };
            eprintln!("veloce: {} ignored, {keep}: {error}", path.display());
            current.unwrap_or_default()
        }
        Found::Missing => T::default(),
    }
}

/// Modification time and size; None for a file that does not exist.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Notices changes to a set of files (created, edited, removed).
pub struct Watch {
    paths: Vec<PathBuf>,
    /// What was last reported (or seen at the start).
    applied: Vec<Stamp>,
    /// What the previous poll saw.
    seen: Vec<Stamp>,
}

impl Watch {
    /// Takes the files as they are now as the starting point.
    pub fn new(paths: Vec<PathBuf>) -> Watch {
        let now: Vec<Stamp> = paths.iter().map(|p| stamp(p)).collect();
        Watch { paths, applied: now.clone(), seen: now }
    }

    /// True once per change, at the first poll that finds the files as the previous poll left them.
    pub fn poll(&mut self) -> bool {
        let now: Vec<Stamp> = self.paths.iter().map(|p| stamp(p)).collect();
        let settled = now == self.seen;
        self.seen = now;
        if settled && self.seen != self.applied {
            self.applied = self.seen.clone();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("veloce-files-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn parse_num(t: &str) -> Result<(u32, Vec<String>), String> {
        t.trim().parse::<u32>().map(|v| (v, Vec::new())).map_err(|e| e.to_string())
    }

    #[test]
    fn first_existing_file_wins() {
        let d = temp_dir("first");
        let (a, b) = (d.join("a.toml"), d.join("b.toml"));
        let paths = vec![a.clone(), b.clone()];
        assert_eq!(find(&paths, parse_num), Found::Missing);
        fs::write(&b, "2").unwrap();
        assert_eq!(find(&paths, parse_num), Found::Parsed { value: 2, path: b.clone(), warnings: vec![] });
        fs::write(&a, "1").unwrap();
        assert_eq!(find(&paths, parse_num), Found::Parsed { value: 1, path: a.clone(), warnings: vec![] });
        // a broken first file is reported, not skipped for the second one
        fs::write(&a, "x").unwrap();
        assert!(matches!(find(&paths, parse_num), Found::Invalid { path, .. } if path == a));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn settle_keeps_current_on_a_broken_file() {
        let bad = || Found::<u32>::Invalid { path: "p".into(), error: "e".into() };
        assert_eq!(settle(bad(), Some(7)), 7);
        assert_eq!(settle(bad(), None), 0);
        assert_eq!(settle(Found::Missing, Some(7)), 0, "a removed file brings back the defaults");
        assert_eq!(settle(Found::Parsed { value: 3, path: "p".into(), warnings: vec!["w".into()] }, Some(7)), 3);
    }

    #[test]
    fn watch_reports_a_change_once_it_settles() {
        let d = temp_dir("watch");
        let f = d.join("veloce.toml");
        let mut w = Watch::new(vec![f.clone()]);
        assert!(!w.poll(), "nothing changed");

        fs::write(&f, "1").unwrap();
        assert!(!w.poll(), "just created: wait one tick");
        assert!(w.poll(), "unchanged for a tick: report");
        assert!(!w.poll(), "reported once");

        fs::write(&f, "12345").unwrap();
        assert!(!w.poll());
        fs::write(&f, "123456789").unwrap();
        assert!(!w.poll(), "still being written");
        assert!(w.poll());

        fs::remove_file(&f).unwrap();
        assert!(!w.poll());
        assert!(w.poll(), "removal is a change too");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn candidates_start_with_the_working_directory() {
        assert_eq!(candidates("veloce.toml")[0], PathBuf::from("veloce.toml"));
    }
}
