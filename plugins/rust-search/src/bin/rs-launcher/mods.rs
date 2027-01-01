use crate::*;

pub(crate) static CHECKED: std::sync::Mutex<Option<HashMap<String, String>>> = std::sync::Mutex::new(None);

/// The store's catalog with each mod's "checked by a moderator" mark, downloaded at most every 10 minutes (each keystroke
/// asks again). Worker threads only. A missing or wrongly signed verified list just leaves every mod unchecked.
pub(crate) fn store_catalog() -> Option<Vec<(winrust_common::mods::Entry, bool)>> {
    use winrust_common::mods;
    static CACHE: std::sync::Mutex<Option<(Instant, Vec<mods::Entry>)>> = std::sync::Mutex::new(None);
    let cached = CACHE.lock().unwrap().as_ref().filter(|(at, _)| at.elapsed().as_secs() < 600).map(|(_, l)| l.clone());
    let list = match cached {
        Some(l) => l,
        None => {
            let text = mods::fetch(&format!("{}index.txt", mods::STORE))?;
            // Once the owner starts signing the catalog (mods/index.sig), a bad signature rejects it. No .sig yet: older
            // repositories keep working while the signature is rolled out.
            if let Some(sig) = mods::fetch(&format!("{}index.sig", mods::STORE))
                && !signed::index_verified(text.as_bytes(), &sig, signed::KEY)
            {
                return None;
            }
            let l = mods::parse_index(&text);
            let signed = mods::fetch(&format!("{}verified.txt", mods::STORE))
                .zip(mods::fetch(&format!("{}verified.sig", mods::STORE)))
                .and_then(|(t, s)| signed::verified(t.as_bytes(), &s, signed::KEY))
                .unwrap_or_default();
            *CHECKED.lock().unwrap() = Some(signed.into_iter().map(|(h, f)| (f, h)).collect());
            *CACHE.lock().unwrap() = Some((Instant::now(), l.clone()));
            l
        }
    };
    let checked = CHECKED.lock().unwrap().clone().unwrap_or_default();
    let local = mods::local(&list); // mods put in the folder by hand: listed too, so they do not look uninstalled (#808)
    Some(list.into_iter().map(|e| { let ok = checked.contains_key(&e.file); (e, ok) }).chain(local.into_iter().map(|e| (e, false))).collect())
}

// A mod file downloaded (and, for .rhai scripts, verified) by a worker thread: lParam = Box<ModGot>.
pub(crate) const WM_MODGOT: u32 = WM_APP + 10;

pub(crate) enum ModResult {
    DownloadFailed,
    Tampered,
    ScriptErr(String),
    Ready { text: String, perms: Option<script::Perms> },
}

pub(crate) struct ModGot {
    pub file: String,
    pub checked: bool,
    pub result: ModResult,
}

const VIEW_BAR_SPOTIFY_MOD: &str = "view-bar-spotify.txt";
const VIEW_BAR_SPOTIFY_CLOSE_EVENT: &str = "ViewBarSpotify.rust.close";

/// Ask the bundled View Bar Spotify process to exit after its mod definition is removed.
/// This is deliberately a named, built-in lifecycle hook rather than executing a command
/// from the mod file: .txt mods may contain arbitrary user commands.
unsafe fn close_view_bar_spotify(file: &str) {
    if !is_view_bar_spotify_mod(file) { return; }
    signal_close_event(VIEW_BAR_SPOTIFY_CLOSE_EVENT);
}

fn is_view_bar_spotify_mod(file: &str) -> bool {
    file.eq_ignore_ascii_case(VIEW_BAR_SPOTIFY_MOD)
}

unsafe fn signal_close_event(event_name: &str) {
    use windows_sys::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
    let name = wide(event_name);
    let event = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
    if !event.is_null() {
        SetEvent(event);
        CloseHandle(event);
    }
}

/// Runs on the download worker thread so untrusted scripts are never compiled or evaluated on the UI thread.
fn prepare_mod(file: &str, checked: bool, text: Option<String>) -> ModResult {
    let Some(text) = text else { return ModResult::DownloadFailed };
    if checked && CHECKED.lock().unwrap().as_ref().and_then(|c| c.get(file).cloned()) != Some(signed::sha256_hex(text.as_bytes())) {
        return ModResult::Tampered;
    }
    let perms = if file.ends_with(".rhai") {
        match script::check(&text) {
            Ok(sc) => Some(sc.perms),
            Err(e) => return ModResult::ScriptErr(e),
        }
    } else {
        None
    };
    ModResult::Ready { text, perms }
}

