use winrust_common::shortcuts::{self as sc, Action, Shortcut, Table, Tool, TOOLS};

pub(crate) use crate::layout::*;
use crate::{labels, ROW_H, HEAD, ROWS_TOP, space, GROUP_EDGE};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hit {
    Search,
    Clear,
    CancelReset,
    Nav(usize),
    ShowAll,
    ResetScope,
    Row(Action),
    RowReset(Action),
    RecWin,
    RecDisable,
    RecCancel,
}

pub(crate) enum Item {
    Header(&'static str, bool),
    Action(Action),
}

pub(crate) struct App {
    pub dpi: i32,
    pub fonts: [isize; 7],
    pub fonts_dpi: i32,
    pub face: &'static str, // of `fonts`
    pub table: Table,
    pub installed: [bool; TOOLS.len()],
    pub nav: Option<Tool>, // None = All installed (or all when show_all)
    pub show_all: bool,
    pub query: String,
    pub search_focused: bool,
    pub scroll: i32,
    pub thumb: Option<i32>,
    pub focus: Option<Hit>,
    pub reset_hits: Vec<(Action, Box4)>,
    pub hover: Option<Hit>,
    pub row: Option<Action>, // picked with the keyboard
    pub recording: Option<Action>,
    pub rec_mods: u32,
    pub rec_win: bool,
    pub armed_reset: bool,
    pub status: Option<(String, bool)>, // (message, is_error)
}

impl Default for App {
    fn default() -> Self {
        Self {
            dpi: 96,
            fonts: [0; 7],
            fonts_dpi: 0,
            face: "",
            table: sc::defaults(),
            installed: [false; TOOLS.len()],
            nav: None,
            show_all: false,
            query: String::new(),
            search_focused: false,
            scroll: 0,
            thumb: None,
            focus: None,
            reset_hits: vec![],
            hover: None,
            row: None,
            recording: None,
            rec_mods: 0,
            rec_win: false,
            armed_reset: false,
            status: None,
        }
    }
}

pub(crate) fn parse_cli_arg(arg: &str) -> (Option<Tool>, bool) {
    let a = arg.trim();
    if a.eq_ignore_ascii_case("--all") {
        (None, true)
    } else {
        (Tool::from_id(a), false)
    }
}

pub(crate) fn tool_idx(t: Tool) -> usize {
    TOOLS.iter().position(|&x| x == t).unwrap_or(0)
}

pub(crate) fn any_installed(inst: &[bool; TOOLS.len()]) -> bool {
    inst.iter().any(|&x| x)
}

pub(crate) fn sidebar_tools(inst: &[bool; TOOLS.len()], show_all: bool) -> Vec<Tool> {
    TOOLS.iter().copied().filter(|&t| show_all || inst[tool_idx(t)]).collect()
}

/// While a shortcut is recorded, no key types anything.
pub(crate) fn should_translate_key(a: &App) -> bool {
    a.recording.is_none()
}

pub(crate) fn matches_text(label: &str, tool_name: &str, tool_id: &str, sc: Shortcut, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    label.to_lowercase().contains(&q)
        || tool_name.to_lowercase().contains(&q)
        || tool_id.to_lowercase().contains(&q)
        || sc.display().to_lowercase().contains(&q)
        || sc.format().to_lowercase().contains(&q)
}

pub(crate) fn matches_query(act: Action, sc: Shortcut, query: &str) -> bool {
    matches_text(act.label(), act.tool().name(), act.tool().id(), sc, query)
}

pub(crate) fn matches_filter(a: &App, act: Action) -> bool {
    a.query.trim().is_empty() || matches_query(act, a.table[act as usize], &a.query)
        || labels::section(act).to_lowercase().contains(&a.query.trim().to_lowercase())
}

/// Group by tool and scope. Long lists get named sections, even when filtered.
pub(crate) fn visible_items(a: &App) -> Vec<Item> {
    let mut out = Vec::new();
    for tool in sidebar_tools(&a.installed, a.show_all).into_iter().filter(|&tool| a.nav.is_none_or(|t| t == tool)) {
        let mut groups: Vec<(&'static str, bool, Vec<Action>)> = vec![];
        for act in sc::ALL.into_iter().filter(|act| act.tool() == tool) {
            if !matches_filter(a, act) { continue; }
            let title = labels::section(act);
            if let Some(group) = groups.iter_mut().find(|(s,g,_)| *s == title && *g == act.global()) {
                group.2.push(act);
            } else {
                groups.push((title,act.global(),vec![act]));
            }
        }
        for (title,global,actions) in groups {
            out.push(Item::Header(title,global));
            out.extend(actions.into_iter().map(Item::Action));
        }
    }
    out
}

pub(crate) fn changed(a: &App, items: &[Item]) -> Vec<Action> {
    items.iter().filter_map(|i| match *i {
        Item::Action(act) if a.table[act as usize] != act.default() => Some(act),
        _ => None,
    }).collect()
}

pub(crate) fn item_height(it: &Item) -> i32 {
    match it {
        Item::Header(..) => GROUP_H,
        Item::Action(_) => ROW_H,
    }
}

pub(crate) fn scroll_bounds(items: &[Item], height: i32) -> (i32, i32) {
    let page = (height - HEAD).max(1);
    let total = ROWS_TOP - HEAD + items.iter().map(item_height).sum::<i32>() + GROUP_EDGE + space::PAGE;
    (page, (total - page).max(0))
}

/// Rejects an assignment if it collides with another active shortcut.
pub(crate) fn check_assignment(act: Action, s: Shortcut, table: &Table, only_installed: bool) -> Result<(), Action> {
    match sc::conflict_for(act, s, table, only_installed) {
        Some(other) => Err(other),
        None => Ok(()),
    }
}

/// The page after or before `now` of the `n` in the sidebar, round from the last to the first.
pub(crate) fn next_page(now: usize, n: usize, back: bool) -> usize {
    (now + if back { n - 1 } else { 1 }) % n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_arg_parses_tool_and_all() {
        assert_eq!(parse_cli_arg("rust-explorer"), (Some(Tool::Explorer), false));
        assert_eq!(parse_cli_arg("--all"), (None, true));
        assert_eq!(parse_cli_arg(""), (None, false));
    }

    #[test]
    fn query_filters_by_action_tool_or_key_including_unicode() {
        let sc = Shortcut::parse("Win+Alt+T", true).unwrap();
        assert!(matches_query(Action::BarTile, sc, "win+alt"));
        assert!(matches_query(Action::BarTile, sc, "topbar"));
        assert!(!matches_query(Action::BarTile, sc, "photoview"));
        let search_sc = Shortcut::parse("Alt+Space", true).unwrap();
        assert!(matches_query(Action::SearchOpen, search_sc, "alt+space"));
        assert!(matches_text("Открыть поиск", "Поиск (rust-search)", "rust-search", search_sc, "поиск"));
        assert!(matches_text("Открыть поиск", "Поиск (rust-search)", "rust-search", search_sc, "ПОИСК"));
    }

    #[test]
    fn pages_go_round_both_ways() {
        assert_eq!([0, 1, 2].map(|i| next_page(i, 3, false)), [1, 2, 0]);
        assert_eq!([0, 1, 2].map(|i| next_page(i, 3, true)), [2, 0, 1]);
        assert_eq!((next_page(0, 1, false), next_page(0, 1, true)), (0, 0)); // no tool installed
    }

    #[test]
    fn check_assignment_rejects_conflicts() {
        let t = sc::defaults();
        assert_eq!(check_assignment(Action::TaskmgrToggle, Action::BarTile.default(), &t, false), Err(Action::BarTile));
        assert_eq!(check_assignment(Action::TaskmgrToggle, Shortcut::parse("Ctrl+Shift+Esc", true).unwrap(), &t, false), Ok(()));
    }

    #[test]
    fn only_recording_suppresses_text_input() {
        let mut a = App::default();
        assert!(should_translate_key(&a));
        a.recording = Some(Action::DiskUp);
        assert!(!should_translate_key(&a));
    }

    #[test]
    fn reset_includes_only_visible_overrides() {
        let mut a = App { installed: [true; TOOLS.len()], ..App::default() };
        a.table[Action::DiskUp as usize] = sc::NONE;
        a.table[Action::SearchOpen as usize] = sc::NONE;
        a.installed[tool_idx(Tool::Search)] = false;
        assert_eq!(changed(&a, &visible_items(&a)), [Action::DiskUp]);
        a.show_all = true;
        a.query = "rust-search".into();
        assert_eq!(changed(&a, &visible_items(&a)), [Action::SearchOpen]);
        a.query = "zzzzzzz".into();
        assert!(changed(&a,&visible_items(&a)).is_empty());
    }

    #[test]
    fn explorer_new_window_is_searchable_unbound_and_resettable_when_assigned() {
        let act = Action::ExplorerNewWindow;
        let mut a = App { nav: Some(Tool::Explorer), query: act.label().into(), ..App::default() };
        a.installed[tool_idx(Tool::Explorer)] = true;
        let items = visible_items(&a);
        assert!(items.iter().any(|item| matches!(item, Item::Action(Action::ExplorerNewWindow))));
        assert!(changed(&a, &items).is_empty());

        let key = Shortcut::parse("Ctrl+N", false).unwrap();
        assert_eq!(check_assignment(act, key, &a.table, false), Ok(()));
        a.table[act as usize] = key;
        assert_eq!(changed(&a, &visible_items(&a)), [act]);
    }

    #[test]
    fn all_groups_are_nonempty_and_cover_the_whole_catalog_once() {
        let a = App { show_all: true, ..App::default() };
        let mut seen = vec![];
        let mut section = None;
        let mut empty = false;
        for item in visible_items(&a) {
            match item {
                Item::Header(name,global) => {
                    assert!(!empty);
                    empty = true;
                    section = Some((name,global));
                }
                Item::Action(act) => {
                    assert!(section == Some((labels::section(act),act.global())));
                    empty = false;
                    assert!(!seen.contains(&act));
                    seen.push(act);
                }
            }
        }
        assert!(!empty && seen.len() == sc::ALL.len());
    }
}
