use super::value::{Key, UNSET, kind, open, parse, show, split};
use super::{SHOWN, current, list_h, multi, path_of, select_value, show_values, tree_h};
use crate::gui::*;
use std::os::windows::process::CommandExt;
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Registry::*;
use winrust_common::{tr, trf};

fn reg_program() -> String {
    winrust_common::launch::system_program("reg.exe")
}

pub(super) fn reg_exe(args: &[&std::ffi::OsStr]) -> bool {
    std::process::Command::new(reg_program()).args(args).creation_flags(0x0800_0000).output().is_ok_and(|o| o.status.success())
}

pub(super) fn export(h: HWND) {
    let (item, path) = current();
    if item == 0 {
        return;
    }
    let Some(mut file) = save_file(h, "", "*.reg|*.reg|") else { return };
    if file.extension().is_none() {
        file.set_extension("reg");
    }
    if !reg_exe(&["export".as_ref(), path.as_ref(), file.as_os_str(), "/y".as_ref()]) {
        info(h, tr!("wintools.export_failed"));
    }
}

pub(super) fn import(h: HWND) {
    let Some(file) = open_file(h, "*.reg|*.reg|") else { return };
    let ask = trf!("wintools.add_this_file_to_the_registry_it_can_cha", file.display());
    if !confirm(h, &ask) {
        return;
    }
    if reg_exe(&["import".as_ref(), file.as_os_str()]) {
        info(h, tr!("wintools.imported"));
        super::refresh::all();
    } else {
        info(h, tr!("wintools.import_failed_hklm_needs_administrator"));
    }
}

/// Does the key shown have a value called `name`? The registry ignores the case of every letter, not only of A-Z.
fn taken(name: &str) -> bool {
    SHOWN.with_borrow(|v| v.iter().any(|v| v.1 != UNSET && super::value::same_name(&v.0, name)))
}

pub(super) fn rename(h: HWND) {
    let (item, path) = current();
    if item == 0 {
        return;
    }
    if unsafe { GetFocus() } == list_h() {
        let Some((old, ty, data)) = selected(list_h()).and_then(|i| SHOWN.with_borrow(|v| v.get(i).filter(|v| v.1 != UNSET).cloned())) else { return };
        let Some(new) = prompt(h, tr!("wintools.new_value_name"), &old).filter(|n| !n.eq_ignore_ascii_case(&old)) else { return };
        if taken(&new) {
            return info(h, tr!("wintools.that_value_already_exists"));
        }
        if !backup(h, &path) {
            return;
        }
        // the old one goes only after the new one is written
        let done = open(&path, KEY_SET_VALUE).map(|k| unsafe {
            match RegSetValueExW(k.0, w(&new).as_ptr(), 0, ty, data.as_ptr(), data.len() as u32) {
                0 => RegDeleteValueW(k.0, w(&old).as_ptr()),
                e => e,
            }
        });
        match done {
            Ok(0) => {
                show_values();
                select_value(&new);
            }
            Ok(e) | Err(e) => os_error(h, &path, e),
        }
        return;
    }
    let Some((parent, old)) = path.rsplit_once('\\').filter(|_| path.matches('\\').count() >= 2) else {
        return info(h, tr!("wintools.this_key_cannot_be_renamed"));
    };
    let Some(new) = prompt(h, tr!("wintools.new_key_name"), old).filter(|n| !n.is_empty() && !n.contains('\\') && n != old) else { return };
    if !backup(h, &path) {
        return;
    }
    match open(parent, KEY_WRITE).map(|k| unsafe { RegRenameKey(k.0, w(old).as_ptr(), w(&new).as_ptr()) }) {
        Ok(0) => {
            let mut text = w(&new);
            let mut it: TVITEMW = unsafe { std::mem::zeroed() };
            (it.mask, it.hItem, it.pszText) = (TVIF_TEXT, item, text.as_mut_ptr());
            send(tree_h(), TVM_SETITEMW, 0, &it as *const _ as isize);
            show_values();
        }
        Ok(e) | Err(e) => os_error(h, &path, e),
    }
}

pub(super) fn set_value(h: HWND, path: &str, name: &str, ty: u32, data: &[u8]) {
    let r = open(path, KEY_SET_VALUE).map(|k| unsafe { RegSetValueExW(k.0, w(name).as_ptr(), 0, ty, data.as_ptr(), data.len() as u32) });
    match r {
        Ok(0) => {
            show_values();
            select_value(name);
        }
        Ok(e) | Err(e) => os_error(h, path, e),
    }
}

pub(super) fn edit_value(h: HWND) {
    let (_, path) = current();
    let Some((name, ty, data)) = selected(list_h()).and_then(|i| SHOWN.with_borrow(|v| v.get(i).cloned())) else { return };
    let ty = if ty == UNSET { 1 } else { ty };
    let title = format!("{} ({})", if name.is_empty() { "@" } else { &name }, kind(ty));
    let shown = if ty == 7 { multi::lines(&data) } else { show(ty, &data) };
    if ty == 7 && multi::holds_breaks(&data) {
        info(h, tr!("wintools.a_string_in_this_value_holds_a_line_brea"));
    }
    let Some(s) = (if ty == 7 { prompt_lines(h, &title, &shown) } else { prompt(h, &title, &shown) }) else { return };
    // OK without a change writes nothing: the stored bytes can differ from what `parse` makes (no final terminator, an odd byte)
    // (the edit box stops at a NUL inside a string: what it showed is the text before it)
    if s == shown.split('\0').next().unwrap_or_default() || s == shown {
        return;
    }
    if ty == 7 && multi::has_empty(&s) {
        info(h, tr!("wintools.empty_lines_will_be_removed_a_value_of_t"));
    }
    match parse(ty, &s) {
        Some(d) => set_value(h, &path, &name, ty, &d),
        None => info(h, tr!("wintools.that_is_not_a_value_of_this_type")),
    }
}

