//! How the list shown while the search box is empty is ordered: the history order (newest first)
//! by default, or by name, by how often an app was launched, or by when it was last used. The
//! counts come from the usage file topbar and this card share, and the last-used stamps from
//! topbar's own topbar-recent.txt, both read through winrust_common::usage: launches from Start
//! and foreground apps count from day one, with any topbar version or none — a row never opened
//! from here keeps its card-history time.

use crate::*;

/// The order of the empty-query list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Mode {
    /// The history order: what was opened last from this card, newest first.
    #[default]
    Default,
    /// By name, A before Z.
    Alphabetical,
    /// By launch count, the most launched first.
    MostUsed,
    /// By last use, the most recent first: topbar's topbar-recent.txt stamp or this card's own history, whichever is later.
    LastUsed,
}

impl Mode {
    /// The word stored in the settings file.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Mode::Default => "default",
            Mode::Alphabetical => "alphabetical",
            Mode::MostUsed => "most-used",
            Mode::LastUsed => "last-used",
        }
    }

    /// The mode a settings file line names; anything else is the default.
    pub(crate) fn parse(s: &str) -> Self {
        match s.trim() {
            "alphabetical" => Mode::Alphabetical,
            "most-used" => Mode::MostUsed,
            "last-used" => Mode::LastUsed,
            _ => Mode::Default,
        }
    }

    /// The next mode when the sort key is pressed.
    pub(crate) fn next(self) -> Self {
        match self {
            Mode::Default => Mode::Alphabetical,
            Mode::Alphabetical => Mode::MostUsed,
            Mode::MostUsed => Mode::LastUsed,
            Mode::LastUsed => Mode::Default,
        }
    }

    /// The footer label of the mode, empty for the default order.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Mode::Default => "",
            Mode::Alphabetical => winrust_common::tr!("rust_search.sort_alphabetical"),
            Mode::MostUsed => winrust_common::tr!("rust_search.sort_most_used"),
            Mode::LastUsed => winrust_common::tr!("rust_search.sort_last_used"),
        }
    }
}

/// The sort key of one row: its lower-case name, its launch count and its last use (unix seconds,
/// 0 = never) — the latter two from the usage data topbar and this card share.
#[derive(Clone, Debug)]
pub(crate) struct Key {
    pub(crate) name: String,
    pub(crate) uses: u32,
    pub(crate) last: u64,
}

/// The settings file of the mode: %APPDATA%\WinRust\search-sort.txt, one word, next to the pins.
fn mode_file() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|a| std::path::PathBuf::from(a).join(r"WinRust\search-sort.txt"))
}

/// The saved mode, or the default when there is no file or its line is not a mode.
pub(crate) fn mode() -> Mode {
    mode_file().and_then(|f| fs::read_to_string(f).ok()).map_or(Mode::Default, |s| Mode::parse(&s))
}

fn save(mode: Mode) {
    if let Some(f) = mode_file() {
        let _ = winrust_common::style::write_atomic_bytes(&f, format!("{}\n", mode.id()).as_bytes());
    }
}

/// The key of one history row: the name its launches are counted under (a Start Menu shortcut's
/// file name, an Apps folder entry's display name), or the file name for a row that is no app.
/// `opened` is when this card opened the row; a later stamp from topbar's existing topbar-recent.txt wins.
fn key_of(row: &str, opened: u64, lasts: &HashMap<String, u64>, used: &HashMap<String, u32>) -> Key {
    let app = winrust_common::apps::usage_name(row, winrust_common::apps::name_of);
    let name = app.clone().unwrap_or_else(|| row.rsplit('\\').next().unwrap_or(row).to_lowercase());
    let uses = app.as_ref().map_or(0, |n| used.get(n.as_str()).copied().unwrap_or(0));
    let last = opened.max(app.as_ref().map_or(0, |n| lasts.get(n.as_str()).copied().unwrap_or(0)));
    Key { name, uses, last }
}

/// Keyed rows in `mode` order; ties keep the earlier row first, with the name breaking them.
fn order_keyed(mut keyed: Vec<(Key, String)>, mode: Mode) -> Vec<String> {
    use std::cmp::Reverse;
    let ord = |a: &Key, b: &Key| match mode {
        Mode::Default => std::cmp::Ordering::Equal,
        Mode::Alphabetical => a.name.cmp(&b.name),
        Mode::MostUsed => (Reverse(a.uses), Reverse(a.last), &a.name).cmp(&(Reverse(b.uses), Reverse(b.last), &b.name)),
        Mode::LastUsed => (Reverse(a.last), Reverse(a.uses), &a.name).cmp(&(Reverse(b.last), Reverse(b.uses), &b.name)),
    };
    keyed.sort_by(|a, b| ord(&a.0, &b.0));
    keyed.into_iter().map(|(_, r)| r).collect()
}

