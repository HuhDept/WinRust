use crate::*;
use std::path::PathBuf;

pub(crate) static CHECKED: std::sync::Mutex<Option<HashMap<String, String>>> = std::sync::Mutex::new(None);

/// The last signed `verified.txt` kept for offline starts: `%LOCALAPPDATA%\WinRust\mods-verified.txt` and `.sig`.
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

/// Loads the cached verified list before the first mod check. The cache is only trusted when its signature checks out.
pub(crate) fn init_verified() {
    let mut c = CHECKED.lock().unwrap();
    if c.is_none() {
        *c = Some(read_cached_verified());
    }
}

/// The current signed list, falling back to the cached one before the first network refresh.
pub(crate) fn checked_map() -> HashMap<String, String> {
    let mut c = CHECKED.lock().unwrap();
    c.get_or_insert_with(read_cached_verified).clone()
}

/// Downloads and verifies `verified.txt`, updates the cache and the in-memory map. Returns whether the list changed.
/// Worker threads only (curl may take seconds).
pub(crate) fn refresh_verified() -> bool {
    use winrust_common::mods;
    let Some(text) = mods::fetch(&format!("{}verified.txt", mods::STORE)) else { return false };
    let Some(sig) = mods::fetch(&format!("{}verified.sig", mods::STORE)) else { return false };
    let Some(new) = signed_map(&text, &sig) else { return false };
    if let Some(p) = verified_cache("mods-verified.txt") {
        if let Some(d) = p.parent() {
            let _ = fs::create_dir_all(d);
            let _ = fs::write(&p, &text);
        }
    }
    if let Some(p) = verified_cache("mods-verified.sig") {
        let _ = fs::write(&p, sig.trim());
    }
    let mut c = CHECKED.lock().unwrap();
    let old = c.get_or_insert_with(read_cached_verified).clone();
    let changed = old != new;
    *c = Some(new);
    changed
}

/// Reloads the signed list from the cache the standalone store updates, before checking mods again.
pub(crate) fn reload_verified_cache() {
    *CHECKED.lock().unwrap() = Some(read_cached_verified());
}

/// Asks the running launcher to check its mods again after the verified list was refreshed.
pub(crate) const WM_VERIFIED: u32 = WM_APP + 21;

/// How a file on disk may run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ModTrust {
    Checked,
    Unchecked,
    /// Installed as checked, but its bytes no longer match the signed list: changed locally or withdrawn by the owner.
    Refused,
}

/// Decides whether an installed mod may run. A checked install must match the signed list until it is removed or updated.
/// A file the list does not cover runs when it was never installed as checked (unchecked store install or added by hand).
pub(crate) fn trust_of(file: &str, text: &str, origins: &HashMap<String, bool>, checked: &HashMap<String, String>) -> ModTrust {
    let matches = checked.get(file).is_some_and(|h| *h == signed::sha256_hex(text.as_bytes()));
    if matches {
        return ModTrust::Checked;
    }
    if origins.get(file).copied() == Some(true) {
        return ModTrust::Refused;
    }
    ModTrust::Unchecked
}

/// Refused files already reported in this run: one message per file instead of one on every card open.
static REPORTED: std::sync::Mutex<Option<std::collections::HashSet<String>>> = std::sync::Mutex::new(None);

pub(crate) unsafe fn report_refused(file: &str) {
    let first = REPORTED.lock().unwrap().get_or_insert_with(Default::default).insert(file.to_string());
    if first {
        note(&winrust_common::trf!("rust_search.mod_refused_unsigned", file = file), MB_ICONERROR);
    }
}

pub(crate) fn clear_refused(file: &str) {
    if let Some(set) = REPORTED.lock().unwrap().as_mut() {
        set.remove(file);
    }
}

/// The `startup` lines: at the card's own start (logon) and when their mod is installed.
pub(crate) unsafe fn run_startups(mods: &[winrust_common::mods::Mod]) {
    for m in mods {
        if let winrust_common::mods::Mod::Startup { cmd, .. } = m {
            run_mod_cmd(cmd);
        }
    }
}

/// A mod's command: a script mod's closure (on a worker thread, so a slow script never freezes the card), else a command line.
pub(crate) unsafe fn run_mod_cmd(cmd: &str) {
    let Some(rest) = cmd.strip_prefix(quick::SCRIPT) else {
        let (file, args) = command_parts(cmd);
        start_cmd(file, args, false, None);
        return;
    };
    let Some((si, which)) = rest.split_once(':') else { return };
    let Some(sc) = si.parse::<usize>().ok().and_then(|i| st(|s| s.scripts.get(i).and_then(|x| x.2.clone()))) else { return };
    let (hot, idx) = (which.starts_with('h'), which[1..].parse::<usize>().unwrap_or(usize::MAX));
    std::thread::spawn(move || {
        let f = if hot { sc.hotkeys.get(idx).map(|x| &x.1) } else { sc.commands.get(idx).map(|x| &x.1) };
        if let Some(Err(e)) = f.map(|f| sc.call(f, ())) {
            note(&winrust_common::trf!("rust_search.mod_error", e = e), MB_ICONERROR);
        }
    });
}

