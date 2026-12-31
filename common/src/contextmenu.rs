//! Shared Explorer quick context menu order and custom actions (`%APPDATA%\WinRust\context-menu.txt`).
//! Used by both `rust-explorer` (rendering/running the right-click menu) and `rust-settings` (customizing it).

use crate::{tr, user_fs};
use std::{collections::HashSet, path::PathBuf};

/// Every built-in action in rust-explorer's quick right-click menu.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Item {
    Open, RunAs, Edit, RunPs, OpenTab, OpenWith, Wallpaper, Location,
    Cut, Copy, CopyPath, Share, Goto, Shortcut, SendToDesktop, Rename, Delete,
    Extract, Zip, Terminal, Code, Pin, StartPin, Label,
    CalcSize, Checksum, Properties,
}

/// Every built-in item in default display order.
pub const CATALOG: &[Item] = &[
    Item::Open, Item::RunAs, Item::Edit, Item::RunPs, Item::OpenTab, Item::OpenWith, Item::Wallpaper, Item::Location,
    Item::Cut, Item::Copy, Item::CopyPath, Item::Share, Item::Goto, Item::Shortcut, Item::SendToDesktop, Item::Rename, Item::Delete,
    Item::Extract, Item::Zip, Item::Terminal, Item::Code, Item::Pin, Item::StartPin, Item::Label,
    Item::CalcSize, Item::Checksum, Item::Properties,
];