/// Store: shows what the downloaded mod is and does and saves it when the user agrees. A mod marked as checked must be
/// byte for byte the copy the moderator signed; scripts must compile. Startup programs and the script's top level run at once.
pub(crate) unsafe fn mod_got(h: HWND, got: ModGot) {
    use winrust_common::{mods::{self, Mod}, tr, trf};
    let ModGot { file, checked, result } = got;
    store_win::refresh(); // the download is over: the store's button stops saying "Downloading"
    let (text, perms) = match result {
        ModResult::DownloadFailed => return note(&trf!("rust_search.could_not_download_the_mod", file = file), MB_ICONERROR),
        ModResult::Tampered => return note(&trf!("rust_search.the_mod_changed_after_the", file = file), MB_ICONERROR),
        ModResult::ScriptErr(e) => return note(&trf!("rust_search.the_mod_has_an_error", file = file, e = e), MB_ICONERROR),
        ModResult::Ready { text, perms } => (text, perms),
    };
    let mark = if checked {
        tr!("rust_search.checked_by_a_winrust_moderator")
    } else {
        tr!("rust_search.not_checked_by_a_moderator")
    };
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
    let ask = trf!("rust_search.install_the_mod", file = file, mark = mark, body = body);
    if ask_box(h, &ask, MB_YESNO | if checked { MB_ICONQUESTION } else { MB_ICONWARNING }) != IDYES {
        return;
    }
    match mods::install(&file, &text) {
        Ok(new) => {
            load_mods(h);
            run_startups(&new);
        }
        Err(e) => note(&e, MB_ICONERROR),
    }
    store_win::refresh();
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

/// What Enter does on an instant row (quick.rs).
pub(crate) unsafe fn quick_act(h: HWND, act: &str) {
    if let Some((add, checked, file)) = quick::store_act(act) {
        let file = file.to_string();
        if add {
            let hw = h as isize;
            std::thread::spawn(move || {
                let text = winrust_common::mods::fetch(&format!("{}{file}", winrust_common::mods::STORE));
                let result = prepare_mod(&file, checked, text);
                let ptr = Box::into_raw(Box::new(ModGot { file, checked, result }));
                if unsafe { PostMessageW(hw as HWND, WM_MODGOT, 0, ptr as isize) } == 0 {
                    unsafe { drop(Box::from_raw(ptr)) };
                }
            });
        } else {
            let ask = winrust_common::trf!("rust_search.remove_the_mod", file = file);
            if ask_box(h, &ask, MB_YESNO | MB_ICONQUESTION) == IDYES {
                match winrust_common::mods::remove(&file) {
                    Ok(()) => close_view_bar_spotify(&file),
                    Err(e) => note(&e, MB_ICONERROR),
                }
                load_mods(h);
                store_win::refresh();
            }
        }
        return;
    }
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
    } else if let Some(cmd) = act.strip_prefix("run:") {
        run_mod_cmd(cmd);
    } else if let Some(pid) = act.strip_prefix("kill:").and_then(|p| p.parse().ok()) {
        winrust_common::proc::kill(pid);
    } else if act == "store" {
        store_win::open(h);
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
    fn prepare_mod_verifies_scripts_and_tampering_off_ui_thread() {
        assert!(matches!(prepare_mod("a.rhai", false, None), ModResult::DownloadFailed));
        // A tampered checked mod is rejected before running script::check
        assert!(matches!(prepare_mod("test-tamper-2849.rhai", true, Some("sleep(1e300)".into())), ModResult::Tampered));
        // Unchecked .rhai errors are surfaced without panicking
        assert!(matches!(prepare_mod("a.rhai", false, Some("sleep(1e300)".into())), ModResult::ScriptErr(_)));
        // Valid .rhai returns parsed permissions
        match prepare_mod("a.rhai", false, Some("// permissions: clipboard\ncommand \"x\" { 1 }".into())) {
            ModResult::Ready { perms: Some(p), .. } => assert!(p.clipboard),
            _ => panic!("expected Ready with clipboard permission"),
        }
        // Plain .txt mod skips script::check
        assert!(matches!(prepare_mod("a.txt", false, Some("command hi = notepad".into())), ModResult::Ready { perms: None, .. }));
    }

    #[test]
    fn spotify_cleanup_signals_only_the_known_event() {
        use windows_sys::Win32::{Foundation::WAIT_OBJECT_0, System::Threading::{CreateEventW, WaitForSingleObject}};
        unsafe {
            assert!(is_view_bar_spotify_mod("VIEW-BAR-SPOTIFY.TXT"));
            assert!(!is_view_bar_spotify_mod("other-mod.txt"));
            let test_name = format!("WinRust.test.spotify-close.{}", std::process::id());
            let name = wide(&test_name);
            let event = CreateEventW(null(), 1, 0, name.as_ptr());
            assert!(!event.is_null());
            signal_close_event(&test_name);
            assert_eq!(WaitForSingleObject(event, 0), WAIT_OBJECT_0);
            CloseHandle(event);

            // A different mod must not trigger the Spotify lifecycle hook.
            close_view_bar_spotify("some-other-mod.txt");
        }
    }
}
