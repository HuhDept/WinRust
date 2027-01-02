use crate::*;

// ---------------------------------------------------------------- right-click actions

// item 4 is "Add to Start" / "Remove from Start", item 5 "Pin to top of search" / "Unpin from search" (labels picked when drawing)
pub(crate) fn menu_labels() -> [&'static str; 9] {
    [
        winrust_common::tr!("rust_search.open"),
        winrust_common::tr!("rust_search.run_as_administrator"),
        winrust_common::tr!("rust_search.show_in_folder"),
        winrust_common::tr!("rust_search.copy_as_path"),
        winrust_common::tr!("rust_search.add_to_start"),
        winrust_common::tr!("rust_search.pin_to_top_of_search"),
        winrust_common::tr!("rust_search.rename"),
        winrust_common::tr!("rust_search.move_to_recycle_bin"),
        winrust_common::tr!("rust_search.delete_forever_clean_registry"),
    ]
}

/// topbar's Start list: one path per line, and `[Name]` before the apps of a group, which are indented by two spaces (the
/// same file topbar reads when its Start panel opens, see its `start_pins`).
pub(crate) fn start_file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("topbar-start.txt")
}

fn same_pin(line: &str, path: &str) -> bool {
    line.trim_start_matches('\u{feff}').trim().to_lowercase() == path.trim().to_lowercase()
}

pub(crate) fn start_pinned(p: &str) -> bool {
    fs::read_to_string(start_file()).is_ok_and(|s| s.lines().any(|l| same_pin(l, p)))
}

/// The Start list with `path` added at the end, or taken out wherever it is.
fn toggled(list: &str, path: &str) -> String {
    let mut lines: Vec<&str> = list.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty()).collect();
    let before = lines.len();
    lines.retain(|l| !same_pin(l, path));
    if lines.len() == before {
        lines.push(path);
        return lines.join("\n");
    }
    let member = |i: usize| lines.get(i).is_some_and(|l| l.starts_with([' ', '\t']));
    let mut out = vec![];
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with('[') && line.trim_end().ends_with(']') && !(member(i + 1) && member(i + 2)) {
            continue; // the group has one app left, which is a pin of its own then, or none
        }
        let alone = member(i) && !member(i + 1) && (i == 0 || !member(i - 1));
        out.push(if alone { line.trim() } else { line });
    }
    out.join("\n")
}

pub(crate) fn start_toggle(p: &str) {
    let list = match fs::read_to_string(start_file()) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return, // unreadable: a list with this one app would replace all pins
    };
    let _ = winrust_common::style::write_atomic_bytes(&start_file(), toggled(&list, p).as_bytes());
}
pub(crate) const MENU_W: i32 = 270;
pub(crate) const MENU_ITEM_H: i32 = 32;
pub(crate) const MENU_PAD: i32 = 6;
pub(crate) const DANGER: Rgb = (248, 113, 113);

pub(crate) struct MenuSt {
    pub(crate) len: usize,
    pub(crate) items: Vec<usize>, // which of menu_labels() it offers, in order (an app has no file to rename, delete or show)
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) hot: usize,
    pub(crate) path: String,
    pub(crate) f: f32, // eased 0..1 opening: the menu fades and slides a little into its place
}

/// Modal box over the card; `busy` keeps the card from closing when it loses focus to the box.
pub(crate) unsafe fn ask_box(h: HWND, text: &str, flags: u32) -> i32 {
    st(|s| s.busy = true);
    let r = MessageBoxW(h, wide(text).as_ptr(), wide(launcher_title()).as_ptr(), flags | MB_TOPMOST | MB_SETFOREGROUND);
    st(|s| s.busy = false);
    r
}

/// Drive roots, system and profile folders are never touched from here.
pub(crate) fn protected(p: &str) -> bool {
    let l = p.trim_end_matches('\\').to_lowercase();
    if !l.contains('\\') {
        return true; // "c:"
    }
    let var = |k: &str| std::env::var(k).ok().map(|v| v.trim_end_matches('\\').to_lowercase());
    let win = var("SystemRoot");
    if win.as_ref().is_some_and(|w| l == *w || l.starts_with(&format!("{w}\\"))) {
        return true;
    }
    let profile = var("USERPROFILE");
    let users = profile.as_ref().and_then(|p| p.rsplit_once('\\').map(|(d, _)| d.to_string()));
    // any user's profile, Public and Default included
    if users.as_ref().is_some_and(|u| l.rsplit_once('\\').is_some_and(|(d, _)| d == u.as_str())) {
        return true;
    }
    // the folders themselves, not what is in them
    const OWN: [&str; 13] = ["appdata", r"appdata\local", r"appdata\local\programs", r"appdata\locallow", r"appdata\roaming", "desktop", "documents", "downloads", "pictures", "music", "videos", "favorites", "onedrive"];
    let homes = [profile.clone(), var("OneDrive"), var("PUBLIC")];
    if homes.iter().flatten().any(|h| l.strip_prefix(h.as_str()).and_then(|r| r.strip_prefix('\\')).is_some_and(|r| OWN.contains(&r))) {
        return true;
    }
    if var("ProgramFiles").is_some_and(|p| l == format!("{p}\\windowsapps")) {
        return true;
    }
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramData", "CommonProgramFiles", "CommonProgramFiles(x86)", "CommonProgramW6432", "OneDrive", "PUBLIC"].iter().filter_map(|k| var(k)).chain(profile).chain(users).any(|x| l == x)
}

