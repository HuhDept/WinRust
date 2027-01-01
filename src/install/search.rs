//! rust-search: NTFS search service + Alt+Space launcher; disables Windows Search (reversibly) unless the user keeps it.
use crate::*;

/// Where launchers before the change journal kept the originals; turned into the journal's first lines, then deleted.
pub(crate) const STATE: &str = r"HKLM\SOFTWARE\plugin-launcher\rust-search";
/// Start menu entry so Windows search and WinRust's search card can find the mod store as an app.
pub(crate) const STORE_LNK: &str = "WinRust Mod Store";
pub(crate) const SB_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Search";

pub(crate) fn search_host_exe() -> &'static str {
    i18n::shell_block::search_host_exe(i18n::windows_build())
}

pub(crate) fn sh_key() -> String {
    i18n::shell_block::ifeo_key(search_host_exe())
}

pub(crate) fn prog_dir() -> PathBuf {
    program_files().join("rs-search")
}

/// What this plugin changed in the system (journal.rs). An install by an older launcher is read from STATE: the Windows
/// defaults where it saved nothing.
pub(crate) fn journal() -> Result<Journal, String> {
    let j = Journal::open("rust-search", || {
        if !i18n::reg::exists(STATE, None) && !prog_dir().join("rs.exe").is_file() {
            return vec![]; // never installed
        }
        let ws = svc_mode(reg_dword(STATE, "WSearchStart"), reg_dword(STATE, "WSearchDelayed")).unwrap_or("delayed-auto");
        let sb = reg_dword(STATE, "SearchboxMode").unwrap_or(2);
        vec![
            Entry::Svc { name: "WSearch".into(), mode: ws.into() },
            Entry::Reg { key: sh_key(), name: "Debugger".into(), old: None },
            Entry::Reg { key: SB_KEY.into(), name: "SearchboxTaskbarMode".into(), old: Some(("REG_DWORD".into(), sb.to_string())) },
        ]
    })?;
    let _ = reg_del_tree(STATE);
    Ok(j)
}

/// Stripped Windows builds (LTSC ISOs run through a debloater) have no WSearch service: nothing to switch off, not an error.
pub(crate) fn has_wsearch() -> bool {
    i18n::svc::exists("WSearch")
}

/// The switch in the component's settings: Windows' own search stays on next to ours (#1011). No value = off. In HKLM, where only
/// an administrator writes; a preference, so it outlives an uninstall.
const KEEP_KEY: &str = r"HKLM\SOFTWARE\plugin-launcher";
const KEEP: &str = "KeepWindowsSearch";

pub(crate) fn keep_windows_search() -> bool {
    i18n::reg::get_dword(KEEP_KEY, KEEP) == Some(1)
}

/// What the component says instead of its usual text (which promises to switch Windows' search off) while that one is kept.
pub(crate) fn kept_text(plugin: &str) -> Option<&'static str> {
    (plugin == "rust-search" && keep_windows_search()).then(|| tr!("installer.fast_ntfs_file_search_alt_space_windows"))
}

/// Turns the switch. With the search installed Windows changes at once; else the next install reads it. The choice is stored
/// last: after an error the switch stands where it was and the same click tries again.
pub(crate) fn set_keep_windows_search(keep: bool) -> Result<(), String> {
    WARN.lock().unwrap().clear();
    if prog_dir().join("rs.exe").is_file() {
        init()?; // whose taskbar setting it is
        let j = journal()?;
        // the launcher looks for the SearchHost block only when it starts, and from then on ends SearchHost
        let running = run("taskkill", &["/f", "/im", "rs-launcher.exe"]).is_ok();
        let r = if keep { give_back_windows_search(&j) } else { block_windows_search(&j) };
        if running {
            let _ = winrust_common::launch::program(&prog_dir().join("rs-launcher.exe").to_string_lossy());
        }
        r?;
    }
    reg_add_dword(KEEP_KEY, KEEP, u32::from(keep))?;
    log(&format!("rust-search: {KEEP}={} {}", keep as u8, WARN.lock().unwrap().join(" | ")));
    Ok(())
}

pub(crate) use winrust_common::search::pause_on_battery;

/// The second switch: background indexing waits while the PC runs on battery (#4667). The running services follow the
/// value by themselves.
pub(crate) fn set_pause_on_battery(pause: bool) -> Result<(), String> {
    use winrust_common::search::{BATTERY_KEY, BATTERY_VAL};
    reg_add_dword(BATTERY_KEY, BATTERY_VAL, u32::from(pause))?;
    log(&format!("rust-search: {BATTERY_VAL}={}", pause as u8));
    Ok(())
}