pub(super) fn new_value(h: HWND, ty: u32) {
    let (item, path) = current();
    if item == 0 {
        return;
    }
    let Some(name) = prompt(h, tr!("wintools.new_value_name_2"), "") else { return };
    // never overwrite by accident
    if taken(&name) {
        return info(h, tr!("wintools.that_value_already_exists"));
    }
    let empty = match ty {
        4 => vec![0; 4],
        11 => vec![0; 8],
        3 => vec![],
        _ => vec![0; 2],
    };
    set_value(h, &path, &name, ty, &empty);
}

/// `reg export` of the key before anything in it is deleted. false = no backup, so do not delete.
pub(super) fn backup(h: HWND, path: &str) -> bool {
    let Some(dir) = std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join(r"WinRust\regedit-backups")) else { return false };
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let file = dir.join(format!("{stamp}.reg"));
    let ok = std::fs::create_dir_all(&dir).is_ok()
        && reg_exe(&["export".as_ref(), path.as_ref(), file.as_os_str(), "/y".as_ref()]);
    if !ok {
        info(h, tr!("wintools.could_not_save_a_backup_nothing_was_dele"));
    }
    ok
}

pub(super) fn delete(h: HWND) {
    let (item, path) = current();
    if item == 0 {
        return;
    }
    if unsafe { GetFocus() } == list_h() {
        let Some(name) = selected(list_h()).and_then(|i| SHOWN.with_borrow(|v| v.get(i).filter(|v| v.1 != UNSET).map(|v| v.0.clone()))) else { return };
        if confirm(h, &trf!("wintools.delete_the_value", name = name)) && backup(h, &path) {
            match open(&path, KEY_SET_VALUE).map(|k| unsafe { RegDeleteValueW(k.0, w(&name).as_ptr()) }) {
                Ok(0) => show_values(),
                Ok(e) | Err(e) => os_error(h, &path, e),
            }
        }
        return;
    }
    // roots and their first level (SOFTWARE, SYSTEM...) are never deleted
    if path.matches('\\').count() < 2 {
        return info(h, tr!("wintools.this_key_cannot_be_deleted"));
    }
    if confirm(h, &trf!("wintools.delete_the_key_and_everything_in_it", path = path)) && backup(h, &path) {
        let Some((root, sub)) = split(&path) else { return };
        match unsafe { RegDeleteTreeW(root, sub.as_ptr()) } {
            // RegDeleteTreeW leaves the key itself on some builds
            0 => {
                unsafe { RegDeleteKeyW(root, sub.as_ptr()) };
                super::refresh::remove_item(tree_h(), item);
            }
            e => os_error(h, &path, e),
        }
    }
}

pub(super) fn new_key(h: HWND) {
    let (item, path) = current();
    if item == 0 {
        return;
    }
    let Some(name) = prompt(h, tr!("wintools.new_key_name_2"), "") else { return };
    if name.is_empty() || name.contains('\\') {
        return;
    }
    let r = open(&path, KEY_CREATE_SUB_KEY).and_then(|k| {
        let (mut new, mut how) = (null_mut(), 0);
        let e = unsafe { RegCreateKeyExW(k.0, w(&name).as_ptr(), 0, null(), 0, KEY_READ, null(), &mut new, &mut how) };
        if e != 0 {
            return Err(e);
        }
        drop(Key(new));
        Ok(how == REG_CREATED_NEW_KEY)
    });
    match r {
        Ok(true) => {
            expand(tree_h(), item);
            // an unfilled node filled itself with the new key on expand
            let mut c = tree_next(tree_h(), TVGN_CHILD, item);
            while c != 0 && !path_of(c).ends_with(&format!("\\{name}")) {
                c = tree_next(tree_h(), TVGN_NEXT, c);
            }
            if c == 0 {
                node(tree_h(), item, &name, 0, I_CHILDRENCALLBACK);
                expand(tree_h(), item);
            }
        }
        Ok(false) => info(h, tr!("wintools.that_key_already_exists")),
        Err(e) => os_error(h, &path, e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_name_is_taken_in_any_letter_case() {
        SHOWN.set(vec![("Путь".into(), 1, vec![]), ("Path".into(), 1, vec![])]);
        assert!(taken("путь") && taken("PATH"));
        assert!(!taken("Пути") && !taken("Path2") && !taken(""));
    }

    #[test]
    fn reg_program_uses_trusted_system32_path() {
        let p = reg_program();
        assert!(p.to_ascii_lowercase().ends_with(r"\system32\reg.exe"), "{p}");
        assert!(std::path::Path::new(&p).is_absolute(), "{p}");
        assert!(std::path::Path::new(&p).is_file(), "{p}");
    }
}
