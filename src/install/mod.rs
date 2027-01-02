//! Install logic, shared by the window and the command line so both do exactly the same thing:
//! process/registry helpers, the embedded payload, and one file per plugin with its install/uninstall pair.
use crate::*;
mod explorer;
mod journal;
mod lyrics;
use winrust_common::install::owned;
mod put;
mod search;
mod session;
mod shell;
mod sid;
mod stage;
mod stage_dir;
mod sweep;
mod taskmgr;
mod tools;
mod topbar;
mod trial;
mod winreg;
mod wintools_links;
pub(crate) use {explorer::*, journal::*, put::*, search::*, session::*, shell::*, sid::*, taskmgr::*, tools::*, topbar::*, trial::*, winreg::*};

/// True when a registry `add` or `delete` targets an Image File Execution Options (IFEO) key.
pub(crate) fn is_ifeo_mutation(op: &str, key: &str) -> bool {
    matches!(op, "add" | "delete") && key.contains("Image File Execution Options")
}

/// The hint appended when an IFEO (image-hijack) registry change is refused. Shared by `out` (the reg.exe path) and
/// `winreg::reg_err` (the native path that installs, uninstalls and journal replay take), so the two copies cannot drift (#1285, #4248).
pub(crate) fn ifeo_refusal_hint() -> &'static str {
    tr!("installer.windows_refused_this_image_hijack_ifeo_k")
}

pub(crate) fn out(prog: &str, args: &[&str]) -> Result<String, String> {
    // reg.exe: HKCU means the signed-in user's, not the elevated account's (see session.rs)
    let owned: Vec<String> = if prog == "reg" { i18n::reg::user_args(args) } else { args.iter().map(|a| a.to_string()).collect() };
    let resolved = winrust_common::launch::system_program(prog);
    let o = child_command(&resolved, &owned).output().map_err(|e| format!("{prog}: {e}"))?;
    if o.status.success() {
        Ok(winrust_common::oem_to_utf8(&o.stdout))
    } else {
        let detail = debloat_undo_error(prog, args, &o.stdout, &o.stderr).or_else(|| purge_apply_error(prog, args, &o.stdout, &o.stderr)).unwrap_or_else(|| {
            // Windows console tools write the OEM code page to a pipe (#1285).
            format!("{}{}", winrust_common::oem_to_utf8(&o.stdout).trim(), winrust_common::oem_to_utf8(&o.stderr).trim())
        });
        let mut e = format!("{prog} {}: {detail}", owned.join(" "));
        // an IFEO (image-hijack) change refused with access denied is a security-software or policy block, not a WinRust bug: say so (#1285, #4248)
        if prog == "reg" && owned.first().is_some_and(|op| owned.iter().skip(1).any(|a| is_ifeo_mutation(op, a))) {
            e.push('\n');
            e.push_str(ifeo_refusal_hint());
        }
        Err(e)
    }
}

pub(crate) fn run(prog: &str, args: &[&str]) -> Result<(), String> {
    out(prog, args).map(|_| ())
}

// Non-fatal failures of one install: shown as a count in the status line, spelled out in install.log.
pub(crate) static WARN: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(crate) fn soft(what: &str, r: Result<(), String>) {
    if let Err(e) = r {
        WARN.lock().unwrap().push(format!("{what}: {e}"));
    }
}

pub(crate) fn program_data() -> PathBuf {
    PathBuf::from(winrust_common::launch::program_data_dir())
}

/// Start Menu shortcut: search and the bar's Start panel list Start Menu shortcuts only.
pub(crate) fn start_lnk(name: &str) -> PathBuf {
    program_data().join(format!(r"Microsoft\Windows\Start Menu\Programs\{name}.lnk"))
}

pub(crate) fn shortcut(lnk: &Path, target: &Path, args: &str) -> Result<(), String> {
    run("powershell", &["-NoProfile", "-Command", &format!("$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}'); $s.TargetPath='{}'; $s.Arguments='{args}'; $s.Save()", lnk.display(), target.display())])
}