// The menu is drawn inside the card (no system popup: that one is light-themed and its modal loop
// stalls the animation timers). x/y are client pixels of the click.
pub(crate) fn menu_rect(s: &St, m: &MenuSt) -> (i32, i32, i32, i32) {
    let p = |v: i32| (v as f32 * s.scale).round() as i32;
    let (w, h) = (p(MENU_W), p(MENU_PAD) * 2 + m.len as i32 * p(MENU_ITEM_H));
    let l = m.x.min(p(W) - w - p(6)).max(p(6));
    let t = m.y.min(s.height.round() as i32 - h - p(6)).max(0);
    (l, t, l + w, t + h)
}

/// None = no menu open; Some(None) = click outside it; Some(Some(i)) = on item i.
pub(crate) fn menu_hit(x: i32, y: i32) -> Option<Option<usize>> {
    st(|s| {
        let m = s.menu.as_ref()?;
        let (l, t, r, b) = menu_rect(s, m);
        let p = |v: i32| (v as f32 * s.scale).round() as i32;
        Some((x >= l && x < r && y >= t && y < b).then(|| (((y - t - p(MENU_PAD)) / p(MENU_ITEM_H)).max(0) as usize).min(m.len - 1)))
    })
}

/// The menu items of a search row and the Apps folder id to probe while its elevation answer is unknown: run mode
/// keeps its own menu, an Apps folder entry offers elevation when the probe said yes and copy as path when the row
/// resolves to a program path, any other row every action. path_text can ask the shell for a known folder, so
/// callers run this outside the state borrow (window messages re-enter the proc there, see state.rs).
pub(crate) fn row_menu(run_mode: bool, row: &str, admin: Option<bool>) -> (Vec<usize>, Option<String>) {
    if run_mode { return ((0..run::menu_len(row)).collect(), None); }
    let Some(id) = winrust_common::apps::id_of(row) else { return ((0..menu_labels().len()).collect(), None) };
    (app_menu(admin == Some(true), path_text(row).is_some()), admin.is_none().then(|| id.to_string()))
}

pub(crate) unsafe fn open_menu(h: HWND, row: usize, x: i32, y: i32) {
    let (path, run_mode) = st(|s| (s.results.get(row).cloned(), s.run));
    let Some(path) = path else { start_anim(h); return };
    let (items, probe) = row_menu(run_mode, &path, winrust_common::apps::id_of(&path).and_then(known_admin));
    let opened = st(|s| {
        // Resolution can re-enter the proc and re-read the rows or flip the mode: open only what was asked for.
        if s.run != run_mode || s.results.get(row) != Some(&path) || s.rename.is_some() || s.purge.is_some() { return false; }
        s.sel = row;
        s.enter = None; // the user went on with the mouse
        s.menu = Some(MenuSt { x, y, hot: 0, path, len: items.len(), items, f: 0.0 });
        s.th = target_height(s); // room for the menu even under a single result
        true
    });
    if opened && let Some(id) = probe { probe_first(h, &id); }
    start_anim(h);
}

pub(crate) unsafe fn close_menu(h: HWND) {
    st(|s| {
        if s.menu.take().is_some() {
            s.th = target_height(s);
        }
    });
    start_anim(h);
    InvalidateRect(h, null(), 0);
}

pub(crate) unsafe fn run_menu(h: HWND, i: usize) {
    let Some((p, item)) = st(|s| s.menu.as_ref().and_then(|m| Some((m.path.clone(), *m.items.get(i)?)))) else { return };
    close_menu(h);
    if st(|s| s.run) {
        return run_selected(h, &p, item == 1);
    }
    match item {
        0 => open(h, false),
        1 => open_admin(h, &p),
        2 => open(h, true),
        3 => if let Some(text) = path_text(&p) { set_clip(&text); },
        4 => start_toggle(&p),
        5 => match winrust_common::search::toggle_pin(&p) {
            Ok(_) => {
                let pins = winrust_common::search::pins();
                st(|s| s.pins = pins);
                refresh(h); // re-rank now: the pinned row moves to the top (an unpinned one back to its place)
            }
            Err(e) => {
                ask_box(h, &winrust_common::trf!("rust_search.cannot_save_the_pin", e), MB_OK | MB_ICONERROR);
            }
        },
        6 => begin_rename(h, &p),
        _ => remove(h, &p, i == 8),
    }
}