/// `rows` in `mode` order, `key` giving each row's sort key. `Default` keeps the rows as they are.
pub(crate) fn ordered(rows: Vec<String>, mode: Mode, key: impl Fn(&str) -> Key) -> Vec<String> {
    if mode == Mode::Default {
        return rows;
    }
    order_keyed(rows.into_iter().map(|r| (key(&r), r)).collect(), mode)
}

/// The empty-query list in `mode` order: the history rows re-ordered by how the apps were used.
pub(crate) fn recent_rows(mode: Mode) -> Vec<String> {
    let entries = recent::entries();
    if mode == Mode::Default {
        return entries.into_iter().map(|(_, p)| p).collect();
    }
    let opened: HashMap<String, u64> = entries.iter().map(|(ts, p)| (p.clone(), *ts)).collect();
    let rows: Vec<String> = entries.into_iter().map(|(_, p)| p).collect();
    let lasts = winrust_common::usage::last_all();
    winrust_common::usage::with(|used| ordered(rows, mode, |row| key_of(row, opened.get(row).copied().unwrap_or(0), &lasts, used)))
}

/// The sort chord matched purely against a shortcuts table, keys.rs style: true when `vk` with
/// `mods` is the configured `search.sort`.
pub(crate) fn sort_key(vk: u32, mods: u32, t: &winrust_common::shortcuts::Table) -> bool {
    t[winrust_common::shortcuts::Action::SearchSort as usize].matches(mods, vk)
}

/// Whether the sort key may cycle: the card shows the empty-query list and no box is open.
/// `text_empty` closes the debounce window where `recent` still describes the previous empty-query rows.
pub(crate) fn sort_context(recent: bool, run: bool, rename: bool, menu: bool, purge: bool, text_empty: bool) -> bool {
    recent && text_empty && !run && !rename && !menu && !purge
}

