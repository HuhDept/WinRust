//! Catalog loading, download verification, install/remove and launcher notification.
use crate::*;
use std::path::PathBuf;
use winrust_common::{mods::{self, Mod}, tr, trf};

static CHECKED: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn verified_cache(name: &str) -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|a| PathBuf::from(a).join(r"WinRust").join(name))
}

fn signed_map(text: &str, sig: &str) -> Option<HashMap<String, String>> {
    signed::verified(text.as_bytes(), sig.trim(), signed::KEY).map(|v| v.into_iter().map(|(h, f)| (f, h)).collect())
}

fn read_cached_verified() -> HashMap<String, String> {
    verified_cache("mods-verified.txt")
        .and_then(|t| fs::read_to_string(t).ok())
        .zip(verified_cache("mods-verified.sig").and_then(|s| fs::read_to_string(s).ok()))
        .and_then(|(t, s)| signed_map(&t, &s))
        .unwrap_or_default()
}

pub(crate) fn checked_map() -> HashMap<String, String> {
    let mut c = CHECKED.lock().unwrap();
    c.get_or_insert_with(read_cached_verified).clone()
}

/// Downloads and verifies the signed mod list, updates the cache the launcher reads, and returns its map.
fn refresh_verified() -> HashMap<String, String> {
    let Some(text) = mods::fetch(&format!("{}verified.txt", mods::STORE)) else { return checked_map() };
    let Some(sig) = mods::fetch(&format!("{}verified.sig", mods::STORE)) else { return checked_map() };
    let Some(new) = signed_map(&text, &sig) else { return checked_map() };
    if let Some(p) = verified_cache("mods-verified.txt")
        && let Some(d) = p.parent()
    {
        let _ = fs::create_dir_all(d);
        let _ = fs::write(&p, &text);
    }
    if let Some(p) = verified_cache("mods-verified.sig") {
        let _ = fs::write(&p, sig.trim());
    }
    *CHECKED.lock().unwrap() = Some(new.clone());
    new
}

/// The store's catalog with each mod's "checked by a moderator" mark. Worker threads only.
pub(crate) fn store_catalog() -> Option<Vec<(mods::Entry, bool)>> {
    let text = mods::fetch(&format!("{}index.txt", mods::STORE))?;
    // Once the owner starts signing the catalog (mods/index.sig), a bad signature rejects it. No .sig yet: older
    // repositories keep working while the signature is rolled out.
    if let Some(sig) = mods::fetch(&format!("{}index.sig", mods::STORE))
        && !signed::index_verified(text.as_bytes(), &sig, signed::KEY)
    {
        return None;
    }
    let list = mods::parse_index(&text);
    let before = checked_map();
    let checked = refresh_verified();
    if before != checked {
        notify_launcher();
    }
    let local = mods::local(&list);
    Some(list.into_iter().map(|e| { let ok = checked.contains_key(&e.file); (e, ok) }).chain(local.into_iter().map(|e| (e, false))).collect())
}

/// Tells a running rs-launcher that mods or the verified list changed.
pub(crate) fn notify_launcher() {
    unsafe {
        let h = windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW(wide("rs_launcher").as_ptr(), null());
        if !h.is_null() {
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(h, mods::WM_MODS_CHANGED, 0, 0);
        }
    }
}

pub(crate) const WM_MODGOT: u32 = WM_APP + 10;

pub(crate) enum ModResult {
    DownloadFailed,
    Tampered,
    Ready { text: String, perms: Option<script::Perms> },
}

pub(crate) struct ModGot {
    pub(crate) file: String,
    pub(crate) checked: bool,
    pub(crate) result: ModResult,
}

/// Runs on a download worker thread: checks the signed hash before the UI thread sees the mod.
pub(crate) fn prepare_mod(file: &str, checked: bool, text: Option<String>) -> ModResult {
    let Some(text) = text else { return ModResult::DownloadFailed };
    if checked && checked_map().get(file) != Some(&signed::sha256_hex(text.as_bytes())) {
        return ModResult::Tampered;
    }
    let perms = file.ends_with(".rhai").then(|| script::perms_of(&text));
    ModResult::Ready { text, perms }
}

pub(crate) unsafe fn start_download(h: HWND, file: &str, checked: bool) {
    let (file, hw) = (file.to_string(), h as isize);
    std::thread::spawn(move || {
        let text = mods::fetch(&format!("{}{file}", mods::STORE));
        let result = prepare_mod(&file, checked, text);
        let ptr = Box::into_raw(Box::new(ModGot { file, checked, result }));
        if PostMessageW(hw as HWND, WM_MODGOT, 0, ptr as isize) == 0 {
            drop(Box::from_raw(ptr));
        }
    });
}

/// Whether an installed checked mod differs from the version in the signed list.
pub(crate) fn update_available(file: &str) -> bool {
    if !mods::installed(file) {
        return false;
    }
    let Some(want) = checked_map().get(file).cloned() else { return false };
    let Some(d) = mods::dir() else { return false };
    let Ok(text) = fs::read(d.join(file)) else { return false };
    signed::sha256_hex(&text) != want
}