/// What "Copy as path" gives for a result: quoted, as Explorer writes it (#847). An app found by name gives its program;
/// a Store app and an instant row (calculator, mods) have no path.
pub(crate) fn path_text(row: &str) -> Option<String> {
    if quick::split(row).is_some() { return None; }
    let path = match winrust_common::apps::id_of(row) {
        Some(id) => winrust_common::apps::program_path(id)?,
        None => row.to_string(),
    };
    Some(format!("\"{path}\""))
}

/// Ctrl+Shift+C (configurable): copies the path of the selected result (#1775); the card stays open.
/// False when the key is another one or the card shows no results to copy from: the key keeps its usual meaning.
pub(crate) unsafe fn copy_path_key(vk: u32) -> bool {
    use winrust_common::shortcuts::{Action, current_mods, get};
    if !get(Action::SearchCopyPath).matches(current_mods(), vk) || st(|s| s.run || s.rename.is_some() || s.menu.is_some() || s.purge.is_some()) {
        return false;
    }
    if let Some(text) = st(|s| s.results.get(s.sel).cloned()).and_then(|r| path_text(&r)) { set_clip(&text); }
    true
}

/// Rename happens in the input box itself: it shows the current name, Enter applies, Esc cancels.
pub(crate) unsafe fn begin_rename(h: HWND, p: &str) {
    if protected(p) {
        ask_box(h, winrust_common::tr!("rust_search.this_is_a_protected_system"), MB_OK | MB_ICONWARNING);
        return;
    }
    KillTimer(h, T_DEBOUNCE);
    st(|s| {
        let name = p.rsplit('\\').next().unwrap_or(p);
        s.saved = std::mem::replace(&mut s.text, name.encode_utf16().collect());
        s.rename = Some(p.to_string());
        s.hot_filter = None;
        s.pending_input = None;
        s.reset_edit(true);
        s.caret = true;
        s.th = target_height(s);
    });
    start_anim(h);
}

pub(crate) unsafe fn end_rename(h: HWND, renamed_to: Option<String>) {
    st(|s| {
        if let (Some(old), Some(new)) = (s.rename.take(), renamed_to) {
            if let Some(r) = s.results.iter_mut().find(|r| **r == old) {
                *r = new;
            }
        }
        s.text = std::mem::take(&mut s.saved);
        s.pending_input = None;
        s.reset_edit(false);
        s.th = target_height(s);
    });
    if st(|s| s.stale) {
        refresh(h); // the rename stopped the query of the typed text
    }
    start_anim(h);
}

pub(crate) unsafe fn finish_rename(h: HWND) {
    let Some(old) = st(|s| s.rename.clone()) else { return };
    let new = st(|s| String::from_utf16_lossy(&s.text)).trim().to_string();
    let (dir, cur) = old.rsplit_once('\\').unwrap_or(("", &old));
    if new.is_empty() || new.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        ask_box(h, winrust_common::tr!("rust_search.a_name_cannot_be_empty"), MB_OK | MB_ICONWARNING);
        return; // stay in rename mode so it can be fixed
    }
    let dst = format!("{dir}\\{new}");
    if new != cur {
        // fs::rename replaces an existing file without a word; a change of letter case names the same one
        let taken = new.to_lowercase() != cur.to_lowercase() && fs::symlink_metadata(&dst).is_ok();
        let renamed = if taken { Err(std::io::ErrorKind::AlreadyExists.into()) } else { fs::rename(&old, &dst) };
        if let Err(e) = renamed {
            ask_box(h, &format!("{}:\n{e}", winrust_common::tr!("rust_search.cannot_rename")), MB_OK | MB_ICONERROR);
            return;
        }
        recent::rename(&old, &dst);
        let pins = winrust_common::search::pins();
        if winrust_common::search::is_pinned(&pins, &old) { // the pin follows the file
            let _ = winrust_common::search::toggle_pin(&old);
            if !winrust_common::search::is_pinned(&pins, &dst) { let _ = winrust_common::search::toggle_pin(&dst); }
            st(|s| s.pins = winrust_common::search::pins());
        }
    }
    end_rename(h, Some(dst));
}