/// Windows Search off, every old value in the journal first.
fn block_windows_search(j: &Journal) -> Result<(), String> {
    if has_wsearch() {
        j.set_svc("WSearch", "disabled")?;
        let _ = i18n::svc::stop("WSearch");
    } else {
        WARN.lock().unwrap().push(tr!("installer.the_windows_search_service_wsearch_does").into());
    }
    // The Start/Win+S search UI host (SearchUI.exe / SearchApp.exe / SearchHost.exe depending on Windows build) is not a service,
    // so it gets the same IFEO trick as taskmgr: Windows runs `cmd /c exit` instead.
    let exe = search_host_exe();
    j.set_reg(&i18n::shell_block::ifeo_key(exe), "Debugger", "REG_SZ", "cmd.exe /c exit")?;
    let _ = run("taskkill", &["/f", "/im", exe]);
    // cosmetic, and UCPD may deny it (#299)
    soft("SearchboxTaskbarMode", j.set_reg(SB_KEY, "SearchboxTaskbarMode", "REG_DWORD", "0"));
    Ok(())
}

/// Windows Search as it was before the install (one that was off stays off).
fn give_back_windows_search(j: &Journal) -> Result<(), String> {
    j.give_back()?;
    start_wsearch();
    Ok(())
}

fn start_wsearch() {
    let k = svc_key("WSearch");
    if svc_mode(reg_dword(&k, "Start"), reg_dword(&k, "DelayedAutostart")).is_some_and(|m| m.ends_with("auto")) {
        let _ = i18n::svc::start("WSearch");
    }
}

pub(crate) fn install() -> Result<(), String> {
    let j = journal()?; // before anything changes: a failed install is rolled back from it
    let keep = keep_windows_search();
    if keep {
        give_back_windows_search(&j)?; // an update; before the launcher starts, which ends SearchHost while the block is there
    }
    with_payload(&["rs.exe", "rs-launcher.exe"], |src| {
        run(src.join("rs.exe").to_str().unwrap(), &["--install"])?; // copies itself to Program Files, registers boot tasks
        let dst = prog_dir().join("rs-launcher.exe"); // must live somewhere stable: --autostart registers its own path
        let _ = run("taskkill", &["/f", "/im", "rs-launcher.exe"]);
        put(&src.join("rs-launcher.exe"), &dst)?;
        soft(&trf!("installer.start_menu_shortcut_was_not_created_sear_2", n = STORE_LNK), shortcut(&start_lnk(STORE_LNK), &dst, "--store"));
        if logon_task("rs-launcher", &dst) {
            let _ = reg_del_val(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "rs-launcher");
        } else {
            run(dst.to_str().unwrap(), &["--autostart"])?; // fallback: Run key
        }
        // Before the launcher starts: it looks for the SearchHost block only then. Started first, a first install left it
        // without its guard, and Windows' search ran on until the next sign-in.
        let blocked = if keep { Ok(()) } else { block_windows_search(&j) };
        // with the desktop user's normal token (launch::program): started from here it would inherit admin rights, and
        // every file opened from search would run elevated too. Also after a failed block: an update keeps its launcher.
        let _ = winrust_common::launch::program(&dst.to_string_lossy());
        blocked
    })
}

pub(crate) fn uninstall() -> Result<(), String> {
    // Restore Windows Search before removing the launcher, keeping an empty journal until rs.exe is gone so a
    // retry never mistakes the already-restored install for a pre-journal one and replays legacy defaults (#3315).
    let j = journal()?;
    j.give_back()?;
    let _ = run("taskkill", &["/f", "/im", "rs-launcher.exe"]);
    let _ = reg_del_val(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "rs-launcher");
    let _ = crate::task::stop("rs-launcher");
    let _ = crate::task::delete("rs-launcher");
    start_wsearch();
    // run the unpacked copy: an exe cannot delete itself, so the installed one would leave its folder behind
    let files = with_payload(&["rs.exe"], |src| run(src.join("rs.exe").to_str().unwrap(), &["--uninstall"]));
    soft(STORE_LNK, super::owned::remove_file(&start_lnk(STORE_LNK)));
    // Also reached on first-install rollback, even if no executable was ever copied.
    let cleanup = tool_files("rust-search").and_then(|paths| super::owned::remove(&prog_dir(), &paths));
    let files = files.and(cleanup);
    // what the text search remembered about the user's files (the registry backups next to it stay)
    if let Some(local) = user_local_appdata() {
        winrust_common::launch::as_user(|| fs::remove_file(local.join(r"rs-search\content.bin")));
    }
    j.finish_if(files.is_ok() && !prog_dir().join("rs.exe").is_file());
    files
}