pub(crate) fn log(s: &str) {
    let d = program_data().join("plugin-launcher");
    // SYSTEM and admins append here: a folder another user made first must not stay theirs (a link in place of the log
    // would send the lines anywhere). A junction is removed, not followed: its target is somebody else's folder.
    if fs::symlink_metadata(&d).is_ok_and(|m| m.file_type().is_symlink()) {
        let _ = fs::remove_dir(&d);
    }
    let _ = fs::create_dir_all(&d);
    static LOCK: std::sync::Once = std::sync::Once::new();
    LOCK.call_once(|| {
        let dir = d.display().to_string();
        let _ = run("icacls", &[&dir, "/setowner", "*S-1-5-32-544", "/Q"]);
        let _ = run("icacls", &[&dir, "/inheritance:r", "/grant:r", "*S-1-5-32-544:(OI)(CI)F", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-545:(OI)(CI)RX", "/Q"]);
    });
    let file = d.join("install.log");
    if fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        let _ = fs::remove_file(&file);
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(file) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "[{t}] {s}"); // shortcut: unix seconds, no date formatting; upgrade if the log gets read by humans a lot
    }
}

pub(crate) fn reg_dword(key: &str, name: &str) -> Option<u32> {
    i18n::reg::get_dword(key, name)
}

/// A REG_SZ (or any string-like) value as text.
pub(crate) fn reg_str(key: &str, name: &str) -> Option<String> {
    i18n::reg::get_text(key, name)
}

include!(concat!(env!("OUT_DIR"), "/payload.rs")); // PAYLOAD: the exes listed in payload.txt, embedded by build.rs

/// Update without rebuilding the launcher: from a cargo `target\release` build an exe in the repository's `payload\`
/// wins over the embedded copy (two levels up). Only that layout is trusted: a `payload\` next to the launcher could
/// be a user's Downloads folder, and an installer started from there must never unpack the user's exes into Program
/// Files and SYSTEM tasks.
pub(crate) fn disk_payload() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let d = exe.parent()?;
    d.ends_with(r"target\release").then(|| d.join(r"..\..\payload")).filter(|p| p.is_dir())
}

/// Unpacks the `need`ed bundled plugins, runs `f` on them, deletes them. The folder is under
/// `%ProgramFiles%\WinRust` (admin-only writable), not %TEMP% and not the Program Files root: a user-level
/// process must not be able to swap an exe that is about to be installed as a SYSTEM task, and creating a
/// folder at the root needs create rights on the root itself, which debloat/AME tweaks and security
/// software often deny or mangle while the existing WinRust folder stays writable (#3657).
pub(crate) fn with_payload<T>(need: &[&str], f: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    let home = i18n::install::home();
    let home_existed = fs::symlink_metadata(&home).is_ok();
    fs::create_dir_all(&home).map_err(|e| format!("{}: {e}", home.display()))?;
    stage::require_plain(&home)?;
    stage::sweep_staging(&home, &program_files());
    let d = stage::fresh_dir(&home)?;
    let disk = disk_payload();
    let unpack = |n: &&str| -> Result<(), String> {
        let bytes = PAYLOAD.iter().find(|(m, _)| m == n).ok_or(trf!("installer.is_missing_from_the_build", n = n))?.1;
        match disk.as_ref().map(|p| p.join(n)).filter(|p| p.is_file()) {
            Some(src) => {
                log(&trf!("installer.from", src.display(), n = n));
                fs::copy(src, d.join(n)).map(|_| ())
            }
            None => fs::write(d.join(n), bytes),
        }
        .map_err(|e| trf!("installer.unpacking", e = e, n = n))
    };
    let r = need.iter().try_for_each(unpack).and_then(|_| f(&d));
    stage::discard(&d);
    stage::discard_new_home(&home, home_existed);
    r
}

pub(crate) fn program_files() -> PathBuf {
    PathBuf::from(winrust_common::launch::program_files_dir())
}

// shortcut: Windows makes at most one restore point per 24 h and it needs System Protection on; failures are ignored.
pub(crate) fn checkpoint() -> Result<(), String> {
    // a stuck System Restore must not hold the whole install (#331); powershell is left to finish on its own
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(run("powershell", &["-NoProfile", "-Command", "Checkpoint-Computer -Description 'Plugin Launcher' -RestorePointType MODIFY_SETTINGS"])));
    rx.recv_timeout(std::time::Duration::from_secs(120)).unwrap_or_else(|_| Err("Checkpoint-Computer: > 120 s".into()))
}