/// Opens the standalone WinRust Mod Store app when it is installed.
pub(crate) fn open_mod_store() -> bool {
    let exe = PathBuf::from(winrust_common::launch::program_files_dir()).join(r"mod-store\mod-store.exe");
    if exe.is_file() && winrust_common::launch::program(&exe.to_string_lossy()) {
        return true;
    }
    note(winrust_common::tr!("topbar.the_mod_store_comes_with_rust_search_ins"), MB_ICONWARNING);
    false
}

/// What Enter does on an instant row (quick.rs).
pub(crate) unsafe fn quick_act(h: HWND, act: &str) {
    if let Some(text) = act.strip_prefix("copy:") {
        let equation = if GetKeyState(VK_SHIFT as i32) < 0 {
            let q = st(|s| String::from_utf16_lossy(&s.text));
            quick::expression(&q).filter(|_| quick::calc(&q).is_some()).map(|(e, _)| format!("{e}={text}"))
        } else { None };
        set_clip(equation.as_deref().unwrap_or(text));
    } else if let Some(url) = act.strip_prefix("sopen:") {
        if script::may_open(url) {
            ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL); // a mod's search row: sandbox rules
        }
    } else if let Some(line) = act.strip_prefix(quick::SETTING) {
        winrust_common::settings::index::open(line);
    } else if let Some(cmd) = act.strip_prefix("run:") {
        run_mod_cmd(cmd);
    } else if let Some(pid) = act.strip_prefix("kill:").and_then(|p| p.parse().ok()) {
        winrust_common::proc::kill(pid);
    } else if act == "store" {
        open_mod_store();
    } else if act == "issue" {
        issue_win::open(h);
    } else if act == "apps" {
        apps_win::open(h);
    } else if act == "mods" {
        if let Some(d) = winrust_common::mods::dir() {
            let _ = fs::create_dir_all(&d);
            open_path(d.to_string_lossy().into_owned());
        }
    }
}

pub(crate) unsafe fn get_clip() -> String {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    if OpenClipboard(null_mut()) == 0 {
        return String::new();
    }
    let g = GetClipboardData(13); // CF_UNICODETEXT
    let mut s = String::new();
    if !g.is_null() {
        let p = GlobalLock(g as _) as *const u16;
        if !p.is_null() {
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            GlobalUnlock(g as _);
        }
    }
    CloseClipboard();
    s
}

pub(crate) unsafe fn set_clip(text: &str) {
    let _ = try_copy(GetActiveWindow(), text);
}
pub(crate) unsafe fn try_copy(h: HWND, text: &str) -> bool {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    let w = wide(text);
    if OpenClipboard(h) == 0 {
        return false;
    }
    EmptyClipboard();
    let mut ok = false;
    let g = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
    if !g.is_null() {
        let data = GlobalLock(g);
        if !data.is_null() {
            std::ptr::copy_nonoverlapping(w.as_ptr(), data as *mut u16, w.len());
            GlobalUnlock(g);
            ok = !SetClipboardData(13, g as _).is_null();
        }
        if !ok {
            GlobalFree(g);
        }
    }
    CloseClipboard();
    ok
}

// Mod hotkeys: ids from MOD_KEY0 up, re-registered on every open so an edited mod file takes effect without a restart.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trust_requires_a_signed_hash_for_checked_installs() {
        let origins = HashMap::from([("checked.rhai".to_string(), true), ("unchecked.rhai".to_string(), false)]);
        let h = signed::sha256_hex(b"ok");
        let checked = HashMap::from([("checked.rhai".to_string(), h.clone()), ("signed-local.txt".to_string(), signed::sha256_hex(b"hi"))]);
        assert_eq!(trust_of("checked.rhai", "ok", &origins, &checked), ModTrust::Checked);
        assert_eq!(trust_of("checked.rhai", "changed", &origins, &checked), ModTrust::Refused);
        assert_eq!(trust_of("removed.rhai", "x", &HashMap::from([("removed.rhai".to_string(), true)]), &checked), ModTrust::Refused);
        assert_eq!(trust_of("unchecked.rhai", "changed", &origins, &checked), ModTrust::Unchecked);
        assert_eq!(trust_of("signed-local.txt", "hi", &HashMap::new(), &checked), ModTrust::Checked);
        assert_eq!(trust_of("mine.txt", "command x = y", &HashMap::new(), &checked), ModTrust::Unchecked);
    }

}
