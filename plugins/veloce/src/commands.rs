//! The launcher as a command bar, step 1: Settings pages and veloce's own actions found by typing, next to the apps.
//! "wifi off", "vol 30", "bright 60", "restart", "display". A query that names an action with its value ("vol 30")
//! puts that action first; names alone ("sound") list the matching pages and actions after the apps.
//!
//! Prefixes ask for one kind only: `>` actions, `?` settings pages. Pure and tested; `popup.rs` builds the entries
//! (with their translated names) and runs what is picked.

use crate::flyout::Power;
use crate::quick::Tile;

/// What a command does when it is picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    /// Opens a Settings page (`ms-settings:…`).
    Settings(&'static str),
    /// Turns a radio on or off; `None` switches it over.
    Tile(Tile, Option<bool>),
    /// Sets the volume, 0–100.
    Volume(u32),
    Mute,
    /// Sets the screen brightness, 0–100.
    Brightness(u32),
    Power(Power),
    /// Copies an answer of the calculator.
    Copy(String),
    /// An action of the row Tab was pressed on (step 4).
    Act(crate::actions::Act),
    /// Opens the clipboard history (as Win+V).
    Clips,
}

/// One kind of command, before a query fills in its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Settings(&'static str),
    Tile(Tile),
    Volume,
    Mute,
    Brightness,
    Power(Power),
    Clips,
}

impl Kind {
    fn is_action(self) -> bool {
        !matches!(self, Kind::Settings(_))
    }
}

/// A command the launcher knows: English words it answers to (always, whatever the language), its name in the user's
/// language (matched too, and shown), its glyph.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub keys: &'static str,
    pub name: String,
    pub glyph: char,
    pub kind: Kind,
}

/// The words a found command is shown with, in the user's language.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub on: String,
    pub off: String,
}

/// A command found for a query: the row's text and glyph, and what it does.
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub label: String,
    pub glyph: char,
    pub run: Do,
}

/// The value typed after a command's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Value {
    None,
    On,
    Off,
    Number(u32),
}

/// Splits a value off the end of the query: "on", "off" or a number (a trailing `%` allowed).
fn split_value(q: &str) -> (&str, Value) {
    let q = q.trim();
    let Some((head, last)) = q.rsplit_once(char::is_whitespace) else { return (q, Value::None) };
    let v = match last.to_lowercase().as_str() {
        "on" => Value::On,
        "off" => Value::Off,
        w => match w.trim_end_matches('%').parse::<u32>() {
            Ok(n) => Value::Number(n.min(100)),
            Err(_) => return (q, Value::None),
        },
    };
    (head.trim_end(), v)
}

/// Whether every word of `query` starts a word of `text` (case ignored).
pub fn words_match(query: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let mut any = false;
    for q in query.to_lowercase().split_whitespace() {
        any = true;
        if !words.iter().any(|w| w.starts_with(q)) {
            return false;
        }
    }
    any
}