pub(crate) fn not_admin_msg() -> &'static str {
    tr!("installer.not_an_administrator_run_the_installer_a")
}

pub(crate) fn require_admin() -> Result<(), String> {
    if winrust_common::proc::elevated() { Ok(()) } else { Err(not_admin_msg().into()) }
}

// Shared by the window and the command line, so both do exactly the same thing.
pub(crate) fn install_plugin(i: usize) -> Result<String, String> {
    let p = &PLUGINS[i];
    let (inst, uninst) = p.actions.ok_or(tr!("installer.installation_is_not_available"))?;
    require_admin()?;
    init().inspect_err(|e| log(&trf!("installer.error_3", p.name, e = e)))?; // before anything is written: no user, no install
    let was = (p.installed)(); // already installed = an update: a failure must not remove the working copy
    WARN.lock().unwrap().clear();
    // one per run is enough: Windows keeps at most one a day, and each try starts PowerShell
    static POINT: AtomicBool = AtomicBool::new(false);
    if !POINT.swap(true, Relaxed) {
        soft(tr!("installer.restore_point_was_not_created"), checkpoint());
    }
    if let Err(e) = inst() {
        log(&trf!("installer.error_3", p.name, e = e));
        if should_skip_outer_rollback(was, p.name == RUST_EXPLORER && take_rx_self_handled()) {
            return Err(e);
        }
        let rollback = match uninst() {
            Ok(()) => tr!("installer.automatic_rollback_completed").to_string(),
            Err(u) => trf!("installer.automatic_rollback_failed", u = u),
        };
        log(&format!("{}: {rollback}", p.name));
        return Err(format!("{e} ({rollback})"));
    }
    updater_sync(); // first install: the WinRust-update task appears (a failure is a warning)
    let w = WARN.lock().unwrap().clone();
    log(&format!("{}: {} {}", p.name, if was { tr!("installer.updated") } else { tr!("installer.installed") }, w.join(" | ")));
    let note = if w.is_empty() { String::new() } else { trf!("installer.warnings_see_programdata_plugin_launcher", w.len()) };
    Ok(format!("{} {}.{note}", p.name, if was { tr!("installer.updated") } else { tr!("installer.installed") }))
}

pub(crate) fn uninstall_plugin(i: usize) -> Result<String, String> {
    let p = &PLUGINS[i];
    let (_, uninst) = p.actions.ok_or(tr!("installer.uninstall_is_not_available"))?;
    require_admin()?;
    WARN.lock().unwrap().clear();
    init_soft();
    uninst().inspect_err(|e| log(&trf!("installer.uninstall_error", p.name, e = e)))?;
    updater_sync();
    let w = WARN.lock().unwrap().clone();
    log(&format!("{}: {} {}", p.name, tr!("installer.removed"), w.join(" | ")));
    let note = if w.is_empty() { String::new() } else { trf!("installer.warnings_see_programdata_plugin_launcher", w.len()) };
    Ok(trf!("installer.removed_2", p.name, note = note))
}

fn starts_at_logon(name: &str, exe: &Path, args: &str) -> bool {
    i18n::reg::get_text(RUN_KEY, name).is_some_and(|s| s.eq_ignore_ascii_case(&format!("\"{}\"{args}", exe.display())))
}

/// Something of the plugin is still there although its main exe is gone (an antivirus took it): it must stay removable.
pub(crate) fn leftovers(name: &str) -> bool {
    match name {
        "rust-search" => program_files().join(r"WinRust\journal\rust-search.txt").is_file(),
        "rust-explorer" => rx_leftovers(),
        "rtaskmgr-win32" => tm_leftovers(),
        "topbar" | "wiztree" | "photoview" | "rust-settings" | "rust-shortcuts" | "mod-store" | "rust-explorer-app" | "winrust-shot" | "wintools" | "debloat" | "purge" => {
            tool_files(name).is_ok_and(|files| !files.is_empty()) || tool_link(name).is_some() || match name {
                "topbar" => program_files().join(r"WinRust\journal\topbar.txt").is_file() || ["topbar", "reshell"].iter().any(|n| {
                    let exe = bar_dir().join(format!("{n}.exe"));
                    starts_at_logon(n, &exe, "") || crate::task::launches(n, &exe)
                }),
                "rust-settings" => starts_at_logon("WinRustWallpaper", &st_dir().join("rs-wallpaper.exe"), "")
                    || starts_at_logon("WinRustNightLight", &st_dir().join("rust-settings.exe"), " --nightlight"),
                "wintools" => wt_leftovers(),
                "photoview" => i18n::reg::exists(r"HKLM\SOFTWARE\WinRust\PhotoView\Capabilities", Some("ApplicationName")),
                _ => false,
            }
        }
        _ => false,
    }
}

