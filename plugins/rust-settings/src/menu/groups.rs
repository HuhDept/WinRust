//! Apps stay visible. Keep collapsed commands in memory so Settings search can open them.
use super::{Entry, is_open};
use crate::Row;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group { Windows, Other }

thread_local! {
    static WINDOWS: Cell<bool> = const { Cell::new(false) };
    static OTHER: Cell<bool> = const { Cell::new(false) };
}

impl Group {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Windows => tr!("rust_settings.windows_commands"),
            Self::Other => tr!("rust_settings.other_extensions"),
        }
    }

    fn state(self) -> &'static std::thread::LocalKey<Cell<bool>> {
        match self { Self::Windows => &WINDOWS, Self::Other => &OTHER }
    }

    pub(crate) fn expanded(self) -> bool { self.state().get() }
    pub(crate) fn toggle(self) { self.state().set(!self.expanded()); }

    pub(crate) fn reveal(section: &str) {
        for group in [Self::Windows, Self::Other] {
            if group.title() == section { group.state().set(true); }
        }
    }
}

fn append(rows: &mut Vec<Row>, entries: Vec<Entry>) {
    for e in entries {
        let expanded = is_open(&e.clsid);
        let details = if expanded { e.details.clone() } else { vec![] };
        rows.push(Row::Menu(e));
        rows.extend(details.into_iter().map(Row::Detail));
    }
}

pub(crate) fn rows(entries: Vec<(Option<Group>, Entry)>) -> Vec<Row> {
    let (mut cloud, mut apps, mut windows, mut other) = (vec![], vec![], vec![], vec![]);
    for (group, e) in entries {
        match group {
            _ if e.cloud => cloud.push(e),
            _ if e.builtin => windows.push(e),
            None => apps.push(e),
            Some(Group::Windows) => windows.push(e),
            Some(Group::Other) => other.push(e),
        }
    }
    let mut rows = vec![];
    if !cloud.is_empty() {
        rows.push(Row::Header(tr!("rust_settings.ctx_cloud_storage").into()));
        append(&mut rows, cloud);
    }
    if !apps.is_empty() {
        rows.push(Row::Header(tr!("rust_settings.apps").into()));
        append(&mut rows, apps);
        if !windows.is_empty() || !other.is_empty() { rows.push(Row::MenuGap); }
    }
    for (group, entries) in [(Group::Windows, windows), (Group::Other, other)] {
        if entries.is_empty() { continue; }
        let count = entries.len();
        if group.expanded() {
            rows.push(Row::MenuGroup(group, count, vec![]));
            append(&mut rows, entries);
        } else {
            rows.push(Row::MenuGroup(group, count, entries.into_iter().map(Row::Menu).collect()));
        }
    }
    if rows.is_empty() {
        rows.push(Row::Info(tr!("rust_settings.no_extensions_available").into(), String::new()));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Act, MENU_PAGE, PAGE_KEYS, Page, VK_RETURN, VK_SPACE, find, menu, row_at, row_top};

    fn entry(name: &str, id: &str) -> Entry {
        Entry { name: name.into(), registered: format!("{name}Ext"), subtitle: String::new(),
            on: true, cloud: false, builtin: false, placement: None, clsid: id.into(), details: vec![] }
    }

    #[test]
    fn collapsed_commands_are_searchable_and_expand_on_navigation() {
        let mut pages: Vec<_> = PAGE_KEYS.iter().map(|_| Page { title: String::new(), rows: vec![] }).collect();
        let list = || rows(vec![(Some(Group::Windows), entry("Share", "id")), (None, entry("Acrobat", "app")),
            (Some(Group::Other), entry("Custom", "other"))]);
        pages[MENU_PAGE].rows = list();
        let before = &pages[MENU_PAGE].rows;
        assert!(matches!(&before[..], [Row::Header(_), Row::Menu(_), Row::MenuGap,
            Row::MenuGroup(Group::Windows, 1, _), Row::MenuGroup(Group::Other, 1, _)]));
        assert_eq!(row_at(before, row_top(before, 2) + 1, 0, 0, &|v| v), None);
        let hits = find::hits_with(&pages, "shareext", |i| i == MENU_PAGE);
        assert_eq!(hits.len(), 1);
        let hit = &hits[0];
        Group::reveal(&hit.section);
        assert!(Group::Windows.expanded() && !Group::Other.expanded());
        pages[MENU_PAGE].rows = list();
        assert_eq!(find::place(&pages[MENU_PAGE].rows, &hit.section, &hit.name), Some(4));
        assert_eq!(find::hits_with(&pages, "share", |i| i == MENU_PAGE).len(), 1);
        Group::Windows.toggle();
    }

    #[test]
    fn cloud_handlers_keep_their_quick_menu_control_outside_collapsed_groups() {
        let mut e = entry("Cloud", "sync");
        e.cloud = true;
        e.builtin = true;
        let rows = rows(vec![(Some(Group::Windows), e), (None, entry("App", "app"))]);
        let [Row::Header(_), Row::Menu(sync), Row::Header(_), Row::Menu(_)] = rows.as_slice() else {
            panic!("cloud and app extensions must stay visible");
        };
        let right = crate::draw::col(1010, 96).1 - crate::FORM_PAD;
        let x = right - menu::QUICK_PILL_RIGHT - menu::QUICK_PILL_W / 2;
        assert!(matches!(menu::click(sync, x, 1010, 96), Some(Act::MenuPlace(id, true)) if id == "sync"));
    }

    #[test]
    fn keyboard_and_pointer_use_the_same_switch_and_disclosure_actions() {
        let e = entry("App", "id");
        assert!(matches!(menu::click(&e, 950, 1010, 96), Some(Act::Menu(_, false))));
        assert!(matches!(menu::click(&e, 320, 1010, 96), Some(Act::MenuToggle(_))));
        let mut row = Row::Menu(e);
        assert!(matches!(menu::keyboard(&row, VK_RETURN), Some(Act::MenuToggle(id)) if id == "id"));
        assert!(matches!(menu::keyboard(&row, VK_SPACE), Some(Act::Menu(id, false)) if id == "id"));
        if let Row::Menu(e) = &mut row { e.on = false; }
        assert!(matches!(menu::keyboard(&row, VK_SPACE), Some(Act::Menu(_, true))));
        let section = Row::MenuGroup(Group::Other, 1, vec![]);
        assert!(matches!(menu::keyboard(&section, VK_SPACE), Some(Act::MenuGroup(Group::Other))));
        let moved = [Row::Menu(entry("App", "other")), Row::Menu(entry("App", "id"))];
        assert_eq!(menu::refocus(&row, &moved), Some(1));
        assert_eq!(menu::refocus(&row, &moved[..1]), None);
    }
}
