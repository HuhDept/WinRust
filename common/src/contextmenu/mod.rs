//! Shared Explorer quick context menu order, layout options, and custom actions (`%APPDATA%\WinRust\context-menu.txt`).
//! Used by both `rust-explorer` (rendering/running the right-click menu) and `rust-settings` (customizing it).

mod extensions;
mod icons;
mod menus;
#[cfg(feature = "packaged-contextmenu")]
mod packaged;
mod store;

use crate::tr;
pub use extensions::{
    ExtensionChoice, ExtensionPlacement, canonical_clsid, cycle_extension_placement, extension_placement,
    extensions_path, load_extensions, parse_extensions, save_extensions, serialize_extensions, set_extension_placement,
};
pub use icons::{MOST_ICONS, has_icon_row, set_icon_row, split_icons, toggle_icon};
pub use menus::{Menu, Parts};
#[cfg(feature = "packaged-contextmenu")]
pub use packaged::{
    PackagedCommand, all_packaged_commands, commands_for_item_type, commands_for_selection, is_packaged_extension,
};
pub use store::{
    load_config, parse, parse_config, parse_custom_line, serialize, serialize_config,
};

/// Logical grouping shown in the Settings context-menu editor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Primary,
    FileActions,
}

/// Every built-in action in rust-explorer's quick right-click menu, then those of the menu of empty space (`Menu`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Item {
    Open, RunAs, Edit, RunPs, OpenTab, OpenWith, Eject, Wallpaper, Print, RotateLeft, RotateRight, Location,
    Cut, Copy, Paste, CopyPath, SendTo, Share, Goto, Shortcut, SendToDesktop, Rename, Delete,
    Extract, Zip, Terminal, Code, Pin, StartPin, Label,
    CalcSize, Checksum, Properties,
    New, PasteShortcut, Undo, TerminalHere, Places, SortBy, View, IconLayout, AppGroups, Refresh, DiskUsage, NewGroup,
    DisplaySettings, Personalize, Select, FolderOptions, DesktopOptions, FolderSizes,
}

/// Every built-in item of the quick menu in default display order.
pub const CATALOG: &[Item] = &[
    Item::Open, Item::RunAs, Item::Edit, Item::RunPs, Item::OpenTab, Item::OpenWith, Item::Eject,
    Item::Wallpaper, Item::Print, Item::RotateLeft, Item::RotateRight, Item::Location,
    Item::Cut, Item::Copy, Item::Paste, Item::CopyPath, Item::SendTo, Item::Share, Item::Goto, Item::Shortcut,
    Item::SendToDesktop, Item::Rename, Item::Delete,
    Item::Extract, Item::Zip, Item::Terminal, Item::Code, Item::Pin, Item::StartPin, Item::Label,
    Item::CalcSize, Item::Checksum, Item::Properties,
];