/// The commands for `query`, best first, and whether the first one names its value (then it goes before the apps).
pub fn find(query: &str, entries: &[Entry], w: &Words) -> (Vec<Command>, bool) {
    let q = query.trim();
    let (q, only) = match q.chars().next() {
        Some('>') => (q[1..].trim_start(), Some(true)),
        Some('?') => (q[1..].trim_start(), Some(false)),
        _ => (q, None),
    };
    let wanted = |k: Kind| only.is_none_or(|actions| k.is_action() == actions);
    let (head, value) = split_value(q);
    let mut with_value = Vec::new();
    let mut by_name = Vec::new();
    for e in entries.iter().filter(|e| wanted(e.kind)) {
        let named = |s: &str| words_match(s, e.keys) || words_match(s, &e.name);
        // A command with its value: "wifi off", "vol 30".
        if value != Value::None && named(head) {
            let run = match (e.kind, value) {
                (Kind::Tile(t), Value::On) => Some((Do::Tile(t, Some(true)), format!("{}: {}", e.name, w.on))),
                (Kind::Tile(t), Value::Off) => Some((Do::Tile(t, Some(false)), format!("{}: {}", e.name, w.off))),
                (Kind::Volume, Value::Number(n)) => Some((Do::Volume(n), format!("{} {n}%", e.name))),
                (Kind::Brightness, Value::Number(n)) => Some((Do::Brightness(n), format!("{} {n}%", e.name))),
                _ => None,
            };
            if let Some((run, label)) = run {
                with_value.push(Command { label, glyph: e.glyph, run });
                continue;
            }
        }
        if q.is_empty() && only.is_none() {
            continue; // nothing typed: the apps alone
        }
        if q.is_empty() || named(q) {
            let run = match e.kind {
                Kind::Settings(page) => Do::Settings(page),
                Kind::Tile(t) => Do::Tile(t, None),
                // Without a value the volume and brightness rows open their Settings pages.
                Kind::Volume => Do::Settings("ms-settings:sound"),
                Kind::Brightness => Do::Settings("ms-settings:display"),
                Kind::Mute => Do::Mute,
                Kind::Power(p) => Do::Power(p),
                Kind::Clips => Do::Clips,
            };
            by_name.push(Command { label: e.name.clone(), glyph: e.glyph, run });
        }
    }
    let first = !with_value.is_empty();
    with_value.extend(by_name);
    (with_value, first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<Entry> {
        let e = |keys, name: &str, kind| Entry { keys, name: name.to_string(), glyph: 'x', kind };
        vec![
            e("wifi wi-fi wireless", "Wi-Fi", Kind::Tile(Tile::Wifi)),
            e("volume vol sound", "Volume", Kind::Volume),
            e("brightness bright", "Brightness", Kind::Brightness),
            e("mute", "Mute", Kind::Mute),
            e("restart reboot", "Перезагрузка", Kind::Power(Power::Restart)),
            e("display screen monitor", "Display", Kind::Settings("ms-settings:display")),
            e("sound audio", "Sound", Kind::Settings("ms-settings:sound")),
            e("clipboard clip paste history", "Clipboard", Kind::Clips),
        ]
    }

    fn words() -> Words {
        Words { on: "on".into(), off: "off".into() }
    }

    fn runs(q: &str) -> Vec<Do> {
        find(q, &entries(), &words()).0.into_iter().map(|c| c.run).collect()
    }

    #[test]
    fn a_value_makes_the_action_and_puts_it_first() {
        let (c, first) = find("wifi off", &entries(), &words());
        assert!(first);
        assert_eq!(c[0].run, Do::Tile(Tile::Wifi, Some(false)));
        assert_eq!(c[0].label, "Wi-Fi: off");
        assert_eq!(runs("vol 30")[0], Do::Volume(30));
        assert_eq!(runs("Volume 130%")[0], Do::Volume(100));
        assert_eq!(runs("bright 60")[0], Do::Brightness(60));
    }

    #[test]
    fn names_alone_list_pages_and_actions_after_the_apps() {
        let (c, first) = find("sou", &entries(), &words());
        assert!(!first);
        assert_eq!(c.iter().map(|c| c.run.clone()).collect::<Vec<_>>(), [Do::Settings("ms-settings:sound"), Do::Settings("ms-settings:sound")]);
        assert_eq!(runs("wifi"), [Do::Tile(Tile::Wifi, None)]);
        assert_eq!(runs("screen"), [Do::Settings("ms-settings:display")]);
    }

    #[test]
    fn english_words_and_translated_names_both_match() {
        assert_eq!(runs("clip"), [Do::Clips]);
        assert_eq!(runs(">paste"), [Do::Clips], "an action, not a settings page");
        assert_eq!(runs("reboot"), [Do::Power(Power::Restart)]);
        assert_eq!(runs("перезаг"), [Do::Power(Power::Restart)]);
    }

    #[test]
    fn prefixes_ask_for_one_kind() {
        assert_eq!(runs("? sound"), [Do::Settings("ms-settings:sound")]);
        assert_eq!(runs(">sound"), [Do::Settings("ms-settings:sound")]); // the volume action's own page
        assert_eq!(runs(">").len(), 6);
        assert_eq!(runs("?").len(), 2);
    }

    #[test]
    fn nothing_typed_or_nothing_known_lists_no_commands() {
        assert!(runs("").is_empty());
        assert!(runs("edge").is_empty());
        assert!(runs("wifi 30").is_empty());
    }
}
