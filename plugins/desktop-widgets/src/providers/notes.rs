//! Quick notes and to-do checklist: a local Markdown-style file in %LOCALAPPDATA%\WinRust\desktop-widgets\notes.md.

use std::path::PathBuf;
use std::sync::Mutex;
use winrust_common::widgets::Kind;
use super::{lock, notify};

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    /// `Some(done)` for `- [ ]` / `- [x]` checklist lines.
    pub todo: Option<bool>,
}

fn dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"WinRust\desktop-widgets"))
}

pub fn file_path() -> Option<PathBuf> {
    dir().map(|d| d.join("notes.md"))
}

pub fn load_raw() -> String {
    file_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default()
}

fn parse(line: &str) -> Option<Line> {
    let s = line.trim_end();
    if s.trim().is_empty() {
        return None;
    }
    let t = s.trim_start();
    if let Some(rest) = t.strip_prefix("- [ ] ").or_else(|| t.strip_prefix("* [ ] ")) {
        return Some(Line { text: rest.to_string(), todo: Some(false) });
    }
    if let Some(rest) = t.strip_prefix("- [x] ").or_else(|| t.strip_prefix("- [X] ")).or_else(|| t.strip_prefix("* [x] ")).or_else(|| t.strip_prefix("* [X] ")) {
        return Some(Line { text: rest.to_string(), todo: Some(true) });
    }
    Some(Line { text: t.to_string(), todo: None })
}

static CACHE: Mutex<Vec<Line>> = Mutex::new(Vec::new());

fn parse_all(raw: &str) -> Vec<Line> {
    raw.lines().filter_map(parse).collect()
}

/// Cached non-empty lines of the notes file (loaded off the UI thread by `reload`).
pub fn snapshot() -> Vec<Line> {
    lock(&CACHE).clone()
}

/// Re-reads the notes file on a worker thread and tells the widget to repaint.
pub fn reload() {
    let _ = std::thread::Builder::new().name("widgets-notes".into()).spawn(|| {
        let lines = parse_all(&load_raw());
        *lock(&CACHE) = lines;
        notify(Kind::Notes);
    });
}

/// Writes the raw file and tells the Notes widget to repaint.
pub fn save_raw(text: &str) -> Result<(), String> {
    let path = file_path().ok_or_else(|| "LOCALAPPDATA?".to_string())?;
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("md.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })?;
    *lock(&CACHE) = parse_all(text);
    notify(Kind::Notes);
    Ok(())
}

/// Flips `- [ ]` / `- [x]` on the `index`-th non-empty line.
pub fn toggle(index: usize) -> Result<(), String> {
    let raw = load_raw();
    let mut seen = 0usize;
    let mut out = String::new();
    for line in raw.lines() {
        let Some(parsed) = parse(line) else {
            out.push('\n');
            continue;
        };
        if seen == index {
            if let Some(done) = parsed.todo {
                let mark = if done { "[ ]" } else { "[x]" };
                out.push_str(&format!("- {mark} {}\n", parsed.text));
            } else {
                out.push_str(line);
                out.push('\n');
            }
        } else {
            out.push_str(line);
            out.push('\n');
        }
        seen += 1;
    }
    if seen == 0 || index >= seen {
        return Ok(());
    }
    save_raw(&out)
}

/// Removes all checked checklist lines, keeping notes and unchecked items.
pub fn clear_done() -> Result<(), String> {
    let raw = load_raw();
    let mut out = String::new();
    for line in raw.lines() {
        if parse(line).is_some_and(|l| l.todo == Some(true)) {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    save_raw(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_checklist_lines() {
        let a = parse("- [ ] Buy milk").unwrap();
        assert_eq!((a.text.as_str(), a.todo), ("Buy milk", Some(false)));
        let b = parse("- [x] Done").unwrap();
        assert_eq!((b.text.as_str(), b.todo), ("Done", Some(true)));
        assert!(parse("   ").is_none());
        assert_eq!(parse("Hello").unwrap().text, "Hello");
    }
}