pub(crate) fn recycle(p: &str) -> Result<(), String> {
    let from: Vec<u16> = p.encode_utf16().chain([0, 0]).collect(); // double-NUL list
    let mut op: SHFILEOPSTRUCTW = unsafe { zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    // no FOF_NOCONFIRMATION: when an item is too big for the bin Windows asks before deleting it for good
    op.fFlags = (FOF_ALLOWUNDO | FOF_SILENT | FOF_NOERRORUI) as u16;
    let rc = unsafe { SHFileOperationW(&mut op) };
    let aborted = op.fAnyOperationsAborted;
    if rc != 0 || aborted != 0 { Err(winrust_common::trf!("rust_search.recycle_bin_refused_it_code", rc)) } else { Ok(()) }
}

pub(crate) fn note(text: &str, flags: u32) {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide(launcher_title()).as_ptr(), flags | MB_TOPMOST | MB_SETFOREGROUND) };
}

/// Recycle Bin: reversible, no question asked. "Delete forever" opens the purge panel instead.
pub(crate) unsafe fn remove(h: HWND, p: &str, purge: bool) {
    if protected(p) {
        ask_box(h, winrust_common::tr!("rust_search.this_is_a_protected_system"), MB_OK | MB_ICONWARNING);
        return;
    }
    if purge {
        return begin_purge(h, p);
    }
    hide(h);
    recent::forget(p);
    let p = p.to_string();
    std::thread::spawn(move || {
        if let Err(e) = recycle(&p) {
            note(&format!("{}:\n{e}", winrust_common::tr!("rust_search.cannot_delete")), MB_OK | MB_ICONERROR);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "C:\\a.lnk\n[Tools]\n  C:\\b.lnk\n  C:\\c.lnk\n  C:\\d.lnk\nC:\\e.lnk";

    #[test]
    fn a_pin_inside_a_group_is_found_and_taken_out() {
        assert!(LIST.lines().any(|l| same_pin(l, r"c:\B.lnk")));
        assert_eq!(toggled(LIST, r"c:\B.lnk"), "C:\\a.lnk\n[Tools]\n  C:\\c.lnk\n  C:\\d.lnk\nC:\\e.lnk");
        assert_eq!(toggled(LIST, r"C:\a.lnk"), "[Tools]\n  C:\\b.lnk\n  C:\\c.lnk\n  C:\\d.lnk\nC:\\e.lnk");
        assert_eq!(toggled(LIST, r"C:\new.lnk"), format!("{LIST}\nC:\\new.lnk"));
    }

    #[test]
    fn a_group_with_one_app_left_becomes_a_plain_pin() {
        let two = "[Tools]\r\n  C:\\b.lnk\r\n  C:\\c.lnk\r\nC:\\e.lnk\r\n";
        assert_eq!(toggled(two, r"C:\b.lnk"), "C:\\c.lnk\nC:\\e.lnk");
        assert_eq!(toggled("[Tools]\n  C:\\b.lnk", r"C:\b.lnk"), "");
        assert_eq!(toggled("[One]\n  C:\\b.lnk\n  C:\\c.lnk\n[Two]\n  C:\\f.lnk\n  C:\\g.lnk", r"C:\g.lnk"), "[One]\n  C:\\b.lnk\n  C:\\c.lnk\nC:\\f.lnk");
    }

    #[test]
    fn a_row_menu_offers_copy_as_path_only_when_the_row_resolves_to_a_path() {
        assert_eq!(row_menu(false, r"shell:AppsFolder\C:\Tools\x.exe", None),
            (vec![0, 3, 4, 5], Some(r"C:\Tools\x.exe".to_string())));
        assert_eq!(row_menu(false, r"shell:AppsFolder\C:\Tools\x.exe", Some(true)), (vec![0, 1, 3, 4, 5], None));
        let store = r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        assert_eq!(row_menu(false, store, None),
            (vec![0, 4, 5], Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_string())));
        assert_eq!(row_menu(false, store, Some(false)), (vec![0, 4, 5], None));
        assert_eq!(row_menu(false, r"shell:AppsFolder\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", Some(true)),
            (vec![0, 1, 4, 5], None));
        assert_eq!(row_menu(false, r"C:\Docs\a.txt", None), ((0..menu_labels().len()).collect::<Vec<_>>(), None));
        assert_eq!(row_menu(true, r"C:\Docs\a.txt", None), ((0..run::menu_len(r"C:\Docs\a.txt")).collect::<Vec<_>>(), None));
    }

    #[test]
    fn a_byte_order_mark_and_other_letters_do_not_hide_a_pin() {
        assert!(same_pin("\u{feff}C:\\a.lnk", r"C:\a.lnk") && same_pin(r"  C:\ИГРА.lnk", r"C:\игра.lnk"));
        assert_eq!(toggled("\u{feff}C:\\a.lnk\nC:\\e.lnk", r"C:\a.lnk"), "C:\\e.lnk");
        assert_eq!(toggled("", r"C:\a.lnk"), r"C:\a.lnk");
    }
}
