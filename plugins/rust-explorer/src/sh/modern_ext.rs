//! Packaged app extensions (`IExplorerCommand`) for the quick context menu.
//! Commands are activated out of process, queried once, and invoked after the pick.

use std::path::{Path, PathBuf};
use windows::{
    core::{GUID, Interface, PCWSTR, PWSTR},
    Win32::{
        Foundation::E_NOTIMPL,
        System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, CoTaskMemFree},
        UI::Shell::{
            ECF_HASSUBCOMMANDS, ECF_ISSEPARATOR, ECF_SEPARATORAFTER, ECF_SEPARATORBEFORE,
            ECS_CHECKED, ECS_DISABLED, ECS_HIDDEN, IExplorerCommand, IExplorerCommandState,
            IInitializeCommand, IShellItemArray, SHCreateShellItemArrayFromIDLists, SHGetIDListFromObject,
        },
    },
};
use winrust_common::contextmenu::PackagedCommand;

use super::modern_icon::{self, MenuIcon};
pub(super) use super::modern_render::ModernCommands;
use super::modern_render::{ModernItem, ModernRow, ModernRows};

const MAX_DEPTH: usize = 4;
const MAX_ROWS: usize = 128;

fn take_pwstr(p: PWSTR) -> String {
    if p.is_null() { return String::new(); }
    unsafe {
        let s = p.to_string().ok().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

fn activate(guid: GUID, verb: &str) -> Option<IExplorerCommand> {
    let command: IExplorerCommand = unsafe { CoCreateInstance(&guid, None, CLSCTX_LOCAL_SERVER) }.ok()?;
    if !verb.is_empty()
        && let Ok(init) = command.cast::<IInitializeCommand>()
    {
        let wide: Vec<u16> = verb.encode_utf16().chain([0]).collect();
        let ok = unsafe {
            init.Initialize(
                PCWSTR(wide.as_ptr()),
                None::<&windows::Win32::System::Com::StructuredStorage::IPropertyBag>,
            )
        };
        if ok.is_err() { return None; }
    }
    Some(command)
}

fn state_of(command: &IExplorerCommand, selection: &IShellItemArray) -> Option<u32> {
    match unsafe { command.GetState(selection, true) } {
        Ok(state) => Some(state),
        Err(e) if e.code() == E_NOTIMPL => {
            let state: IExplorerCommandState = command.cast().ok()?;
            unsafe { state.GetState(selection, true) }.ok()
        }
        Err(_) => None,
    }
}

fn flag(flags: u32, bit: i32) -> bool {
    flags & bit as u32 != 0
}

fn item_row(title: String, state: u32, icon: Option<MenuIcon>, command: IExplorerCommand, selection: &IShellItemArray) -> ModernRow {
    ModernRow::Item(ModernItem {
        title,
        enabled: state & ECS_DISABLED.0 as u32 == 0,
        checked: state & ECS_CHECKED.0 as u32 != 0,
        icon,
        command,
        selection: selection.clone(),
    })
}

fn children_of(command: &IExplorerCommand, selection: &IShellItemArray, depth: usize, budget: &mut usize) -> Vec<ModernRow> {
    let Ok(enumerator) = (unsafe { command.EnumSubCommands() }) else { return Vec::new() };
    let mut rows = Vec::new();
    loop {
        if *budget == 0 { break; }
        let mut batch = [None];
        let mut fetched = 0u32;
        let hr = unsafe { enumerator.Next(&mut batch, Some(&mut fetched)) };
        if hr.is_err() || fetched == 0 { break; }
        let Some(child) = batch[0].take() else { break };
        rows.extend(collect_command(child, selection, None, None, depth + 1, budget));
    }
    trim_seps(&mut rows);
    rows
}

fn collect_command(
    command: IExplorerCommand,
    selection: &IShellItemArray,
    fallback_title: Option<&str>,
    fallback_icon: Option<&MenuIcon>,
    depth: usize,
    budget: &mut usize,
) -> Vec<ModernRow> {
    if *budget == 0 { return Vec::new(); }
    let Some(state) = state_of(&command, selection) else { return Vec::new() };
    if state & ECS_HIDDEN.0 as u32 != 0 { return Vec::new(); }
    let flags = unsafe { command.GetFlags() }.unwrap_or(0);
    if flag(flags, ECF_ISSEPARATOR.0) { return vec![ModernRow::Sep]; }

    let mut rows = Vec::new();
    if flag(flags, ECF_SEPARATORBEFORE.0) { rows.push(ModernRow::Sep); }
    let mut title = unsafe { command.GetTitle(selection) }.map(take_pwstr).unwrap_or_default();
    if title.is_empty() { title = fallback_title.unwrap_or_default().to_string(); }
    title = title.replace('&', "");
    if title.is_empty() { return Vec::new(); }
    *budget = budget.saturating_sub(1);

    let icon = unsafe { command.GetIcon(selection) }
        .map(take_pwstr)
        .ok()
        .and_then(|location| modern_icon::resolve(&location))
        .or_else(|| fallback_icon.cloned());

    let has_children = depth < MAX_DEPTH && flag(flags, ECF_HASSUBCOMMANDS.0);
    let mut added = false;
    if has_children {
        let children = children_of(&command, selection, depth, budget);
        if !children.is_empty() {
            rows.push(ModernRow::Submenu { title: title.clone(), icon: icon.clone(), children });
            added = true;
        }
    }
    if !added {
        rows.push(item_row(title, state, icon, command, selection));
    }
    if flag(flags, ECF_SEPARATORAFTER.0) { rows.push(ModernRow::Sep); }
    rows
}

fn trim_seps(rows: &mut Vec<ModernRow>) {
    let mut out = Vec::with_capacity(rows.len());
    let mut prev_sep = true;
    for row in rows.drain(..) {
        let sep = matches!(row, ModernRow::Sep);
        if sep && prev_sep { continue; }
        prev_sep = sep;
        out.push(row);
    }
    while matches!(out.last(), Some(ModernRow::Sep)) { out.pop(); }
    *rows = out;
}

/// Collects rows for the packaged registrations that match the current selection.
pub(super) fn collect(selection: &IShellItemArray, commands: &[&PackagedCommand]) -> ModernRows {
    let mut rows = Vec::new();
    let mut budget = MAX_ROWS;
    for registration in commands {
        let Some(guid) = super::quick_ext::guid_of(&registration.clsid) else { continue };
        let fallback = registration.static_display_name.as_deref().or(Some(&registration.verb));
        let fallback_icon = registration.static_icon_path.as_deref()
            .or(registration.logo.as_deref())
            .and_then(modern_icon::resolve);
        let Some(command) = activate(guid, &registration.verb) else { continue };
        rows.extend(collect_command(command, selection, fallback, fallback_icon.as_ref(), 0, &mut budget));
        if budget == 0 { break; }
    }
    trim_seps(&mut rows);
    ModernRows::new(rows)
}

pub(super) fn shell_item_array(paths: &[PathBuf]) -> Option<IShellItemArray> {
    unsafe {
        let mut pidls = Vec::new();
        let result = (|| -> Option<IShellItemArray> {
            for path in paths {
                let item = super::fileop::item(path).ok()?;
                let pidl = SHGetIDListFromObject(&item).ok()?;
                pidls.push(pidl);
            }
            let refs: Vec<*const _> = pidls.iter().map(|p| *p as *const _).collect();
            SHCreateShellItemArrayFromIDLists(&refs).ok()
        })();
        for pidl in pidls { CoTaskMemFree(Some(pidl as *const _)); }
        result
    }
}

pub(super) fn item_types_for_path(path: &Path) -> Vec<String> {
    if path.is_dir() {
        let kind = if path.parent().is_none() { "Drive" } else { "Directory" };
        return vec![kind.to_string()];
    }
    let mut types = vec!["*".to_string()];
    if let Some(ext) = path.extension().and_then(|e| e.to_str()).filter(|e| !e.is_empty()) {
        types.push(format!(".{}", ext.to_ascii_lowercase()));
    }
    types
}