impl Item {
    pub fn key(self) -> &'static str {
        match self {
            Self::Open => "open", Self::RunAs => "runas", Self::Edit => "edit", Self::RunPs => "run_ps",
            Self::OpenTab => "open_tab", Self::OpenWith => "open_with", Self::Eject => "eject", Self::Wallpaper => "wallpaper",
            Self::Print => "print", Self::RotateLeft => "rotate_left", Self::RotateRight => "rotate_right",
            Self::Location => "location", Self::Cut => "cut", Self::Copy => "copy",
            Self::Paste => "paste", Self::CopyPath => "copy_path", Self::SendTo => "send_to", Self::Share => "share", Self::Goto => "goto",
            Self::Shortcut => "shortcut", Self::SendToDesktop => "send_to_desktop",
            Self::Rename => "rename", Self::Delete => "delete", Self::Extract => "extract",
            Self::Zip => "zip", Self::Terminal => "terminal", Self::Code => "code",
            Self::Pin => "pin", Self::StartPin => "start_pin", Self::Label => "label",
            Self::CalcSize => "calc_size", Self::Checksum => "checksum", Self::Properties => "properties",
            Self::New => "new", Self::PasteShortcut => "paste_shortcut", Self::Undo => "undo", Self::TerminalHere => "terminal_here",
            Self::Places => "places", Self::SortBy => "sort_by", Self::View => "view", Self::IconLayout => "icon_layout",
            Self::AppGroups => "app_groups", Self::Refresh => "refresh", Self::DiskUsage => "disk_usage", Self::NewGroup => "new_group",
            Self::DisplaySettings => "display_settings", Self::Personalize => "personalize", Self::Select => "select",
            Self::FolderOptions => "folder_options", Self::DesktopOptions => "desktop_options", Self::FolderSizes => "folder_sizes",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> { CATALOG.iter().copied().find(|i| i.key() == s) }

    /// Localized name shown in the Settings context-menu editor.
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => tr!("common_lib.ctx_open"), Self::RunAs => tr!("common_lib.ctx_run_as_admin"),
            Self::Edit => tr!("common_lib.ctx_edit"), Self::RunPs => tr!("common_lib.ctx_run_ps"),
            Self::OpenTab => tr!("common_lib.ctx_open_tab"), Self::OpenWith => tr!("common_lib.ctx_open_with"),
            Self::Eject => tr!("common_lib.ctx_eject"),
            Self::Wallpaper => tr!("common_lib.ctx_wallpaper"), Self::Print => tr!("common_lib.ctx_print"),
            Self::RotateLeft => tr!("common_lib.ctx_rotate_left"), Self::RotateRight => tr!("common_lib.ctx_rotate_right"),
            Self::Location => tr!("common_lib.ctx_open_location"), Self::Cut => tr!("common_lib.ctx_cut"),
            Self::Copy => tr!("common_lib.ctx_copy"), Self::Paste => tr!("common_lib.ctx_paste"),
            Self::CopyPath => tr!("common_lib.ctx_copy_path"), Self::SendTo => tr!("common_lib.ctx_send_to"),
            Self::Share => tr!("common_lib.ctx_share"), Self::Goto => tr!("common_lib.ctx_goto"),
            Self::Shortcut => tr!("common_lib.ctx_shortcut"), Self::SendToDesktop => tr!("common_lib.ctx_send_to_desktop"),
            Self::Rename => tr!("common_lib.ctx_rename"), Self::Delete => tr!("common_lib.ctx_delete"),
            Self::Extract => tr!("common_lib.ctx_extract"), Self::Zip => tr!("common_lib.ctx_zip"),
            Self::Terminal => tr!("common_lib.ctx_terminal"), Self::Code => tr!("common_lib.ctx_code"),
            Self::Pin => tr!("common_lib.ctx_pin"), Self::StartPin => tr!("common_lib.ctx_start_pin"),
            Self::Label => tr!("common_lib.ctx_label"), Self::CalcSize => tr!("common_lib.ctx_calc_size"),
            Self::Checksum => tr!("common_lib.ctx_checksum"), Self::Properties => tr!("common_lib.ctx_properties"),
            Self::New => tr!("common_lib.ctx_new"), Self::PasteShortcut => tr!("common_lib.ctx_paste_shortcut"),
            Self::Undo => tr!("common_lib.ctx_undo"), Self::TerminalHere => tr!("common_lib.ctx_terminal_here"),
            Self::Places => tr!("common_lib.ctx_places"), Self::SortBy => tr!("common_lib.ctx_sort_by"),
            Self::View => tr!("common_lib.ctx_view"), Self::IconLayout => tr!("common_lib.ctx_icon_layout"),
            Self::AppGroups => tr!("common_lib.ctx_app_groups"), Self::Refresh => tr!("common_lib.ctx_refresh"),
            Self::DiskUsage => tr!("common_lib.ctx_disk_usage"), Self::NewGroup => tr!("common_lib.ctx_new_group"),
            Self::DisplaySettings => tr!("common_lib.ctx_display_settings"), Self::Personalize => tr!("common_lib.ctx_personalize"),
            Self::Select => tr!("common_lib.ctx_select"), Self::FolderOptions => tr!("common_lib.ctx_folder_options"),
            Self::DesktopOptions => tr!("common_lib.ctx_desktop_options"), Self::FolderSizes => tr!("common_lib.ctx_folder_sizes"),
        }
    }

    /// Whether this action is hidden by default to keep the everyday right-click menu uncluttered.
    pub fn default_hidden(self) -> bool {
        matches!(
            self,
            Self::Wallpaper
                | Self::Share
                | Self::Goto
                | Self::Shortcut
                | Self::SendToDesktop
                | Self::StartPin
                | Self::Label
                | Self::CalcSize
                | Self::Checksum
        )
    }

    /// Settings editor section for grouping hidden built-in actions.
    pub fn section(self) -> Section {
        match self {
            Self::Open
            | Self::RunAs
            | Self::Edit
            | Self::RunPs
            | Self::OpenTab
            | Self::OpenWith
            | Self::Cut
            | Self::Copy
            | Self::Paste
            | Self::CopyPath
            | Self::SendTo
            | Self::Rename
            | Self::Delete
            | Self::Properties => Section::Primary,
            _ => Section::FileActions,
        }
    }
}

