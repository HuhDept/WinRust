//! The row of icons at the top of the menu: the actions above `Entry::Icons`.

use super::{Entry, Item, tidy_seps};

/// More than these would make the menu too wide.
pub const MOST_ICONS: usize = 8;

impl Item {
    /// Whether the action can be an icon in the row. Not what opens a list or may be several items.
    pub fn can_be_icon(self) -> bool {
        !matches!(self, Self::SendTo | Self::Share | Self::Goto | Self::Label | Self::Wallpaper | Self::Location | Self::Terminal
            | Self::New | Self::Undo | Self::TerminalHere | Self::Places | Self::SortBy | Self::View | Self::IconLayout
            | Self::AppGroups | Self::Select | Self::FolderOptions | Self::DesktopOptions)
    }

    /// The row when it is switched on: what Windows 11 has there, and for empty space its everyday actions.
    fn is_usual_icon(self) -> bool {
        matches!(self, Self::Cut | Self::Copy | Self::Paste | Self::Rename | Self::Delete | Self::Refresh | Self::DisplaySettings | Self::Personalize)
    }
}

fn place(entries: &[Entry]) -> Option<usize> { entries.iter().position(|e| matches!(e, Entry::Icons)) }

pub fn has_icon_row(entries: &[Entry]) -> bool { place(entries).is_some() }

/// The row and the rest of the menu.
pub fn split_icons(entries: &[Entry]) -> (&[Entry], &[Entry]) {
    place(entries).map_or((&[], entries), |at| (&entries[..at], &entries[at + 1..]))
}

/// Whether `entries[idx]` may join the row.
pub(super) fn fits(entries: &[Entry], idx: usize) -> bool {
    matches!(entries[idx], Entry::Builtin(item) if item.can_be_icon()) && split_icons(entries).0.len() < MOST_ICONS
}

/// Switches the row on with the usual actions, those that are not hidden, or off: its actions are then first in the list.
pub fn set_icon_row(entries: &mut Vec<Entry>, on: bool) {
    match place(entries) {
        None if on => {
            let usual = |e: &Entry| matches!(e, Entry::Builtin(item) if item.is_usual_icon());
            let (mut row, rest): (Vec<Entry>, Vec<Entry>) = entries.drain(..).partition(usual);
            row.push(Entry::Icons);
            row.extend(rest);
            *entries = row;
        }
        Some(at) if !on => entries[at] = Entry::Sep,
        _ => return,
    }
    tidy_seps(entries);
}

/// Takes an action into the row, as its last icon, or out of it, to the start of the list.
pub fn toggle_icon(entries: &mut Vec<Entry>, idx: usize) -> bool {
    if idx >= entries.len() { return false; }
    let at = place(entries);
    if let Some(at) = at.filter(|&at| idx < at) {
        entries[idx..=at].rotate_left(1);
    } else {
        if !fits(entries, idx) { return false; }
        let action = entries.remove(idx);
        if at.is_none() { entries.insert(0, Entry::Icons); }
        entries.insert(at.unwrap_or(0), action);
    }
    tidy_seps(entries);
    true
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use Entry::{Builtin as B, Icons, More, Sep};
    use Item::*;

    fn row(entries: &[Entry]) -> Vec<Item> {
        split_icons(entries).0.iter().map(|e| if let B(i) = e { *i } else { panic!("{e:?}") }).collect()
    }

    #[test]
    fn the_row_is_switched_on_with_the_usual_actions_and_off_again() {
        let mut v = default_order();
        assert!(!has_icon_row(&v) && split_icons(&v).1 == v);
        v.retain(|e| *e != B(Rename)); // a hidden one stays hidden
        set_icon_row(&mut v, true);
        assert_eq!(row(&v), [Cut, Copy, Paste, Delete]);
        assert_eq!(&v[5..10], [B(Open), B(OpenWith), B(OpenTab), Sep, B(Properties)]);
        assert_eq!(parse(&serialize(&v)), v);
        set_icon_row(&mut v, false);
        assert_eq!(&v[..6], [B(Cut), B(Copy), B(Paste), B(Delete), Sep, B(Open)]);
        assert!(!has_icon_row(&v) && parse(&serialize(&v)) == v);
    }

    #[test]
    fn any_single_action_can_be_an_icon() {
        let mut v = vec![B(Open), Sep, B(Cut), B(SendTo), More, B(Zip)];
        assert!(toggle_icon(&mut v, 5)); // from More actions, and the row appears with it
        assert_eq!(v, [B(Zip), Icons, B(Open), Sep, B(Cut), B(SendTo), More]);
        assert!(toggle_icon(&mut v, 4));
        assert_eq!(v, [B(Zip), B(Cut), Icons, B(Open), Sep, B(SendTo), More]);
        assert!(!toggle_icon(&mut v, 5) && !toggle_icon(&mut v, 4) && !toggle_icon(&mut v, 2) && !toggle_icon(&mut v, 99)); // a submenu, the marks
        assert!(toggle_icon(&mut v, 0)); // and back to the list
        assert_eq!(v, [B(Cut), Icons, B(Zip), B(Open), Sep, B(SendTo), More]);
        let mut full: Vec<Entry> = CATALOG.iter().filter(|i| i.can_be_icon()).map(|&i| B(i)).take(MOST_ICONS + 1).collect();
        full.insert(MOST_ICONS, Icons);
        assert!(!toggle_icon(&mut full, MOST_ICONS + 1) && !shift(&mut full, MOST_ICONS + 1, true));
    }

    #[test]
    fn moving_an_action_crosses_the_border_of_the_row() {
        let mut v = vec![B(Cut), B(Copy), Icons, B(SendTo), B(Open), More];
        assert!(!shift(&mut v, 3, true)); // opens a list
        assert!(shift(&mut v, 4, true) && shift(&mut v, 3, true));
        assert_eq!(v, [B(Cut), B(Copy), B(Open), Icons, B(SendTo), More]);
        assert!(shift(&mut v, 2, false));
        assert_eq!(v, [B(Cut), B(Copy), Icons, B(Open), B(SendTo), More]);
        assert!(!toggle_sep(&mut v, 1) && !toggle_sep(&mut v, 3) && !remove(&mut v, 2)); // no dividers in the row or right under it
        assert!(toggle_sep(&mut v, 4));
    }

    #[test]
    fn a_program_is_added_to_the_main_menu() {
        let mut v = vec![B(Open), More, B(Zip)];
        assert!(add_custom(&mut v, CustomItem { label: "Tool".into(), exe: "tool.exe".into(), args: String::new(), scope: Scope::All }));
        assert!(matches!(&v[1], Entry::Custom(c) if c.label == "Tool") && v[2] == More);
    }
}
