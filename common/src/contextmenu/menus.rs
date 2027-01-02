//! The menus that are put together in WinRust Settings: the quick one of files and folders, and the two of empty space.

use super::{CATALOG, Config, Entry, Item, default_order, shown, split_icons};
use crate::tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Menu {
    Files,
    /// Empty space on the desktop.
    Desktop,
    /// Empty space in a folder.
    Folder,
}

const DESKTOP: &[Item] = {
    use Item::*;
    &[
        New, Paste, PasteShortcut, Undo, TerminalHere, Places, SortBy, View, IconLayout, AppGroups, Refresh, DesktopOptions,
        Properties, NewGroup, DiskUsage, DisplaySettings, Personalize,
    ]
};

const FOLDER: &[Item] = {
    use Item::*;
    &[
        New, Paste, PasteShortcut, Undo, TerminalHere, Places, View, SortBy, Select, Refresh, FolderOptions, Properties,
        FolderSizes, DiskUsage,
    ]
};

impl Menu {
    pub const ALL: [Self; 3] = [Self::Files, Self::Desktop, Self::Folder];

    pub fn label(self) -> &'static str {
        match self {
            Self::Files => tr!("common_lib.ctx_menu_files"),
            Self::Desktop => tr!("common_lib.ctx_menu_desktop"),
            Self::Folder => tr!("common_lib.ctx_menu_folder"),
        }
    }

    /// Its file in `%APPDATA%\WinRust`.
    pub fn file_name(self) -> &'static str {
        match self { Self::Files => "context-menu.txt", Self::Desktop => "desktop-menu.txt", Self::Folder => "folder-menu.txt" }
    }

    /// Every built-in item the menu can have.
    pub fn catalog(self) -> &'static [Item] {
        match self { Self::Files => CATALOG, Self::Desktop => DESKTOP, Self::Folder => FOLDER }
    }

    pub(super) fn item(self, key: &str) -> Option<Item> { self.catalog().iter().copied().find(|i| i.key() == key) }

    pub fn default_order(self) -> Vec<Entry> {
        // the last item of each group; what follows `more` is in More actions
        let (ends, more): (&[Item], Item) = match self {
            Self::Files => return default_order(),
            Self::Desktop => (&[Item::Places, Item::AppGroups, Item::DesktopOptions], Item::Properties),
            Self::Folder => (&[Item::Places, Item::Refresh, Item::FolderOptions], Item::Properties),
        };
        let mut out = Vec::new();
        for &item in self.catalog() {
            out.push(Entry::Builtin(item));
            if ends.contains(&item) { out.push(Entry::Sep); }
            if more == item { out.push(Entry::More); }
        }
        out
    }

    /// Brings a hidden item back: last in the main menu, or last in More actions if that is where it is by default.
    pub fn restore(self, entries: &mut Vec<Entry>, item: Item) -> bool {
        let here = Entry::Builtin(item);
        if entries.contains(&here) { return false; }
        let end_of_main = |v: &[Entry]| v.iter().position(|e| matches!(e, Entry::More)).unwrap_or(v.len());
        let usual = self.default_order();
        let at = if usual[..end_of_main(&usual)].contains(&here) { end_of_main(entries) } else { entries.len() };
        entries.insert(at, here);
        true
    }

    pub fn default_config(self) -> Config {
        Config { entries: self.default_order(), show_more_options: true, properties_bottom: true }
    }
}

