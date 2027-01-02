//! Persistence and text parser/serializer for `%APPDATA%\WinRust\context-menu.txt`.

use super::{clean_field, default_order, tidy_seps, Config, CustomItem, Entry, Item, Scope, CATALOG};
use crate::user_fs;
use std::{collections::HashSet, path::PathBuf};

/// Parses `"Label | Executable | [Args] | [all/file/dir]"` into a `CustomItem`.
pub fn parse_custom_line(spec: &str) -> Option<CustomItem> {
    let mut parts = spec.split('|');
    let (label, exe) = (clean_field(parts.next()?), clean_field(parts.next()?));
    if label.is_empty() || exe.is_empty() { return None; }
    let args = parts.next().map(clean_field).unwrap_or_default();
    let scope = parts.next().map(Scope::from_key).unwrap_or(Scope::All);
    Some(CustomItem { label, exe, args, scope })
}

fn parse_bool(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn parse_option_line(spec: &str) -> Option<(&str, bool)> {
    let (key, val) = spec.split_once('|').or_else(|| spec.split_once('='))?;
    Some((key.trim(), parse_bool(val)?))
}

/// Parses `%APPDATA%\WinRust\context-menu.txt` into a full `Config`.
/// Empty or unrecognized entry lines fall back to `default_order()`.
/// Unmentioned default-visible built-ins are appended unless explicitly hidden with `-key`.
/// A saved flat config without `more` is treated as the old format and reset to the defaults.
pub fn parse_config(text: &str) -> Config {
    if is_legacy_flat(text) { return Config::default(); }
    let (mut out, mut seen, mut hidden, mut any_entry) = (Vec::new(), HashSet::new(), HashSet::new(), false);
    let (mut show_more_options, mut properties_bottom) = (true, true);
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        if line == "---" {
            out.push(Entry::Sep);
        } else if line == "more" {
            any_entry = true;
            if !out.iter().any(|e| matches!(e, Entry::More)) { out.push(Entry::More); }
        } else if line == "icons" {
            any_entry = true;
            if !out.iter().any(|e| matches!(e, Entry::Icons | Entry::More)) { out.push(Entry::Icons); }
        } else if let Some(rest) = line.strip_prefix('-') {
            if let Some(item) = Item::from_key(rest.trim()) {
                any_entry = true;
                if seen.remove(&item) { out.retain(|e| !matches!(e, Entry::Builtin(x) if *x == item)); }
                hidden.insert(item);
            }
        } else if let Some(rest) = line.strip_prefix("option").and_then(|s| s.trim_start().strip_prefix('=')) {
            if let Some((k, v)) = parse_option_line(rest) {
                match k {
                    "show_more_options" => show_more_options = v,
                    "properties_bottom" => properties_bottom = v,
                    _ => {}
                }
            }
        } else if let Some(rest) = line.strip_prefix("custom").and_then(|s| s.trim_start().strip_prefix('=')) {
            if let Some(custom) = parse_custom_line(rest) { any_entry = true; out.push(Entry::Custom(custom)); }
        } else if let Some(item) = Item::from_key(line) {
            any_entry = true;
            hidden.remove(&item);
            if seen.insert(item) { out.push(Entry::Builtin(item)); }
        }
    }
    if !any_entry {
        return Config { entries: default_order(), show_more_options, properties_bottom };
    }
    for &item in CATALOG {
        if !seen.contains(&item) && !hidden.contains(&item) && !item.default_hidden() {
            out.push(Entry::Builtin(item));
        }
    }
    tidy_seps(&mut out);
    Config { entries: out, show_more_options, properties_bottom }
}

/// Parses only the menu entries from `%APPDATA%\WinRust\context-menu.txt`.
pub fn parse(text: &str) -> Vec<Entry> { parse_config(text).entries }

/// Serializes `cfg` to plain text for `%APPDATA%\WinRust\context-menu.txt`.
pub fn serialize_config(cfg: &Config) -> String {
    let mut s = String::from(
        "# WinRust Explorer context menu (one key per line, --- for a divider, more for the More actions submenu, -key to hide)\n\
         # The keys above a line with icons are a row of icons at the top of the menu\n\
         # Custom entries: custom = Label | Executable | Args ({path}, {dir}, {name}) | all/file/dir\n\
         # Options: option = show_more_options | true/false, option = properties_bottom | true/false\n",
    );
    s.push_str(&format!("option = show_more_options | {}\n", cfg.show_more_options));
    s.push_str(&format!("option = properties_bottom | {}\n", cfg.properties_bottom));
    let (mut prev_sep, mut present) = (true, HashSet::new());
    for e in &cfg.entries {
        match e {
            Entry::Sep if !prev_sep => { s.push_str("---\n"); prev_sep = true; }
            Entry::Sep => {}
            Entry::Icons => { s.push_str("icons\n"); prev_sep = true; }
            Entry::More => { s.push_str("more\n"); prev_sep = false; }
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

/// Serializes `entries` with default layout options.
pub fn serialize(entries: &[Entry]) -> String {
    serialize_config(&Config { entries: entries.to_vec(), ..Config::default() })
}

/// Path to `%APPDATA%\WinRust\context-menu.txt`.
pub fn config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").filter(|v| !v.is_empty()).map(|a| PathBuf::from(a).join("WinRust").join("context-menu.txt"))
}

fn has_saved_entries(text: &str) -> bool {
    text.lines().map(str::trim).any(|line| {
        line.starts_with('-') || line.starts_with("custom") || Item::from_key(line).is_some()
    })
}

fn is_legacy_flat(text: &str) -> bool {
    has_saved_entries(text) && !text.lines().any(|line| line.trim() == "more")
}

/// Loads the user's full context-menu configuration (or defaults when absent).
/// An old flat config without `more` is replaced with the default compact config once.
pub fn load_config() -> Config {
    let text = config_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    if is_legacy_flat(&text) {
        let cfg = Config::default();
        let _ = save_config(&cfg);
        return cfg;
    }
    parse_config(&text)
}

/// Loads the user's context-menu entries (or defaults when absent).
pub fn load() -> Vec<Entry> { load_config().entries }

/// Atomically writes the full context-menu configuration to `%APPDATA%\WinRust\context-menu.txt` with user rights.
pub fn save_config(cfg: &Config) -> std::io::Result<()> {
    let Some(path) = config_path() else { return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "APPDATA is not set")); };
    if let Some(parent) = path.parent() { user_fs::create_dir_all(parent)?; }
    user_fs::write_atomic(path, serialize_config(cfg))
}

/// Atomically writes `entries` while preserving existing layout options.
pub fn save(entries: &[Entry]) -> std::io::Result<()> {
    let mut cfg = load_config();
    cfg.entries = entries.to_vec();
    save_config(&cfg)
}

/// Restores default context-menu configuration by removing `%APPDATA%\WinRust\context-menu.txt` with user rights.
pub fn reset() -> std::io::Result<()> {
    let Some(path) = config_path() else { return Ok(()) };
    match user_fs::remove_file(path) { Ok(()) => Ok(()), Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()), Err(e) => Err(e) }
}
