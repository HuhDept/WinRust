//! Pure model for the taskbar right-click menu (`%APPDATA%\topbar-barmenu.txt`).
//! Shared between `topbar` and `rust-settings` so both agree on keys, defaults, order math, and labels.

use crate::{t, tr};

pub const SKIP_END_CONFIRM_FILE: &str = "topbar-skip-end-confirm.txt";

pub fn end_confirm_label() -> &'static str {
    tr!("common_lib.end_confirm_label")
}

pub fn end_confirm_hint() -> &'static str {
    tr!("common_lib.end_confirm_hint")
}

/// One item of the bar's right-click menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Cascade,
    Stacked,
    SideBySide,
    ShowDesktop,
    TaskMgr,
    Lock,
    BarSettings,
    QuickSettings,
    WinSettings,
    Personalization,
    DiskCleaner,
    Hardware,
    Opacity,
    Oxid,
    Purge,
    CloseBar,
}

/// One line of the saved order: a menu item, or a divider between two rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    Item(Item),
    Divider,
}

use Item::*;

/// The catalog in its default order: Windows 10 items first, then WinRust items.
pub const CATALOG: [Item; 16] = [
    Cascade, Stacked, SideBySide, ShowDesktop, TaskMgr, Lock, BarSettings, QuickSettings,
    WinSettings, Personalization, DiskCleaner, Hardware, Opacity, Oxid, Purge, CloseBar,
];

/// Not on the menu until the user adds them in "Bar menu" (the window arrangers take their "Undo" row with them).
pub const OFF: [Item; 7] = [Cascade, Stacked, SideBySide, ShowDesktop, Lock, Opacity, CloseBar];

/// Stable key stored in `topbar-barmenu.txt`.
pub fn key(i: Item) -> &'static str {
    match i {
        Cascade => "cascade",
        Stacked => "stacked",
        SideBySide => "sidebyside",
        ShowDesktop => "showdesk",
        TaskMgr => "taskmgr",
        Lock => "lock",
        BarSettings => "bars",
        QuickSettings => "quicksettings",
        WinSettings => "winset",
        Personalization => "person",
        DiskCleaner => "disk",
        Hardware => "hardware",
        Opacity => "opacity",
        Oxid => "oxid",
        Purge => "purge",
        CloseBar => "close",
    }
}

fn from_key(s: &str) -> Option<Item> {
    CATALOG.iter().copied().find(|&i| key(i) == s)
}

/// Localized label shown in the right-click menu and both settings editors.
pub fn label(i: Item, op: u8) -> String {
    match i {
        Cascade => tr!("common_lib.cascade_windows").to_string(),
        Stacked => tr!("common_lib.show_windows_stacked").to_string(),
        SideBySide => tr!("common_lib.show_windows_side_by_side").to_string(),
        ShowDesktop => tr!("common_lib.show_the_desktop").to_string(),
        TaskMgr => tr!("common_lib.task_manager").to_string(),
        Lock => tr!("common_lib.lock_the_taskbar").to_string(),
        BarSettings => tr!("common_lib.bar_settings").to_string(),
        QuickSettings => tr!("common_lib.quick_settings").to_string(),
        WinSettings => tr!("common_lib.windows_settings").to_string(),
        Personalization => tr!("common_lib.personalization").to_string(),
        DiskCleaner => tr!("common_lib.disk_cleaner").to_string(),
        Hardware => tr!("common_lib.safely_remove_hardware").to_string(),
        Opacity => trf!("common_lib.bar_opacity_next", op),
        Oxid => tr!("common_lib.oxid_settings").to_string(),
        Purge => t!("Удалить мусор Windows (необратимо)", "Remove Windows junk (irreversible)", lo: "ລຶບສ່ວນເກີນ Windows (ກູ້ຄືນບໍ່ໄດ້)", ar: "إزالة زوائد Windows (لا يمكن التراجع)", ja: "Windows の不要なものを削除 (元に戻せません)", pt: "Remover lixo do Windows (irreversível)", zh: "删除 Windows 垃圾文件（不可恢复）", es: "Quitar la basura de Windows (irreversible)", de: "Windows-Ballast entfernen (nicht umkehrbar)", fr: "Supprimer les éléments superflus de Windows (irréversible)", tr: "Windows kalıntılarını sil (geri alınamaz)", tw: "移除 Windows 內建應用程式（無法復原）", uk: "Видалити непотріб Windows (незворотно)", pl: "Usuń zbędne dodatki Windows (nieodwracalne)").to_string().to_string(),
        CloseBar => tr!("common_lib.close_the_bar").to_string(),
    }
}

