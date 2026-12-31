use super::*;

/// A downloaded project's manifest is untrusted text: fetch and validate it before asking, so the prompt can show the
/// declared permissions instead of installing straight from the click.
pub(super) unsafe fn start_prepare(h: HWND, entry: store::IndexEntry) {
    ss(|s| { s.busy = true; s.status = checking(); });
    InvalidateRect(h, null(), 0);
    let hw = h as isize;
    std::thread::spawn(move || {
        let manifest = store::fetch_manifest(&entry.repo, &entry.commit);
        unsafe { PostMessageW(hw as HWND, WM_APPS_MANIFEST, 0, Box::into_raw(Box::new((entry, manifest))) as isize) };
    });
}

pub(super) unsafe fn manifest_done(h: HWND, entry: store::IndexEntry, manifest: Option<store::Manifest>) {
    ss(|s| { s.busy = false; s.status.clear(); });
    let Some(m) = manifest else {
        ss(|s| s.status = install_error("could not fetch manifest"));
        return;
    };
    if confirm(h, &prompt(&entry.name, &m.permissions)) {
        start_install(h, entry);
    }
}

/// A Yes/No question over the store window; Enter answers No.
unsafe fn confirm(h: HWND, ask: &str) -> bool {
    let title = wide(tr!("rust_search.winrust_app_store"));
    MessageBoxW(h, wide(ask).as_ptr(), title.as_ptr(), winrust_common::message_flags() | MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_TOPMOST | MB_SETFOREGROUND) == IDYES
}

/// The declared permissions on one line. They are the author's text: line breaks and direction marks could fake other
/// parts of the prompt and a long list could push its text off the screen, so what is cut is counted.
fn permission_list(permissions: &[String]) -> String {
    const MOST: usize = 12;
    const LONGEST: usize = 40;
    let shown = permissions.iter().take(MOST).map(|p| {
        let clean: String = p.chars().map(|c| if c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}') { ' ' } else { c }).collect();
        if clean.chars().count() > LONGEST { clean.chars().take(LONGEST).chain(['…']).collect() } else { clean }
    });
    let list = shown.collect::<Vec<_>>().join(", ");
    if permissions.len() > MOST { format!("{list}, … (+{})", permissions.len() - MOST) } else { list }
}

/// The confirmation text: the name from the approved index (the one on the card) and the permissions the manifest
/// claims, with the usual reminder.
fn prompt(name: &str, permissions: &[String]) -> String {
    let perms = if permissions.is_empty() {
        tr!("rust_search.none_declared").to_string()
    } else {
        permission_list(permissions)
    };
    trf!("rust_search.install_claimed_permissions_reviewed_is", name, perms)
}

unsafe fn start_install(h: HWND, entry: store::IndexEntry) {
    ss(|s| { s.busy = true; s.status.clear(); });
    InvalidateRect(h, null(), 0);
    let hw = h as isize;
    std::thread::spawn(move || {
        let msg = match store::install_project(&entry) {
            Ok(_) => String::new(),
            Err(err) => install_error(&err),
        };
        unsafe { PostMessageW(hw as HWND, WM_APPS_INSTALL_DONE, 0, Box::into_raw(Box::new(msg)) as isize) };
    });
}

/// Asks, then removes the per-user folder, reporting why if Windows would not delete it (for example, the program is
/// still running).
pub(super) unsafe fn remove(h: HWND, name: &str) {
    let folder = store::install_dir(name).map(|d| d.display().to_string()).unwrap_or_default();
    if !confirm(h, &remove_prompt(name, &folder)) { return; }
    let msg = remove_folder(name);
    ss(|s| s.status = msg);
    InvalidateRect(h, null(), 0);
}

/// Remove deletes the program's own uninstaller together with the folder, so what the program added to Windows has to
/// be undone before.
fn remove_prompt(name: &str, folder: &str) -> String {
    trf!("rust_search.remove_this_only_deletes_the", name, folder)
}

fn remove_folder(name: &str) -> String {
    match store::remove_project(name) {
        Ok(()) => String::new(),
        Err(err) => trf!("rust_search.remove_failed", err = err),
    }
}

fn checking() -> String {
    tr!("rust_search.checking").to_string()
}

fn install_error(err: &str) -> String {
    trf!("rust_search.install_failed", err = err)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(permissions: &[&str]) -> Vec<String> {
        permissions.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn confirm_prompt_lists_the_claimed_permissions() {
        let some = prompt("DeskGrid", &list(&["network", "registry-hkcu"]));
        assert!(some.contains("DeskGrid") && some.contains("network, registry-hkcu") && some.contains("не гарантия"));
        let none = prompt("DeskGrid", &[]);
        assert!(none.contains("не заявлены") && !none.contains("network"));
    }

    #[test]
    fn permissions_cannot_reshape_the_prompt() {
        let lines = |p: &[String]| prompt("DeskGrid", p).lines().count();
        let hostile = list(&["network\n\nSafe\r\t\u{202e}\u{2028}x"]);
        assert_eq!(lines(&hostile), lines(&list(&["network"])));
        assert_eq!(permission_list(&hostile), "network  Safe    x");
        assert_eq!(permission_list(&["a".repeat(40)]), "a".repeat(40));
        assert_eq!(permission_list(&["a".repeat(41)]), "a".repeat(40) + "…");
        assert!(permission_list(&vec!["p".to_string(); 12]).ends_with("p, p"));
        assert!(permission_list(&vec!["p".to_string(); 500]).ends_with("p, … (+488)"));
    }

    #[test]
    fn remove_prompt_names_the_folder_and_the_uninstaller() {
        let ask = remove_prompt("DeskGrid", r"C:\store\DeskGrid");
        assert!(ask.contains("Удалить DeskGrid?") && ask.contains(r"C:\store\DeskGrid") && ask.contains("деинсталлятор"));
    }
}
