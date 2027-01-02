//! The settings of rust-settings by name, for the other programs' searches: rust-settings writes the list
//! (%LOCALAPPDATA%\WinRust\settings-list.txt), the search card reads it and opens Settings on the picked one.
//! Also how a query is compared with a name, shared with the search inside Settings.
use crate::Lang;
use std::{io, path::{Path, PathBuf}};
use windows_sys::Win32::Globalization::{NormalizationD, NormalizeString};

/// The argument that opens rust-settings on one setting, followed by its `Entry::line`.
pub const SETTING_ARG: &str = "--setting";
const VERSION: &str = "1"; // of the file: another one is not read

/// One setting: the key and title of its page, the card of the page it is on (or empty), the header above it, its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub page: String,
    pub title: String,
    pub card: String,
    pub section: String,
    pub name: String,
}

impl Entry {
    /// The entry as a line of the file, and as the argument of `SETTING_ARG`.
    pub fn line(&self) -> String {
        [&self.page, &self.title, &self.card, &self.section, &self.name].map(|s| s.replace(char::is_control, " ")).join("\t")
    }

    pub fn parse(line: &str) -> Option<Entry> {
        let mut parts = line.split('\t').map(String::from);
        let mut next = || parts.next();
        let e = Entry { page: next()?, title: next()?, card: next()?, section: next()?, name: next()? };
        (next().is_none() && !e.page.is_empty() && !e.name.is_empty()).then_some(e)
    }

    /// Where the setting is, for the line under its name.
    pub fn place(&self) -> String {
        [&self.title, &self.card, &self.section].into_iter().filter(|s| !s.is_empty()).map(String::as_str).collect::<Vec<_>>().join("  ·  ")
    }
}

/// `text` as the search compares it: lower case, and Latin letters without their accents, so "energia" finds "Energía".
/// Other scripts stay as they are: "й" is a letter of its own, not an accented "и".
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.to_lowercase().chars() {
        if ('\u{300}'..='\u{36f}').contains(&c) && out.ends_with(|p: char| p.is_ascii_alphabetic()) {
            continue; // an accent written as a mark of its own
        }
        out.push(latin_base(c).unwrap_or(c));
    }
    out
}

/// The Latin letter `c` is an accented form of.
fn latin_base(c: char) -> Option<char> {
    if c.is_ascii() {
        return None;
    }
    let (mut from, mut parts) = ([0u16; 2], [0u16; 8]);
    let from = c.encode_utf16(&mut from);
    let n = unsafe { NormalizeString(NormalizationD, from.as_ptr(), from.len() as i32, parts.as_mut_ptr(), parts.len() as i32) };
    (n > 0).then(|| char::from_u32(parts[0] as u32)).flatten().filter(char::is_ascii_alphabetic)
}

/// How well a row answers the (folded) words: 1 all of them are in its label, 2 the section or the page has the others, None not at all.
pub fn rank(words: &[&str], label: &str, section: &str, page: &str) -> Option<u8> {
    let (label, around) = (fold(label), fold(&format!("{section} {page}")));
    let own = words.iter().filter(|w| label.contains(**w)).count();
    if own == words.len() {
        return Some(1);
    }
    (own > 0 && words.iter().all(|w| label.contains(w) || around.contains(w))).then_some(2)
}

/// The settings that answer `query`, the closest first, `max` at most.
pub fn find(entries: Vec<Entry>, query: &str, max: usize) -> Vec<Entry> {
    let query = fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(u8, Entry)> = entries.into_iter().filter_map(|e| Some((rank(&words, &e.name, &format!("{} {}", e.card, e.section), &e.title)?, e))).collect();
    hits.sort_by_key(|h| h.0); // stable: the order of the pages stays
    hits.into_iter().take(max).map(|h| h.1).collect()
}

/// `find` for what is typed into a search field: nothing for too short a text, and also what is typed in the wrong
/// keyboard layout.
pub fn answers(entries: Vec<Entry>, typed: &str, max: usize) -> Vec<Entry> {
    if !long_enough(typed) {
        return vec![];
    }
    let found = find(entries.clone(), typed, max);
    if found.is_empty() { find(entries, &crate::search::flip_layout(typed), max) } else { found }
}

/// Three characters, or two of a script that writes a word with them (Chinese, Japanese, Korean).
fn long_enough(q: &str) -> bool {
    let n = q.trim().chars().count();
    n > 2 || n == 2 && q.trim().chars().all(|c| c >= '\u{2e80}')
}

fn file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("WinRust").join("settings-list.txt"))
}

/// The list as rust-settings wrote it last; empty without Settings, before its first start and in another language.
pub fn load(lang: Lang) -> Vec<Entry> {
    if super::own_exe().is_none() {
        return vec![];
    }
    file().and_then(|f| std::fs::read_to_string(f).ok()).map_or(vec![], |text| parse(&text, lang))
}