impl Item {
    pub fn key(self) -> &'static str {
        match self {
            Self::Open => "open", Self::RunAs => "runas", Self::Edit => "edit", Self::RunPs => "run_ps",
            Self::OpenTab => "open_tab", Self::OpenWith => "open_with", Self::Wallpaper => "wallpaper", Self::Location => "location",
            Self::Cut => "cut", Self::Copy => "copy", Self::CopyPath => "copy_path", Self::Share => "share",
            Self::Goto => "goto", Self::Shortcut => "shortcut", Self::SendToDesktop => "send_to_desktop",
            Self::Rename => "rename", Self::Delete => "delete", Self::Extract => "extract", Self::Zip => "zip",
            Self::Terminal => "terminal", Self::Code => "code", Self::Pin => "pin", Self::StartPin => "start_pin",
            Self::Label => "label", Self::CalcSize => "calc_size", Self::Checksum => "checksum", Self::Properties => "properties",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> { CATALOG.iter().copied().find(|i| i.key() == s) }

    /// Localized name shown in the Settings context-menu editor.
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => tr!("common_lib.ctx_open"), Self::RunAs => tr!("common_lib.ctx_run_as_admin"),
            Self::Edit => tr!("common_lib.ctx_edit"), Self::RunPs => tr!("common_lib.ctx_run_ps"),
            Self::OpenTab => tr!("common_lib.ctx_open_tab"), Self::OpenWith => tr!("common_lib.ctx_open_with"),
            Self::Wallpaper => tr!("common_lib.ctx_wallpaper"), Self::Location => tr!("common_lib.ctx_open_location"),
            Self::Cut => tr!("common_lib.ctx_cut"), Self::Copy => tr!("common_lib.ctx_copy"),
            Self::CopyPath => tr!("common_lib.ctx_copy_path"), Self::Share => tr!("common_lib.ctx_share"),
            Self::Goto => tr!("common_lib.ctx_goto"), Self::Shortcut => tr!("common_lib.ctx_shortcut"),
            Self::SendToDesktop => tr!("common_lib.ctx_send_to_desktop"), Self::Rename => tr!("common_lib.ctx_rename"),
            Self::Delete => tr!("common_lib.ctx_delete"), Self::Extract => tr!("common_lib.ctx_extract"),
            Self::Zip => tr!("common_lib.ctx_zip"), Self::Terminal => tr!("common_lib.ctx_terminal"),
            Self::Code => tr!("common_lib.ctx_code"), Self::Pin => tr!("common_lib.ctx_pin"),
            Self::StartPin => tr!("common_lib.ctx_start_pin"), Self::Label => tr!("common_lib.ctx_label"),
            Self::CalcSize => tr!("common_lib.ctx_calc_size"), Self::Checksum => tr!("common_lib.ctx_checksum"),
            Self::Properties => tr!("common_lib.ctx_properties"),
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
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Entry { Builtin(Item), Custom(CustomItem), Sep }

impl Entry {
    pub fn display_label(&self) -> String {
        match self { Self::Builtin(i) => i.label().to_string(), Self::Custom(c) => c.label.clone(), Self::Sep => String::new() }
    }
}

/// Default quick-menu order matching rust-explorer's built-in layout.
pub fn default_order() -> Vec<Entry> {
    use Entry::{Builtin as B, Sep};
    use Item::*;
    vec![
        B(Open), B(RunAs), B(Edit), B(RunPs), B(OpenTab), B(OpenWith), B(Wallpaper), B(Location),
        Sep,
        B(Cut), B(Copy), B(CopyPath), B(Share), B(Goto), B(Shortcut), B(SendToDesktop), B(Rename), B(Delete),
        Sep,
        B(Extract), B(Zip), B(Terminal), B(Code), B(Pin), B(StartPin), B(Label),
        Sep,
        B(CalcSize), B(Checksum), B(Properties),
    ]
}

fn clean_field(s: &str) -> String {
    s.trim().chars().filter(|&c| !c.is_control() && c != '|').collect::<String>().trim().to_string()
}

/// Parses `"Label | Executable | [Args] | [all/file/dir]"` into a `CustomItem`.
pub fn parse_custom_line(spec: &str) -> Option<CustomItem> {
    let mut parts = spec.split('|');
    let (label, exe) = (clean_field(parts.next()?), clean_field(parts.next()?));
    if label.is_empty() || exe.is_empty() { return None; }
    let (args, scope) = (parts.next().map(clean_field).unwrap_or_default(), parts.next().map(Scope::from_key).unwrap_or(Scope::All));
    Some(CustomItem { label, exe, args, scope })
}

/// Parses `%APPDATA%\WinRust\context-menu.txt`. Empty or unrecognized-only text falls back to `default_order()`.
/// Unmentioned built-ins are appended unless explicitly hidden with `-key` (last line wins on conflicts).
pub fn parse(text: &str) -> Vec<Entry> {
    let (mut out, mut seen, mut hidden, mut any) = (Vec::new(), HashSet::new(), HashSet::new(), false);
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        if line == "---" {
            out.push(Entry::Sep);
        } else if let Some(rest) = line.strip_prefix('-') {
            if let Some(item) = Item::from_key(rest.trim()) {
                any = true;
                if seen.remove(&item) { out.retain(|e| !matches!(e, Entry::Builtin(x) if *x == item)); }
                hidden.insert(item);
            }
        } else if let Some(rest) = line.strip_prefix("custom").and_then(|s| s.trim_start().strip_prefix('=')) {
            if let Some(custom) = parse_custom_line(rest) { any = true; out.push(Entry::Custom(custom)); }
        } else if let Some(item) = Item::from_key(line) {
            any = true;
            hidden.remove(&item);
            if seen.insert(item) { out.push(Entry::Builtin(item)); }
        }
    }
    if !any { return default_order(); }
    for &item in CATALOG {
        if !seen.contains(&item) && !hidden.contains(&item) { out.push(Entry::Builtin(item)); }
    }
    tidy_seps(&mut out);
    out
}

/// Serializes `entries` to plain text for `%APPDATA%\WinRust\context-menu.txt`.
pub fn serialize(entries: &[Entry]) -> String {
    let mut s = String::from(
        "# WinRust Explorer context menu (one key per line, --- for a divider, -key to hide)\n\
         # Custom entries: custom = Label | Executable | Args ({path}, {dir}, {name}) | all/file/dir\n",
    );
    let (mut prev_sep, mut present) = (true, HashSet::new());
    for e in entries {
        match e {
            Entry::Sep if !prev_sep => { s.push_str("---\n"); prev_sep = true; }
            Entry::Sep => {}
            Entry::Builtin(item) => {
                present.insert(*item);
                s.push_str(item.key());
                s.push('\n');
                prev_sep = false;
            }
            Entry::Custom(c) => {
                let (label, exe, args) = (clean_field(&c.label), clean_field(&c.exe), clean_field(&c.args));
                if label.is_empty() || exe.is_empty() { continue; }
                s.push_str(&format!("custom = {label} | {exe}"));
                if !args.is_empty() || c.scope != Scope::All { s.push_str(&format!(" | {args}")); }
                if c.scope != Scope::All { s.push_str(&format!(" | {}", c.scope.key())); }
                s.push('\n');
                prev_sep = false;
            }
        }
    }
    if s.ends_with("---\n") { s.truncate(s.len() - 4); }
    for &item in CATALOG {
        if !present.contains(&item) { s.push_str(&format!("-{}\n", item.key())); }
    }
    s
}

/// Removes leading, consecutive, and trailing separators.
fn tidy_seps(entries: &mut Vec<Entry>) {
    let (mut out, mut prev_sep) = (Vec::with_capacity(entries.len()), true);
    for e in entries.drain(..) {
        match e {
            Entry::Sep if prev_sep => {}
            Entry::Sep => { out.push(Entry::Sep); prev_sep = true; }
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

/// Moves `entries[idx]` one non-separator slot up or down.
pub fn shift(entries: &mut [Entry], idx: usize, up: bool) -> bool {
    if idx >= entries.len() || matches!(entries[idx], Entry::Sep) { return false; }
    let neighbor = if up {
        entries[..idx].iter().rposition(|e| !matches!(e, Entry::Sep))
    } else {
        entries[idx + 1..].iter().position(|e| !matches!(e, Entry::Sep)).map(|o| idx + 1 + o)
    };
    let Some(j) = neighbor else { return false };
    entries.swap(idx, j);
    true
}

/// Toggles a divider directly above `entries[idx]`. Returns false for the first non-separator item.
pub fn toggle_sep(entries: &mut Vec<Entry>, idx: usize) -> bool {
    if idx >= entries.len() || matches!(entries[idx], Entry::Sep) { return false; }
    if !entries[..idx].iter().any(|e| !matches!(e, Entry::Sep)) { return false; }
    if idx > 0 && matches!(entries[idx - 1], Entry::Sep) { entries.remove(idx - 1); } else { entries.insert(idx, Entry::Sep); }
    tidy_seps(entries);
    true
}

/// Removes `entries[idx]` (hides a built-in item or deletes a custom item).
pub fn remove(entries: &mut Vec<Entry>, idx: usize) -> bool {
    if idx >= entries.len() || matches!(entries[idx], Entry::Sep) { return false; }
    entries.remove(idx);
    tidy_seps(entries);
    true
}

/// Restores a hidden built-in item at the end of `entries`.
pub fn restore(entries: &mut Vec<Entry>, item: Item) -> bool {
    if entries.iter().any(|e| matches!(e, Entry::Builtin(x) if *x == item)) { return false; }
    entries.push(Entry::Builtin(item));
    true
}

/// Appends a validated custom entry.
pub fn add_custom(entries: &mut Vec<Entry>, item: CustomItem) -> bool {
    let (label, exe) = (clean_field(&item.label), clean_field(&item.exe));
    if label.is_empty() || exe.is_empty() { return false; }
    entries.push(Entry::Custom(CustomItem { label, exe, args: clean_field(&item.args), scope: item.scope }));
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

/// Path to `%APPDATA%\WinRust\context-menu.txt`.
pub fn config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").filter(|v| !v.is_empty()).map(|a| PathBuf::from(a).join("WinRust").join("context-menu.txt"))
}

/// Loads the user's context-menu configuration (or defaults when absent).
pub fn load() -> Vec<Entry> { parse(&config_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default()) }

/// Atomically writes the context-menu configuration to `%APPDATA%\WinRust\context-menu.txt` with user rights.
pub fn save(entries: &[Entry]) -> std::io::Result<()> {
    let Some(path) = config_path() else { return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "APPDATA is not set")); };
    if let Some(parent) = path.parent() { user_fs::create_dir_all(parent)?; }
    user_fs::write_atomic(path, serialize(entries))
}

/// Restores default context-menu configuration by removing `%APPDATA%\WinRust\context-menu.txt` with user rights.
pub fn reset() -> std::io::Result<()> {
    let Some(path) = config_path() else { return Ok(()) };
    match user_fs::remove_file(path) { Ok(()) => Ok(()), Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()), Err(e) => Err(e) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_or_invalid_only_uses_default_order() {
        assert_eq!(parse(""), default_order());
        assert_eq!(parse("# comment\n\n"), default_order());
        assert_eq!(parse("not_a_key\n---\ncustom = broken\n"), default_order());
    }

    #[test]
    fn serialize_and_parse_roundtrip_with_hidden_and_custom() {
        let mut entries = default_order();
        let copy_idx = entries.iter().position(|e| matches!(e, Entry::Builtin(Item::Copy))).unwrap();
        assert!(remove(&mut entries, copy_idx));
        assert!(add_custom(&mut entries, CustomItem {
            label: "Notepad++".into(),
            exe: r"C:\Tools\notepad++.exe".into(),
            args: "-n1 {path}".into(),
            scope: Scope::File,
        }));
        let txt = serialize(&entries);
        assert!(txt.contains("-copy\n"));
        assert!(txt.contains("custom = Notepad++ | C:\\Tools\\notepad++.exe | -n1 {path} | file\n"));
        assert_eq!(parse(&txt), entries);
    }

    #[test]
    fn unmentioned_builtins_append_and_last_line_wins_on_conflict() {
        let entries = parse("copy\n-delete\n-copy\n");
        assert!(!entries.iter().any(|e| matches!(e, Entry::Builtin(Item::Copy))));
        assert!(entries.iter().any(|e| matches!(e, Entry::Builtin(Item::Rename))));
        assert!(!entries.iter().any(|e| matches!(e, Entry::Builtin(Item::Delete))));
        let re_enabled = parse("-copy\ncopy\n");
        assert!(re_enabled.iter().any(|e| matches!(e, Entry::Builtin(Item::Copy))));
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