/// The sort key (Ctrl+Shift+S, configurable): cycles the mode of the empty-query list and shows it
/// re-ordered. False when the key is another one or the card is not showing that list, so the key
/// keeps its usual meaning.
pub(crate) unsafe fn cycle_key(h: HWND, vk: u32) -> bool {
    use winrust_common::shortcuts::current_mods;
    if !sort_key(vk, current_mods(), &winrust_common::shortcuts::snapshot()) {
        return false;
    }
    if !st(|s| sort_context(s.recent, s.run, s.rename.is_some(), s.menu.is_some(), s.purge.is_some(), s.text.is_empty())) {
        return false;
    }
    let mode = st(|s| {
        s.sort = s.sort.next();
        s.sort
    });
    save(mode);
    apply_recent(h);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn key(name: &str, uses: u32, last: u64) -> Key {
        Key { name: name.into(), uses, last }
    }

    /// Rows ordered by `mode`, each row's key from `keys` (row -> key).
    fn order(rows: &[&str], mode: Mode, keys: &[(&str, Key)]) -> Vec<String> {
        let map: HashMap<String, Key> = keys.iter().map(|(r, k)| (r.to_string(), k.clone())).collect();
        ordered(rows.iter().map(|r| r.to_string()).collect(), mode, |row| map.get(row).unwrap().clone())
    }

    #[test]
    fn default_keeps_the_history_order() {
        let rows = ["b.txt", "a.txt", "c.txt"];
        let keys = [("a.txt", key("a.txt", 50, 300)), ("b.txt", key("b.txt", 1, 100)), ("c.txt", key("c.txt", 9, 200))];
        assert_eq!(order(&rows, Mode::Default, &keys), rows);
    }

    #[test]
    fn alphabetical_orders_by_name() {
        let rows = ["b.txt", "c.txt", "a.txt"];
        let keys = [("a.txt", key("a.txt", 0, 0)), ("b.txt", key("b.txt", 0, 0)), ("c.txt", key("c.txt", 0, 0))];
        assert_eq!(order(&rows, Mode::Alphabetical, &keys), ["a.txt", "b.txt", "c.txt"]);
    }

    #[test]
    fn most_used_orders_by_launch_count() {
        // the counts come from the usage data topbar and this card share: "b" was opened from
        // here once but started 50 times from Start, so it leads
        let rows = ["a.txt", "b.txt", "c.txt"];
        let keys = [("a.txt", key("a.txt", 3, 300)), ("b.txt", key("b.txt", 50, 100)), ("c.txt", key("c.txt", 0, 200))];
        assert_eq!(order(&rows, Mode::MostUsed, &keys), ["b.txt", "a.txt", "c.txt"]);
    }

    #[test]
    fn last_used_orders_by_recency() {
        // "a" was last started from Start (a stamp outside this card's history), "c" from here
        let rows = ["c.txt", "a.txt", "b.txt"];
        let keys = [("a.txt", key("a.txt", 1, 500)), ("b.txt", key("b.txt", 9, 100)), ("c.txt", key("c.txt", 2, 300))];
        assert_eq!(order(&rows, Mode::LastUsed, &keys), ["a.txt", "c.txt", "b.txt"]);
    }

    #[test]
    fn ties_break_by_name_then_keep_the_earlier_row() {
        let rows = ["b.txt", "a.txt", "c.txt", "d.txt"];
        let keys = [
            ("a.txt", key("a.txt", 5, 100)),
            ("b.txt", key("b.txt", 5, 100)),
            ("c.txt", key("c.txt", 5, 100)),
            ("d.txt", key("a.txt", 5, 100)), // the same name as "a.txt": keeps its place after it
        ];
        assert_eq!(order(&rows, Mode::MostUsed, &keys), ["a.txt", "d.txt", "b.txt", "c.txt"]);
        assert_eq!(order(&rows, Mode::LastUsed, &keys), ["a.txt", "d.txt", "b.txt", "c.txt"]);
    }

    #[test]
    fn key_of_reads_the_shared_counts_and_stamps() {
        // a Start Menu shortcut: its launches are counted under its file name, from here or from Start
        let row = r"C:\Users\me\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Notepad.lnk";
        let used = HashMap::from([("notepad".to_string(), 7)]);
        let lasts = HashMap::from([("notepad".to_string(), 500)]);
        let k = key_of(row, 100, &lasts, &used);
        assert_eq!(k.name, "notepad");
        assert_eq!(k.uses, 7, "launches counted outside this card count too");
        assert_eq!(k.last, 500, "a later start from Start wins over this card's own history");
        let k = key_of(row, 900, &lasts, &used);
        assert_eq!(k.last, 900, "this card's own later open wins");

        // a plain file is no app: no counts, its own history time, its file name
        let k = key_of(r"C:\Users\me\Documents\Offer.docx", 100, &lasts, &used);
        assert_eq!(k.name, "offer.docx");
        assert_eq!((k.uses, k.last), (0, 100));
    }

    #[test]
    fn mode_ids_round_trip_and_bad_lines_are_the_default() {
        for m in [Mode::Default, Mode::Alphabetical, Mode::MostUsed, Mode::LastUsed] {
            assert_eq!(Mode::parse(m.id()), m);
        }
        assert_eq!(Mode::parse("nonsense"), Mode::Default);
        assert_eq!(Mode::parse(""), Mode::Default);
    }

    #[test]
    fn the_sort_key_cycles_through_all_modes() {
        let mut m = Mode::Default;
        for want in [Mode::Alphabetical, Mode::MostUsed, Mode::LastUsed, Mode::Default] {
            m = m.next();
            assert_eq!(m, want);
        }
    }

    #[test]
    fn sort_key_default_remap_and_disabling() {
        use winrust_common::shortcuts::{Action, MOD_ALT, MOD_CONTROL, MOD_SHIFT, NONE, Shortcut, defaults, parse_table};
        let t = defaults();
        assert!(sort_key(0x53, MOD_CONTROL | MOD_SHIFT, &t), "Ctrl+Shift+S by default");
        assert!(!sort_key(0x53, MOD_CONTROL, &t), "Ctrl+S alone keeps its usual meaning");
        assert!(!sort_key(0x53, MOD_SHIFT, &t));
        let mut t = defaults();
        t[Action::SearchSort as usize] = Shortcut::new(MOD_ALT, 0x57); // Alt+W
        assert!(sort_key(0x57, MOD_ALT, &t), "the remap fires");
        assert!(!sort_key(0x53, MOD_CONTROL | MOD_SHIFT, &t), "the old default stops matching");
        t[Action::SearchSort as usize] = NONE;
        assert!(!sort_key(0x57, MOD_ALT, &t), "none disables the action");
        assert_eq!(parse_table("search.sort = Alt+W\n")[Action::SearchSort as usize], Shortcut::new(MOD_ALT, 0x57));
    }

    #[test]
    fn sort_context_guards_the_query_and_every_box() {
        assert!(sort_context(true, false, false, false, false, true), "the empty-query list, no box open");
        assert!(!sort_context(false, false, false, false, false, true), "a non-recent list keeps the key's usual meaning");
        assert!(!sort_context(true, false, false, false, false, false), "typed text awaiting the debounce keeps the key's usual meaning");
        assert!(!sort_context(true, true, false, false, false, true), "Run mode");
        assert!(!sort_context(true, false, true, false, false, true), "renaming");
        assert!(!sort_context(true, false, false, true, false, true), "the menu is open");
        assert!(!sort_context(true, false, false, false, true, true), "the purge box is open");
    }
}