const VIEW_BAR_SPOTIFY_MOD: &str = "view-bar-spotify.txt";
const VIEW_BAR_SPOTIFY_CLOSE_EVENT: &str = "ViewBarSpotify.rust.close";

fn close_view_bar_spotify(file: &str) {
    if !file.eq_ignore_ascii_case(VIEW_BAR_SPOTIFY_MOD) {
        return;
    }
    unsafe {
        use windows_sys::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
        let name = wide(VIEW_BAR_SPOTIFY_CLOSE_EVENT);
        let e = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if !e.is_null() {
            SetEvent(e);
            CloseHandle(e);
        }
    }
}

/// Shows what the downloaded mod is and does and saves it when the user agrees.
pub(crate) unsafe fn mod_got(h: HWND, got: ModGot) {
    let ModGot { file, checked, result } = got;
    store_win::refresh();
    let (text, perms) = match result {
        ModResult::DownloadFailed => return note(&trf!("rust_search.could_not_download_the_mod", file = file), MB_ICONERROR),
        ModResult::Tampered => return note(&trf!("rust_search.the_mod_changed_after_the", file = file), MB_ICONERROR),
        ModResult::Ready { text, perms } => (text, perms),
    };
    let mark = if checked { tr!("rust_search.checked_by_a_winrust_moderator") } else { tr!("rust_search.not_checked_by_a_moderator") };
    let ask_twice = script::needs_second_ask(checked, &perms);
    let body = if let Some(perms) = perms {
        let perms = perms.describe();
        let head = |k| script::header(&text, k).unwrap_or("").to_string();
        let can = if perms.is_empty() {
            tr!("rust_search.asks_for_no_permissions_only").to_string()
        } else {
            trf!("rust_search.asks_for", perms.join("\n• "))
        };
        trf!("rust_search.author_script_mods_run_in", head("name"), head("author"), head("description"), can = can)
    } else {
        let what: Vec<String> = mods::parse(&text).iter().map(|m| match m {
            Mod::Hotkey { cmd, .. } => format!("{}  {cmd}", tr!("rust_search.hotkey")),
            Mod::Command { name, cmd } => format!("{} {name}  →  {cmd}", tr!("rust_search.command")),
            Mod::Startup { name, cmd } => format!("{} {name}  →  {cmd}", tr!("rust_search.at_logon")),
        }).collect();
        trf!("rust_search.it_runs_with_your_normal", what.join("\n"))
    };
    let updating = mods::installed(&file);
    let ask = if updating { trf!("rust_search.update_the_mod", file = file, mark = mark, body = body) } else { trf!("rust_search.install_the_mod", file = file, mark = mark, body = body) };
    if ask_box(h, &ask, MB_YESNO | if checked { MB_ICONQUESTION } else { MB_ICONWARNING }) != IDYES {
        return;
    }
    // Unverified and able to read what the user has: one click next to a warning is not enough.
    if ask_twice && ask_box(h, &ask, MB_YESNO | MB_ICONWARNING) != IDYES {
        return;
    }
    match mods::install(&file, &text) {
        Ok(new) => {
            mods::set_origin(&file, checked);
            notify_launcher();
            run_startups(&new);
        }
        Err(e) => note(&e, MB_ICONERROR),
    }
    store_win::refresh();
}

/// The `startup` lines of a newly installed command mod run right away (like the launcher does at logon).
unsafe fn run_startups(mods: &[Mod]) {
    for m in mods {
        if let Mod::Startup { cmd, .. } = m {
            let _ = winrust_common::launch::program(cmd);
        }
    }
}

pub(crate) unsafe fn remove_choice(h: HWND, file: &str) {
    let ask = winrust_common::trf!("rust_search.remove_the_mod", file = file);
    if ask_box(h, &ask, MB_YESNO | MB_ICONQUESTION) != IDYES {
        return;
    }
    match mods::remove(file) {
        Ok(()) => {
            mods::clear_origin(file);
            close_view_bar_spotify(file);
            notify_launcher();
        }
        Err(e) => note(&e, MB_ICONERROR),
    }
    store_win::refresh();
}

pub(crate) fn open_mods_folder() {
    let Some(d) = mods::dir() else { return };
    let _ = fs::create_dir_all(&d);
    let _ = winrust_common::launch::program(&d.to_string_lossy());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_mod_verifies_hashes_and_reads_permissions() {
        assert!(matches!(prepare_mod("a.rhai", false, None), ModResult::DownloadFailed));
        assert!(matches!(prepare_mod("not-trusted.rhai", true, Some("x".into())), ModResult::Tampered));
        match prepare_mod("a.rhai", false, Some("// permissions: clipboard\ncommand \"x\" { 1 }".into())) {
            ModResult::Ready { perms: Some(p), .. } => assert!(p.clipboard),
            _ => panic!("expected Ready with clipboard permission"),
        }
        assert!(matches!(prepare_mod("a.txt", false, Some("command hi = notepad".into())), ModResult::Ready { perms: None, .. }));
    }
}