/// A menu as it is shown: what applies now, each with whether a divider is above it.
#[derive(Debug, PartialEq)]
pub struct Parts<'a> {
    /// All of the row of icons: what does not apply is greyed out there.
    pub icons: &'a [Entry],
    pub main: Vec<(&'a Entry, bool)>,
    pub more: Vec<(&'a Entry, bool)>,
    /// Properties goes to the bottom, and is in neither list.
    pub properties: bool,
}

impl Config {
    pub fn parts(&self, has: impl Fn(&Entry) -> bool) -> Parts<'_> {
        let (icons, rest) = split_icons(&self.entries);
        let mut lists = rest.splitn(2, |e| matches!(e, Entry::More));
        let mut list = || {
            let entries = lists.next().unwrap_or_default();
            shown(entries, &has).into_iter().map(|(i, sep)| (&entries[i], sep)).collect::<Vec<_>>()
        };
        let (mut main, mut more) = (list(), list());
        let mut properties = false;
        for list in [&mut main, &mut more] {
            let Some(at) = list.iter().position(|(e, _)| matches!(e, Entry::Builtin(Item::Properties))).filter(|_| self.properties_bottom) else { continue };
            let (_, sep) = list.remove(at);
            if sep && let Some(next) = list.get_mut(at) { next.1 = true; }
            properties = true;
        }
        Parts { icons, main, more, properties }
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use Entry::{Builtin as B, Icons, More, Sep};
    use Item::*;

    #[test]
    fn every_menu_starts_with_all_it_has_and_keeps_what_was_chosen() {
        for menu in [Menu::Desktop, Menu::Folder] {
            let cfg = menu.default_config();
            let items: Vec<Item> = cfg.entries.iter().filter_map(|e| if let B(i) = e { Some(*i) } else { None }).collect();
            assert_eq!(items, menu.catalog(), "{menu:?}");
            assert_eq!(menu.parse(""), cfg);
            assert_eq!(menu.parse(&menu.text(&cfg)), cfg);
            assert!(menu.catalog().iter().all(|i| menu.item(i.key()) == Some(*i)));
        }
        let keys: std::collections::HashSet<_> = Menu::ALL.iter().flat_map(|m| m.catalog()).map(|i| (i.key(), *i)).collect();
        assert_eq!(keys.len(), keys.iter().map(|k| k.0).collect::<std::collections::HashSet<_>>().len(), "one key, one item");
        let names: std::collections::HashSet<_> = Menu::ALL.iter().map(|m| m.file_name()).collect();
        assert_eq!(names.len(), 3);
        // on the desktop More actions has what is used least, and Properties is the last
        let desktop = Menu::Desktop.default_config();
        let parts = desktop.parts(|_| true);
        assert_eq!(parts.more.iter().map(|p| p.0).collect::<Vec<_>>(), [&B(NewGroup), &B(DiskUsage), &B(DisplaySettings), &B(Personalize)]);
        assert_eq!(parts.main.last().unwrap().0, &B(DesktopOptions));
        assert!(parts.properties);
    }

    #[test]
    fn hidden_items_of_the_desktop_stay_hidden_and_a_list_without_more_is_kept() {
        let cfg = Menu::Desktop.parse("new\n-places\n-disk_usage\n-properties\nopen\nrefresh\n");
        assert_eq!(cfg.entries[..2], [B(New), B(Refresh)]); // "open" is of another menu
        for item in [Places, DiskUsage, Properties] { assert!(!cfg.entries.contains(&B(item))); }
        assert!(cfg.entries.contains(&B(Personalize))); // not named: shown, as an update would add it
        assert_eq!(Menu::Desktop.parse(&Menu::Desktop.text(&cfg)), cfg);
    }

    #[test]
    fn an_item_comes_back_to_its_part_of_the_menu() {
        let mut v = vec![B(New), More, B(View)];
        assert!(Menu::Desktop.restore(&mut v, Places) && !Menu::Desktop.restore(&mut v, Places));
        assert_eq!(v, [B(New), B(Places), More, B(View)]);
        let mut v = vec![B(New), More, B(View)];
        assert!(Menu::Folder.restore(&mut v, DiskUsage) && Menu::Files.restore(&mut v, Checksum));
        assert_eq!(v, [B(New), More, B(View), B(DiskUsage), B(Checksum)]);
    }

    #[test]
    fn a_menu_is_split_into_its_parts() {
        let cfg = |entries: &[Entry], bottom| Config { entries: entries.to_vec(), show_more_options: true, properties_bottom: bottom };
        let all = cfg(&[B(Refresh), Icons, B(New), Sep, B(Undo), B(Places), Sep, B(Properties), B(View), More, B(SortBy)], true);
        let parts = all.parts(|e| *e != B(Undo));
        assert_eq!(parts.icons, [B(Refresh)]);
        assert_eq!(parts.main, [(&B(New), false), (&B(Places), true), (&B(View), true)]);
        assert_eq!(parts.more, [(&B(SortBy), false)]);
        assert!(parts.properties);
        let plain = cfg(&[B(New), B(Properties)], false);
        assert_eq!(plain.parts(|_| true), Parts { icons: &[], main: vec![(&B(New), false), (&B(Properties), false)], more: vec![], properties: false });
    }
}