/// Writes the list when it is not the one in the file already.
pub fn save(lang: Lang, entries: &[Entry]) -> io::Result<()> {
    save_at(&file().ok_or(io::ErrorKind::NotFound)?, &text(entries, lang))
}

fn save_at(file: &Path, text: &str) -> io::Result<()> {
    if std::fs::read(file).is_ok_and(|old| old == text.as_bytes()) {
        return Ok(());
    }
    crate::style::write_atomic_bytes(file, text.as_bytes())
}

/// The first line: the version and the language of the names.
fn head(lang: Lang) -> String { format!("{VERSION}\t{}", lang.code()) }

fn text(entries: &[Entry], lang: Lang) -> String {
    entries.iter().fold(head(lang), |t, e| t + "\n" + &e.line())
}

fn parse(text: &str, lang: Lang) -> Vec<Entry> {
    let mut lines = text.lines();
    if lines.next() != Some(&head(lang)) {
        return vec![];
    }
    lines.filter_map(Entry::parse).collect()
}

/// Opens rust-settings with the setting of this `Entry::line` in view and marked.
pub fn open(line: &str) -> bool {
    super::own_exe().is_some_and(|exe| crate::launch::executable_args(&exe, &[SETTING_ARG, line]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(page: &str, title: &str, section: &str, name: &str) -> Entry {
        Entry { page: page.into(), title: title.into(), card: String::new(), section: section.into(), name: name.into() }
    }

    fn some() -> Vec<Entry> {
        vec![
            entry("display", "Affichage", "Écran", "Fréquence d’actualisation"),
            entry("display", "Affichage", "Couleur", "Éclairage nocturne"),
            entry("sound", "Son", "Sortie", "Volume"),
            entry("sound", "Son", "Entrée", "Volume"),
            Entry { card: "Horloge".into(), ..entry("topbar", "Barre", "Date", "Afficher la date") },
        ]
    }

    #[test]
    fn the_list_survives_its_file_and_is_only_read_in_its_language() {
        let t = text(&some(), Lang::Fr);
        assert_eq!(parse(&t, Lang::Fr), some());
        assert!(parse(&t, Lang::En).is_empty() && parse("", Lang::Fr).is_empty());
        assert!(parse(&t.replacen(VERSION, "0", 1), Lang::Fr).is_empty());
        assert_eq!(parse(&(t + "\nbroken\n\t\t\t\t\n"), Lang::Fr), some());
    }

    #[test]
    fn a_name_with_control_characters_stays_one_line() {
        let e = entry("display", "a\tb", "", "x\r\ny");
        assert_eq!(Entry::parse(&e.line()), Some(entry("display", "a b", "", "x  y")));
        assert_eq!(Entry::parse("display\tt\tc\ts\tn\tmore"), None);
    }

    #[test]
    fn settings_are_found_by_name_then_with_their_place() {
        let names = |q: &str| find(some(), q, 3).into_iter().map(|e| (e.section, e.name)).collect::<Vec<_>>();
        assert_eq!(names("ECLAIRAGE"), [("Couleur".to_string(), "Éclairage nocturne".to_string())]);
        assert_eq!(names("volume").len(), 2);
        assert_eq!(names("volume entree"), [("Entrée".to_string(), "Volume".to_string())]);
        assert_eq!(names("date horloge").len(), 1);
        assert!(names("son").is_empty() && names("  ").is_empty(), "a page alone does not list all of its settings");
        assert_eq!(find(some(), "volume", 1).len(), 1);
    }

    #[test]
    fn a_search_field_waits_for_enough_letters_and_forgives_the_layout() {
        assert!(["son", "声音", "звук"].into_iter().all(long_enough) && ![" so ", "зв", "声", ""].into_iter().any(long_enough));
        assert_eq!(answers(some(), "volume", 3).len(), 2);
        assert!(answers(some(), "vo", 3).is_empty());
        assert_eq!(answers(some(), "мщдгьу", 3), answers(some(), "volume", 3));
    }

    #[test]
    fn the_place_leaves_out_what_is_empty() {
        assert_eq!(some()[4].place(), "Barre  ·  Horloge  ·  Date");
        assert_eq!(entry("about", "Infos", "", "x").place(), "Infos");
    }

    #[test]
    fn an_unchanged_list_is_not_written_again() {
        let file = std::env::temp_dir().join(format!("winrust-settings-list-{}.txt", std::process::id()));
        save_at(&file, "a").unwrap();
        let at = |f: &Path| std::fs::metadata(f).unwrap().modified().unwrap();
        let first = at(&file);
        std::thread::sleep(std::time::Duration::from_millis(30));
        save_at(&file, "a").unwrap();
        let same = at(&file);
        save_at(&file, "b").unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert_eq!((same, text.as_str()), (first, "b"));
    }
}