/// What happens to the settings of the user when everything is removed.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Settings {
    Keep,
    Delete,
    Ask,
}

/// After the last plugin: its files in the user's folders. Done as the user, who could have put a link there. Undo data
/// (debloat, purge, the cleaner's quarantine) is not touched: it may still be needed.
fn sweep(what: Settings) {
    let (Some(roaming), Some(local)) = (user_roaming_appdata(), user_local_appdata()) else { return };
    let d = sweep::Folders { roaming, temp: local.join("Temp"), local };
    let fail = |f: Option<Vec<String>>| f.into_iter().flatten().for_each(|e| WARN.lock().unwrap().push(e));
    fail(winrust_common::launch::as_user(|| sweep::delete(&d, &sweep::traces(&d))));
    let ask = || {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let text = tr!("installer.delete_your_winrust_settings_reminders_a");
        unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("WinRust").as_ptr(), MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION | MB_SETFOREGROUND) == IDYES }
    };
    if what == Settings::Keep || what == Settings::Ask && !ask() {
        return;
    }
    fail(winrust_common::launch::as_user(|| sweep::delete(&d, &sweep::settings(&d))));
    for key in [r"HKCU\Software\WinRust", r"HKCU\Software\rs-shell"] {
        soft(key, reg_del_tree(key));
    }
    let shared = program_data().join("WinRust");
    soft(&shared.display().to_string(), sweep::remove(&shared).map_err(|e| e.to_string()));
}

pub(crate) fn rollback(settings: Settings) -> Result<String, String> { rollback_with(settings, |_, _| {}) }

pub(crate) fn rollback_with(settings: Settings, mut on_result: impl FnMut(usize, Result<(), &str>)) -> Result<String, String> {
    require_admin()?;
    WARN.lock().unwrap().clear();
    init_soft();
    // reverse install order: rust-explorer (which switched Explorer off) goes before topbar, else the session is left with no panel and no shell
    let mut errs = Vec::new();
    let mut failed_removals: Vec<&'static str> = Vec::new();
    for (i, p) in PLUGINS.iter().enumerate().rev() {
        if !((p.installed)() || leftovers(p.name)) { continue; }
        let Some((_, uninst)) = p.actions else { continue };
        if let Some(dep) = blocked_by_failed_removal(p.name, &failed_removals) {
            let e = format!("skipped because {dep} failed to uninstall");
            log(&format!("{}: {e}", p.name));
            on_result(i, Err(&e));
            errs.push(format!("{}: {e}", p.name));
            failed_removals.push(p.name);
            continue;
        }
        match uninst() {
            Ok(()) => on_result(i, Ok(())),
            Err(e) => {
                log(&format!("{}: {e}", p.name));
                on_result(i, Err(&e));
                errs.push(format!("{}: {e}", p.name));
                failed_removals.push(p.name);
            }
        }
    }
    updater_sync(); // nothing left: the update task and the installer copy go too
    if errs.is_empty() && !PLUGINS.iter().any(|p| (p.installed)() || leftovers(p.name)) {
        sweep(settings);
    }
    let warnings = WARN.lock().unwrap().join(" | ");
    let note = if warnings.is_empty() { "" } else {
        log(&format!("rollback: {warnings}"));
        tr!("installer.see_warnings_in_programdata_plugin_launc")
    };
    if errs.is_empty() {
        Ok(trf!("installer.all_plugins_removed", note = note))
    } else {
        Err(format!("{}{note}", errs.join("; ")))
    }
}