/// Which selection types a custom entry appears for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope { All, File, Dir }

impl Scope {
    pub fn key(self) -> &'static str { match self { Self::All => "all", Self::File => "file", Self::Dir => "dir" } }

    pub fn from_key(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "file" | "files" => Self::File,
            "dir" | "dirs" | "folder" | "folders" => Self::Dir,
            _ => Self::All,
        }
    }

    pub fn matches(self, has_file: bool, has_dir: bool) -> bool {
        match self { Self::All => has_file || has_dir, Self::File => has_file && !has_dir, Self::Dir => has_dir && !has_file }
    }
}

/// A user-defined application entry added to the quick right-click menu.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CustomItem { pub label: String, pub exe: String, pub args: String, pub scope: Scope }

/// One row of the Explorer quick context menu configuration.
/// `More` separates the main menu (above it) from the More actions submenu (below it). What is above `Icons` stands side by
/// side at the top of the menu, as icons with their names; without it there is no such row.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Entry { Builtin(Item), Custom(CustomItem), Sep, Icons, More }

impl Entry {
    /// A divider or the border of a part of the menu: nothing to run, to hide or to move.
    fn is_mark(&self) -> bool { matches!(self, Self::Sep | Self::Icons | Self::More) }
}

impl Entry {
    pub fn display_label(&self) -> String {
        match self {
            Self::Builtin(i) => i.label().to_string(),
            Self::Custom(c) => c.label.clone(),
            Self::Sep | Self::Icons => String::new(),
            Self::More => tr!("common_lib.ctx_more_actions").to_string(),
        }
    }
}

/// The full configuration of one menu (`Menu::path`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Config {
    pub entries: Vec<Entry>,
    pub show_more_options: bool,
    pub properties_bottom: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { entries: default_order(), show_more_options: true, properties_bottom: true }
    }
}

/// Decluttered default quick-menu order: everyday actions stay in the main menu;
/// secondary actions live in the More actions submenu below the `more` marker.
pub fn default_order() -> Vec<Entry> {
    use Entry::{Builtin as B, More, Sep};
    use Item::*;
    vec![
        B(Open), B(OpenWith), B(OpenTab),
        Sep,
        B(Cut), B(Copy), B(Paste), B(Rename), B(Delete),
        Sep,
        B(Properties),
        More,
        B(Print), B(RotateLeft), B(RotateRight), B(RunAs), B(Edit), B(RunPs), B(Eject),
        B(Location), B(CopyPath), B(SendTo),
        Sep,
        B(Extract), B(Zip), B(Terminal), B(Code), B(Pin),
    ]
}

pub(crate) fn clean_field(s: &str) -> String {
    s.trim().chars().filter(|&c| !c.is_control() && c != '|').collect::<String>().trim().to_string()
}

/// Removes leading, consecutive, and trailing separators, and those in the row of icons.
pub(crate) fn tidy_seps(entries: &mut Vec<Entry>) {
    let (mut out, mut prev_sep) = (Vec::with_capacity(entries.len()), true);
    for e in entries.drain(..) {
        match e {
            Entry::Sep if prev_sep => {}
            Entry::Sep => { out.push(Entry::Sep); prev_sep = true; }
            Entry::Icons => { out.retain(|e| !matches!(e, Entry::Sep)); out.push(Entry::Icons); prev_sep = true; }
            other => { out.push(other); prev_sep = false; }
        }
    }
    if matches!(out.last(), Some(Entry::Sep)) { out.pop(); }
    *entries = out;
}