/// Default Windows 10-like menu order with section breaks.
pub fn default_order() -> Vec<Entry> {
    let mut v = Vec::new();
    for i in CATALOG {
        if OFF.contains(&i) { continue; }
        if matches!(i, BarSettings | Purge) { v.push(Entry::Divider); }
        v.push(Entry::Item(i));
    }
    v
}

fn is_divider(l: &str) -> bool {
    l.len() >= 2 && l.chars().all(|c| c == '-')
}

/// Parses `topbar-barmenu.txt`; empty text yields `default_order()`.
pub fn parse(text: &str) -> Vec<Entry> {
    if text.trim().is_empty() { return default_order(); }
    let mut named: Vec<(bool, &str)> = Vec::new();
    let mut divs: Vec<usize> = Vec::new();
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if is_divider(l) { divs.push(named.len()); continue; }
        let (on, k) = l.strip_prefix('-').map_or((true, l), |k| (false, k.trim()));
        if from_key(k).is_some() { named.push((on, k)); }
    }
    let (mut seen, mut on_last) = (Vec::new(), Vec::new());
    for (on, k) in &named {
        let it = from_key(k).unwrap();
        match seen.iter().position(|&x| x == it) {
            Some(p) => on_last[p] = *on,
            None => { seen.push(it); on_last.push(*on); }
        }
    }
    let (mut v, mut emitted, mut next_div) = (Vec::new(), Vec::new(), 0);
    for (p, &(_, k)) in named.iter().enumerate() {
        while next_div < divs.len() && divs[next_div] == p { v.push(Entry::Divider); next_div += 1; }
        let it = from_key(k).unwrap();
        let sp = seen.iter().position(|&x| x == it).unwrap();
        if on_last[sp] && !emitted.contains(&it) { v.push(Entry::Item(it)); emitted.push(it); }
    }
    while next_div < divs.len() && divs[next_div] == named.len() { v.push(Entry::Divider); next_div += 1; }
    for i in CATALOG {
        if !seen.contains(&i) && !OFF.contains(&i) { v.push(Entry::Item(i)); }
    }
    v
}

/// Serializes entries back to `topbar-barmenu.txt`, dropping redundant dividers and appending `-key` for hidden items.
pub fn serialize(entries: &[Entry]) -> String {
    let (mut s, mut pending) = (String::new(), false);
    for e in entries {
        match *e {
            Entry::Divider => pending = true,
            Entry::Item(i) => {
                if pending && !s.is_empty() { s.push_str("---\n"); }
                pending = false;
                s.push_str(key(i));
                s.push('\n');
            }
        }
    }
    for i in CATALOG {
        if !entries.iter().any(|e| matches!(e, Entry::Item(x) if *x == i)) {
            s.push('-');
            s.push_str(key(i));
            s.push('\n');
        }
    }
    s
}

/// Shown items paired with whether a divider stands above them.
pub fn shown(entries: &[Entry], available: impl Fn(Item) -> bool) -> Vec<(Item, bool)> {
    let (mut v, mut pending) = (Vec::new(), false);
    for e in entries {
        match *e {
            Entry::Divider => if !v.is_empty() { pending = true; },
            Entry::Item(i) => {
                if available(i) { v.push((i, pending)); }
                pending = false;
            }
        }
    }
    v
}

/// Moves `i` one item up or down (wrapping at ends) while keeping dividers in place.
pub fn shifted(entries: &mut [Entry], i: Item, up: bool) -> bool {
    let Some(p) = entries.iter().position(|e| matches!(e, Entry::Item(x) if *x == i)) else { return false };
    let places: Vec<usize> = entries.iter().enumerate().filter(|(_, e)| matches!(e, Entry::Item(_))).map(|(p, _)| p).collect();
    let Some(k) = places.iter().position(|&x| x == p) else { return false };
    let n = places.len();
    if n < 2 { return true; }
    let other = places[if up { if k == 0 { n - 1 } else { k - 1 } } else { (k + 1) % n }];
    entries.swap(p, other);
    true
}

/// Toggles a divider directly above `i` (ignored on row 0).
pub fn divided(entries: &mut Vec<Entry>, i: Item) -> bool {
    let Some(p) = entries.iter().position(|e| matches!(e, Entry::Item(x) if *x == i)) else { return false };
    if p == 0 { return false; }
    if matches!(entries[p - 1], Entry::Divider) { entries.remove(p - 1); return false; }
    entries.insert(p, Entry::Divider);
    true
}

/// Whether a divider stands directly above `i` in `entries`.
pub fn has_divider_above(entries: &[Entry], i: Item) -> bool {
    match entries.iter().position(|e| matches!(e, Entry::Item(x) if *x == i)) {
        Some(0) | None => false,
        Some(p) => matches!(entries[p - 1], Entry::Divider),
    }
}