/// Visible entries as `(index_in_entries, divider_above)`, dropping leading and duplicate dividers.
pub fn shown(entries: &[Entry], has: impl Fn(&Entry) -> bool) -> Vec<(usize, bool)> {
    let (mut out, mut pending_sep) = (Vec::new(), false);
    for (idx, e) in entries.iter().enumerate() {
        match e {
            Entry::Sep => pending_sep = !out.is_empty(),
            _ if has(e) => { out.push((idx, pending_sep)); pending_sep = false; }
            _ => {}
        }
    }
    out
}

/// Moves `entries[idx]` one action slot up or down. Crossing `More` moves the action into or out of More actions, crossing
/// `Icons` into or out of the row of icons.
pub fn shift(entries: &mut [Entry], idx: usize, up: bool) -> bool {
    if idx >= entries.len() || entries[idx].is_mark() { return false; }
    let neighbor = if up {
        entries[..idx].iter().rposition(|e| !matches!(e, Entry::Sep))
    } else {
        entries[idx + 1..].iter().position(|e| !matches!(e, Entry::Sep)).map(|o| idx + 1 + o)
    };
    let Some(j) = neighbor else { return false };
    if up && matches!(entries[j], Entry::Icons) && !icons::fits(entries, idx) { return false; }
    entries.swap(idx, j);
    true
}

/// Toggles a divider directly above `entries[idx]`. Returns false for the first non-separator item.
pub fn toggle_sep(entries: &mut Vec<Entry>, idx: usize) -> bool {
    if idx >= entries.len() || entries[idx].is_mark() || idx < split_icons(entries).0.len() { return false; }
    if matches!(entries[..idx].iter().rfind(|e| !matches!(e, Entry::Sep)), None | Some(Entry::Icons)) { return false; }
    if idx > 0 && matches!(entries[idx - 1], Entry::Sep) { entries.remove(idx - 1); } else { entries.insert(idx, Entry::Sep); }
    tidy_seps(entries);
    true
}

/// Removes `entries[idx]` (hides a built-in item or deletes a custom item).
pub fn remove(entries: &mut Vec<Entry>, idx: usize) -> bool {
    if idx >= entries.len() || entries[idx].is_mark() { return false; }
    entries.remove(idx);
    tidy_seps(entries);
    true
}

/// Adds a validated custom entry at the end of the main menu.
pub fn add_custom(entries: &mut Vec<Entry>, item: CustomItem) -> bool {
    let (label, exe) = (clean_field(&item.label), clean_field(&item.exe));
    if label.is_empty() || exe.is_empty() { return false; }
    let end = entries.iter().position(|e| matches!(e, Entry::More)).unwrap_or(entries.len());
    entries.insert(end, Entry::Custom(CustomItem { label, exe, args: clean_field(&item.args), scope: item.scope }));
    true
}

fn replace_placeholders(token: &str, path: &str, dir: &str, name: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(token.len()), token);
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some(a) = rest.strip_prefix("{path}") { out.push_str(path); rest = a; }
        else if let Some(a) = rest.strip_prefix("{dir}") { out.push_str(dir); rest = a; }
        else if let Some(a) = rest.strip_prefix("{name}") { out.push_str(name); rest = a; }
        else { out.push('{'); rest = &rest[1..]; }
    }
    out.push_str(rest); out
}

/// Splits `args` honoring double quotes and expands `{path}`, `{dir}`, and `{name}` in one pass per argument.
/// When `args` is empty, passes `[path]` directly.
pub fn expand_args(args: &str, path: &str, dir: &str, name: &str) -> Vec<String> {
    if args.trim().is_empty() { return vec![path.to_string()]; }
    let (mut out, mut cur, mut in_quotes, mut had) = (Vec::new(), String::new(), false, false);
    for ch in args.chars() {
        match ch {
            '"' => { in_quotes = !in_quotes; had = true; }
            c if c.is_whitespace() && !in_quotes => if had { out.push(replace_placeholders(&cur, path, dir, name)); cur.clear(); had = false; },
            c => { cur.push(c); had = true; }
        }
    }
    if had { out.push(replace_placeholders(&cur, path, dir, name)); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_or_invalid_only_uses_default_config() {
        assert_eq!(parse(""), default_order());
        assert_eq!(parse("# comment\n\n"), default_order());
        assert_eq!(parse("not_a_key\n---\ncustom = broken\n"), default_order());
        assert_eq!(parse_config(""), Config::default());
    }

    #[test]
    fn default_order_omits_default_hidden_items_only() {
        let def = default_order();
        for &item in CATALOG {
            let present = def.iter().any(|e| matches!(e, Entry::Builtin(x) if *x == item));
            assert_eq!(present, !item.default_hidden(), "mismatch for {:?}", item);
        }
    }

    #[test]
    fn serialize_and_parse_config_roundtrip_with_options_and_custom() {
        let mut cfg = Config { entries: default_order(), show_more_options: false, properties_bottom: false };
        set_icon_row(&mut cfg.entries, true);
        let copy_idx = cfg.entries.iter().position(|e| matches!(e, Entry::Builtin(Item::Copy))).unwrap();
        assert!(remove(&mut cfg.entries, copy_idx));
        assert!(add_custom(&mut cfg.entries, CustomItem {
            label: "Notepad++".into(),
            exe: r"C:\Tools\notepad++.exe".into(),
            args: "-n1 {path}".into(),
            scope: Scope::File,
        }));
        let txt = serialize_config(&cfg);
        assert!(txt.contains("option = show_more_options | false\n"));
        assert!(txt.contains("option = properties_bottom | false\n"));
        assert!(txt.contains("\ncut\npaste\nrename\ndelete\nicons\nopen\n"), "{txt}");
        assert!(txt.contains("-copy\n"));
        assert!(txt.contains("custom = Notepad++ | C:\\Tools\\notepad++.exe | -n1 {path} | file\n"));
        assert_eq!(parse_config(&txt), cfg);
    }

    #[test]
    fn option_only_file_keeps_default_entries() {
        let cfg = parse_config("option = show_more_options | false\n");
        assert_eq!(cfg.entries, default_order());
        assert!(!cfg.show_more_options);
        assert!(cfg.properties_bottom);
    }

    #[test]
    fn default_order_puts_secondary_actions_after_the_more_marker() {
        let def = default_order();
        let more = def.iter().position(|e| matches!(e, Entry::More)).expect("default order has a More marker");
        assert!(more > 0 && more < def.len() - 1);
        for item in [Item::Open, Item::Cut, Item::Copy, Item::Properties] {
            assert!(def[..more].iter().any(|e| matches!(e, Entry::Builtin(x) if *x == item)), "{item:?} in main menu");
        }
        for item in [Item::Print, Item::SendTo, Item::Zip, Item::Terminal] {
            assert!(def[more + 1..].iter().any(|e| matches!(e, Entry::Builtin(x) if *x == item)), "{item:?} in More actions");
        }
    }

    #[test]
    fn legacy_flat_config_resets_to_default() {
        let entries = parse("open\ncopy\nprint\n---\ncustom = Tool | C:\\tool.exe\nproperties\n");
        assert_eq!(entries, default_order());
        let cfg = parse_config("option = show_more_options | false\nopen\nprint\n");
        assert_eq!(cfg, Config::default());
        let text = serialize_config(&cfg);
        assert!(text.lines().any(|l| l == "more"));
        assert_eq!(parse_config(&text), cfg);
    }

    #[test]
    fn explicit_more_layout_is_not_reordered() {
        let entries = parse("print\nmore\nopen\n");
        let pos = |item: Item| entries.iter().position(|e| matches!(e, Entry::Builtin(x) if *x == item)).unwrap();
        let more = entries.iter().position(|e| matches!(e, Entry::More)).unwrap();
        assert!(pos(Item::Print) < more && more < pos(Item::Open));
    }

    #[test]
    fn shift_crosses_the_more_marker_but_does_not_move_it() {
        let mut entries = vec![Entry::Builtin(Item::Open), Entry::More, Entry::Builtin(Item::Print)];
        assert!(shift(&mut entries, 2, true));
        assert_eq!(entries, vec![Entry::Builtin(Item::Open), Entry::Builtin(Item::Print), Entry::More]);
        assert!(!shift(&mut entries, 2, true));
        assert!(shift(&mut entries, 1, false));
        assert_eq!(entries, vec![Entry::Builtin(Item::Open), Entry::More, Entry::Builtin(Item::Print)]);
        assert!(!remove(&mut entries, 1));
        assert!(!toggle_sep(&mut entries, 1));
    }

    #[test]
    fn unmentioned_builtins_append_only_non_default_hidden_and_last_line_wins() {
        let entries = parse("copy\n-delete\n-copy\nmore\n");
        assert!(!entries.iter().any(|e| matches!(e, Entry::Builtin(Item::Copy))));
        assert!(entries.iter().any(|e| matches!(e, Entry::Builtin(Item::Rename))));
        assert!(entries.iter().any(|e| matches!(e, Entry::Builtin(Item::Print))));
        assert!(!entries.iter().any(|e| matches!(e, Entry::Builtin(Item::Delete))));
        assert!(!entries.iter().any(|e| matches!(e, Entry::Builtin(Item::Checksum))));
        let re_enabled = parse("-copy\ncopy\nchecksum\nmore\n");
        assert!(re_enabled.iter().any(|e| matches!(e, Entry::Builtin(Item::Copy))));
        assert!(re_enabled.iter().any(|e| matches!(e, Entry::Builtin(Item::Checksum))));
    }

    #[test]
    fn shift_and_toggle_sep_work_across_dividers() {
        let mut entries = vec![
            Entry::Builtin(Item::Open),
            Entry::Sep,
            Entry::Builtin(Item::Copy),
            Entry::Builtin(Item::Delete),
        ];
        assert!(shift(&mut entries, 2, true));
        assert_eq!(entries[0], Entry::Builtin(Item::Copy));
        assert_eq!(entries[2], Entry::Builtin(Item::Open));
        assert!(!toggle_sep(&mut entries, 0));
        assert!(toggle_sep(&mut entries, 2));
        assert_eq!(entries, vec![Entry::Builtin(Item::Copy), Entry::Builtin(Item::Open), Entry::Builtin(Item::Delete)]);
        assert!(toggle_sep(&mut entries, 1));
        assert_eq!(entries[1], Entry::Sep);
    }

    #[test]
    fn shown_collapses_dividers_when_items_are_filtered_out() {
        let entries = vec![
            Entry::Builtin(Item::Open),
            Entry::Sep,
            Entry::Builtin(Item::Copy),
            Entry::Sep,
            Entry::Builtin(Item::Delete),
        ];
        let vis = shown(&entries, |e| !matches!(e, Entry::Builtin(Item::Copy)));
        assert_eq!(vis, vec![(0, false), (4, true)]);
    }

    #[test]
    fn expand_args_handles_quotes_spaces_and_single_pass_placeholders() {
        assert_eq!(expand_args("", r"C:\My Docs\a.txt", r"C:\My Docs", "a.txt"), vec![r"C:\My Docs\a.txt"]);
        assert_eq!(
            expand_args(r#"--open "{path}" --dir {dir} --name "{name}""#, r"C:\My Docs\a.txt", r"C:\My Docs", "a.txt"),
            vec!["--open", r"C:\My Docs\a.txt", "--dir", r"C:\My Docs", "--name", "a.txt"]
        );
        assert_eq!(
            expand_args("{path}", r"C:\{dir}\{name}.txt", r"C:\other", "other.txt"),
            vec![r"C:\{dir}\{name}.txt"]
        );
    }

    #[test]
    fn parse_custom_line_validates_and_defaults_optional_fields() {
        assert!(parse_custom_line("OnlyLabel").is_none());
        assert!(parse_custom_line(" | cmd.exe").is_none());
        let c = parse_custom_line("My App | C:\\app.exe").unwrap();
        assert_eq!(c, CustomItem { label: "My App".into(), exe: r"C:\app.exe".into(), args: String::new(), scope: Scope::All });
        let c2 = parse_custom_line("Dir Tool | C:\\tool.exe | {dir} | dir").unwrap();
        assert_eq!(c2.scope, Scope::Dir);
        assert!(c2.scope.matches(false, true));
        assert!(!c2.scope.matches(true, false));
    }
}
