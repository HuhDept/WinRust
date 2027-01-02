//! topbar: the bottom bar instead of the taskbar, plus reshell hotkeys and the PowerShell profile block.
use super::lyrics;
use crate::*;

pub(crate) fn bar_dir() -> PathBuf {
    program_files().join("topbar")
}

/// The View Bar Spotify widget lives in the signed-in user's profile, so its settings.ini is writable even though the installer
/// runs elevated. Everything in that profile is done `launch::as_user`. None when nobody is signed in.
pub(crate) fn vbs_exe() -> Option<PathBuf> {
    user_local_appdata().map(|d| d.join(r"WinRust\spotify-widget\view-bar-spotify.exe"))
}

pub(crate) fn user_local_appdata() -> Option<PathBuf> {
    winrust_common::launch::user_profile().map(|p| p.join(r"AppData\Local"))
}

pub(crate) fn user_roaming_appdata() -> Option<PathBuf> {
    winrust_common::launch::user_profile().map(|p| p.join(r"AppData\Roaming"))
}

/// The bar's theme backups that are still there: it could not be started as the user, or did not finish. Done with the
/// user's own rights (a registry or folder link of theirs then leads nowhere they could not write anyway). With another
/// account's UAC, `HKCU` here is aimed at the signed-in user (WINRUST_SID). A failed write keeps the backup.
/// The backup names, the "none" value and the notice match `plugins/topbar/src/system_theme.rs`: keep them in step.
fn restore_theme_left_behind() {
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    let Some(roaming) = user_roaming_appdata() else { return };
    let restored = winrust_common::launch::as_user(|| {
        let mut restored = false;
        for (file, name) in [("topbar-system-theme.txt", "SystemUsesLightTheme"), ("topbar-apps-theme.txt", "AppsUseLightTheme")] {
            let file = roaming.join(file);
            let Ok(text) = fs::read_to_string(&file) else { continue };
            let done = match text.trim() {
                "none" => i18n::reg::delete_value(KEY, name),
                v => v.parse().is_ok_and(|v| i18n::reg::set_dword(KEY, name, v)),
            };
            if done {
                let _ = fs::remove_file(file);
                restored = true;
            }
        }
        restored
    });
    if restored == Some(true) {
        theme_changed();
    }
}

/// Tells running programs and the taskbar to read the light/dark switches again.
fn theme_changed() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};
    let what: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
    // SAFETY: `what` is NUL-terminated and outlives the call; no result is asked for
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, what.as_ptr() as isize, SMTO_ABORTIFHUNG, 200, std::ptr::null_mut());
    }
}

pub(crate) const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

// topbar.cfg next to topbar.exe (the bar re-reads it every few seconds). Missing file = OneDrive hidden.
pub(crate) fn cfg_path() -> PathBuf {
    bar_dir().join("topbar.cfg")
}

pub(crate) fn od_hidden() -> bool {
    fs::read_to_string(cfg_path()).map_or(true, |c| !c.contains("hide_onedrive=0"))
}

pub(crate) fn set_od_hidden(v: bool) -> Result<(), String> {
    fs::create_dir_all(bar_dir()).and_then(|_| fs::write(cfg_path(), format!("hide_onedrive={}\n", v as u8))).map_err(|e| e.to_string())
}

// Optional reversible HKLM policy to disable Windows Feeds (Win10 19041..21999) or Widgets (Win11 22000+).
// Recorded in topbar's change journal so uninstall deletes the policy value if it was absent beforehand.
const FEEDS_PREF_KEY: &str = r"HKLM\SOFTWARE\plugin-launcher";
const HIDE_FEEDS: &str = "HideFeedsWidgets";

pub(crate) fn topbar_journal() -> Result<Journal, String> {
    Journal::open("topbar", Vec::new)
}

pub(crate) fn feeds_policy_supported() -> bool {
    i18n::shell_block::feeds_policy_for_build(i18n::windows_build()).is_some()
}

pub(crate) fn feeds_hidden() -> bool {
    i18n::reg::get_dword(FEEDS_PREF_KEY, HIDE_FEEDS) == Some(1)
}

fn apply_feeds_policy(j: &Journal) -> Result<(), String> {
    if let Some((key, name)) = i18n::shell_block::feeds_policy_for_build(i18n::windows_build()) {
        j.set_reg(key, name, "REG_DWORD", "0")?;
    }
    Ok(())
}

/// Toggles the opt-in HKLM Feeds/Widgets policy. When topbar is installed, applies or restores the journal entry at once.
pub(crate) fn set_feeds_hidden(hide: bool) -> Result<(), String> {
    if bar_dir().join("topbar.exe").is_file() {
        let j = topbar_journal()?;
        if hide {
            apply_feeds_policy(&j)?;
        } else {
            j.give_back()?;
        }
    }
    reg_add_dword(FEEDS_PREF_KEY, HIDE_FEEDS, u32::from(hide))?;
    log(&format!("topbar: {HIDE_FEEDS}={}", hide as u8));
    Ok(())
}

// PowerShell profile block (profile.ps1 next to this file: zoxide, grep->rg, ll->eza, cat->bat) that lives exactly as long as topbar is installed.
// Written to Windows PowerShell 5.1 and, if installed, pwsh 7 (each has its own $PROFILE).
// The profile is the signed-in user's (session.rs), also when UAC was answered with another administrator.
// $o = the profile as it is, $t = without our block, $c = the encoding to write it back with. PowerShell 5.1's Get-Content takes
// UTF-8 without a BOM for ANSI, so the file is read through .NET: UTF-8 or a BOM; anything else byte for byte as Latin-1.
pub(crate) fn ps_strip() -> String {
    format!(r"$ErrorActionPreference='Stop'; {} $c=New-Object Text.UTF8Encoding($true,$true); $o=''; if(Test-Path -LiteralPath $p){{try{{$r=New-Object IO.StreamReader($p,$c,$true); try{{$o=$r.ReadToEnd(); $c=$r.CurrentEncoding}}finally{{$r.Close()}}}}catch{{$c=[Text.Encoding]::GetEncoding(28591); $o=[IO.File]::ReadAllText($p,$c)}}}}; $t=[regex]::Replace($o,'(?s)# >>> topbar >>>.*?# <<< topbar <<<\r?\n?','');", profile_path())
}
pub(crate) const PS_BLOCK: &str = include_str!("profile.ps1");
pub(crate) const SHELLS: [&str; 2] = ["powershell", "pwsh"];

// Where scripts are not allowed (the Windows default is Restricted) a profile only prints an error in every new window, so
// there the block is not written and an earlier one is taken out. Process scope is ours, not the user's: skipped.
pub(crate) fn profile_install() -> Result<(), String> {
    let add = "New-Item -Force -ItemType Directory (Split-Path $p) | Out-Null; [IO.File]::WriteAllText($p, $t.TrimEnd() + [Environment]::NewLine + $b + [Environment]::NewLine, $c)";
    let remove = "if($t.Trim()){[IO.File]::WriteAllText($p, $t, $c)}else{Remove-Item -LiteralPath $p}";
    shells_run(&format!("{}$b=@'\n{PS_BLOCK}'@; $e=Get-ExecutionPolicy -List | Where-Object {{$_.Scope -ne 'Process' -and $_.ExecutionPolicy -ne 'Undefined'}} | Select-Object -First 1; if([string]$e.ExecutionPolicy -match '^(RemoteSigned|Unrestricted|Bypass)$'){{{add}}}elseif($o.Contains('# >>> topbar >>>')){{{remove}}}", ps_strip()))
}

pub(crate) fn profile_uninstall() -> Result<(), String> {
    // a profile without our block is left as it is; one with nothing but the block is deleted
    shells_run(&format!("{} if($t -ne $o){{if($t.Trim()){{[IO.File]::WriteAllText($p, $t, $c)}}else{{Remove-Item -LiteralPath $p}}}}", ps_strip()))
}

/// Runs `script` in every shell. Only the first (always present) can fail the call: a missing pwsh is not an error.
pub(crate) fn shells_run(script: &str) -> Result<(), String> {
    let r = run(&winrust_common::launch::system_program(SHELLS[0]), &["-NoProfile", "-Command", script]);
    let _ = run(&winrust_common::launch::system_program(SHELLS[1]), &["-NoProfile", "-Command", script]);
    r
}

/// Rusty lyrics: next to the bar. It ends at once until the user switches it on ("Rusty lyrics: on" in the search).
fn lyrics_install(payload: &Path) {
    let exe = bar_dir().join("rusty-lyrics.exe");
    let _ = run("taskkill", &["/f", "/im", "rusty-lyrics.exe"]);
    soft("rusty-lyrics", put(&payload.join("rusty-lyrics.exe"), &exe));
    if user_roaming_appdata().is_some_and(|d| winrust_common::launch::as_user(|| lyrics::add(&d.join(r"WinRust\mods"))) == Some(true)) {
        let _ = winrust_common::launch::program(&exe.to_string_lossy());
    }
}

/// View Bar Spotify, its mod file and the `viewbar` command, all in the signed-in user's profile.
fn widget_install(src: &Path) {
    let (Some(exe), Some(la), Some(ra)) = (vbs_exe(), user_local_appdata(), user_roaming_appdata()) else { return };
    let _ = run("taskkill", &["/f", "/im", "view-bar-spotify.exe"]);
    let placed = winrust_common::launch::as_user(|| {
        let _ = fs::create_dir_all(exe.parent().unwrap());
        let mods = ra.join(r"WinRust\mods");
        let _ = fs::create_dir_all(&mods);
        let _ = fs::write(mods.join("view-bar-spotify.txt"), include_str!("../../mods/view-bar-spotify.txt"));
        let wa = la.join(r"Microsoft\WindowsApps");
        let _ = fs::create_dir_all(&wa);
        let _ = fs::write(wa.join("viewbar.cmd"), format!("@echo off\r\nrem View Bar Spotify\r\nset \"how=\"\r\nif /i \"%~1\"==\"off\" set \"how=--close\"\r\nstart \"\" \"{}\" %how%\r\n", exe.display()));
        put(src, &exe)
    });
    soft("view-bar-spotify", placed.unwrap_or(Ok(())));
    let _ = winrust_common::launch::program(&exe.to_string_lossy());
}

pub(crate) fn bar_install() -> Result<(), String> {
    with_payload(&["topbar.exe", "rs-du.exe", "reshell.exe", "oxid-settings.exe", "view-bar-spotify.exe", "rusty-lyrics.exe"], |d| {
        fs::create_dir_all(bar_dir()).map_err(|e| e.to_string())?;
        let _ = run("taskkill", &["/f", "/im", "oxid-settings.exe"]);
        put(&d.join("oxid-settings.exe"), &bar_dir().join("oxid-settings.exe"))?;
        widget_install(&d.join("view-bar-spotify.exe"));
        let dst = bar_dir().join("topbar.exe");
        let _ = run("taskkill", &["/f", "/im", "topbar.exe"]);
        put(&d.join("topbar.exe"), &dst)?;
        fs::create_dir_all(tm_dir()).map_err(|e| e.to_string())?;
        put(&d.join("rs-du.exe"), &tm_dir().join("rs-du.exe"))?; // topbar menu "Чистильщик диска"
        let rsh = bar_dir().join("reshell.exe"); // Win+1/2/3 desktop hotkeys, no args = hotkeys
        let _ = run("taskkill", &["/f", "/im", "reshell.exe"]);
        put(&d.join("reshell.exe"), &rsh)?;
        if logon_task("reshell", &rsh) {
            let _ = reg_del_val(RUN_KEY, "reshell");
        } else {
            reg_add_str(RUN_KEY, "reshell", &format!("\"{}\"", rsh.display()))?; // fallback
        }
        let _ = winrust_common::launch::program(&rsh.to_string_lossy());
        run(dst.to_str().unwrap(), &["--restore"])?; // clean state in case a killed instance left the taskbar hidden
        // The bar runs elevated (a task with the highest run level starts it at logon without a UAC prompt): that lets it close
        // elevated windows and click elevated apps' tray icons. It starts everything else through explorer, i.e. unelevated.
        // Fallback when the task cannot be made: the plain Run key and a normal-rights bar.
        if user_task("topbar", &dst, "", true, crate::task::When::Logon).is_ok() && crate::task::run("topbar").is_ok() {
            let _ = reg_del_val(RUN_KEY, "topbar");
        } else {
            WARN.lock().unwrap().push(tr!("installer.topbar_task_was_not_created_it_starts_vi").into());
            reg_add_str(RUN_KEY, "topbar", &format!("\"{}\"", dst.display()))?;
            let _ = winrust_common::launch::program(&dst.to_string_lossy()); // normal user token, like rs-launcher
        }
        clear_topbar_pause_state();
        lyrics_install(d);
        if feeds_hidden()
            && let Ok(j) = topbar_journal() {
                soft("feeds-policy", apply_feeds_policy(&j));
            }
        soft(tr!("installer.powershell_profile_was_not_written"), profile_install()); // a shell nicety, must not fail the bar install
        Ok(())
    })
}

/// The task manager's Speed page can block the Windows Start menu and widgets (boost/shell.rs), but only while the bar stands in
/// for them: without the bar there would be no Start menu at all. Only our own value goes, not another program's debugger.
fn unblock_start() {
    for exe in i18n::shell_block::SHELL_EXES {
        let key = i18n::shell_block::ifeo_key(exe);
        if i18n::reg::get_text(&key, "Debugger").is_some_and(|d| i18n::shell_block::is_noop_debugger(&d)) {
            soft(exe, reg_del_val(&key, "Debugger"));
        }
    }
}

pub(crate) fn bar_uninstall() -> Result<(), String> {
    // Teardown order: stop rs-shell & rs-desktop first (prevents watchdog respawning topbar),
    // then stop topbar and wait for exit, and ONLY THEN start Explorer so topbar cannot flip
    // Explorer's new Shell_TrayWnd into auto-hide before --restore (#5485, #5563).
    if rx_shell_replaced() {
        rx_stop_shell_overlay()?;
    }
    let journal = topbar_journal().ok();
    let feeds_restored = match journal.as_ref() {
        Some(j) => {
            let gr = j.give_back();
            let ok = gr.is_ok();
            soft("feeds-policy", gr);
            ok
        }
        None => true,
    };
    unblock_start();
    let _ = reg_del_val(RUN_KEY, "topbar");
    let _ = crate::task::stop("topbar");
    let _ = crate::task::delete("topbar");
    let _ = reg_del_val(RUN_KEY, "reshell");
    let _ = crate::task::stop("reshell");
    let _ = crate::task::delete("reshell");
    let _ = run("taskkill", &["/f", "/im", "reshell.exe"]);
    let _ = run("taskkill", &["/f", "/im", "topbar.exe"]);
    let mut tb_alive = !winrust_common::proc::pids("topbar.exe").is_empty();
    for _ in 0..20 {
        if !tb_alive {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        tb_alive = !winrust_common::proc::pids("topbar.exe").is_empty();
    }
    let tb_stop = if tb_alive {
        Err("topbar.exe did not exit before restoring Windows Explorer".into())
    } else {
        Ok(())
    };
    winrust_common::calm::wake_all(); // the bar was the one to wake the programs it had slowed
    // give Windows back the light/dark setting the Caelestia style changed
    let bar = bar_dir().join("topbar.exe");
    // runs with the signed-in user's token (their HKCU and %LOCALAPPDATA%), never as the account that answered UAC
    if bar.is_file() && winrust_common::launch::session_user_args(&bar, &["--caelestia-restore"]) {
        // wait for it: it deletes each backup when done, and tool_remove below kills every topbar.exe
        if let Some(roaming) = user_roaming_appdata() {
            let backups = ["topbar-system-theme.txt", "topbar-apps-theme.txt"].map(|n| roaming.join(n));
            for _ in 0..150 {
                if !backups.iter().any(|b| b.exists()) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }
    restore_theme_left_behind();
    let _ = run("taskkill", &["/f", "/im", "oxid-settings.exe"]);
    let _ = run("taskkill", &["/f", "/im", "rusty-lyrics.exe"]);
    let _ = run("taskkill", &["/f", "/im", "view-bar-spotify.exe"]);
    if let (Some(exe), Some(la), Some(ra)) = (vbs_exe(), user_local_appdata(), user_roaming_appdata()) {
        winrust_common::launch::as_user(|| {
            lyrics::remove(&ra.join(r"WinRust\mods"));
            let dir = exe.parent().unwrap();
            if super::owned::plain_dir(dir) == Ok(true) {
                let mut files = crate::update::target_files(&exe);
                if !files.is_empty() {
                    files.extend(["settings.ini", "settings.ini.novo", "errors.log"].map(|n| dir.join(n)).into_iter().filter(|p| p.is_file()));
                }
                let _ = super::owned::remove(dir, &files);
            }
            let _ = fs::remove_file(ra.join(r"WinRust\mods\view-bar-spotify.txt"));
            let _ = fs::remove_file(la.join(r"Microsoft\WindowsApps\viewbar.cmd"));
        });
    }
    soft("PowerShell profile", profile_uninstall());
    // Hook settings must not keep pointing to an exe that is about to go. Runs as the session user (their settings.json).
    let exe = bar_dir().join("topbar.exe");
    if exe.is_file()
        && matches!(
            winrust_common::launch::session_user_args_wait_outcome(&exe, &["--claude-hooks", "off"], std::time::Duration::from_secs(5)),
            winrust_common::launch::SessionWaitOutcome::TimedOut
        )
    {
        WARN.lock().unwrap().push("topbar --claude-hooks off timed out".into());
    }
    if tb_stop.is_ok() {
        winrust_common::settings::ensure_explorer_shell();
    }
    let exe = bar_dir().join("topbar.exe"); // a killed bar cannot restore the taskbar itself
    let restore_res = if exe.is_file() {
        resolve_restore_outcome(
            winrust_common::launch::session_user_args_wait_outcome(&exe, &["--restore"], std::time::Duration::from_secs(10)),
            || run(exe.to_str().unwrap(), &["--restore"]),
        )
    } else {
        Ok(())
    };
    let mut explorer_ok = winrust_common::settings::explorer_ready();
    let mut tray_vis = native_tray_visible();
    for attempt in 0..20 {
        if explorer_ok && tray_vis {
            break;
        }
        if explorer_ok && !tray_vis && matches!(attempt, 0 | 10) {
            show_native_tray_and_announce();
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        explorer_ok = winrust_common::settings::explorer_ready();
        tray_vis = native_tray_visible();
    }
    let recovery_res = verify_native_shell_recovery(tb_stop, restore_res, explorer_ok, tray_vis);
    let r = recovery_res.and_then(|()| tool_remove("topbar")); // keep topbar.exe on failure so uninstall can be retried
    if let Some(ref j) = journal {
        j.finish_if(feeds_restored && r.is_ok() && !bar_dir().join("topbar.exe").is_file());
    }
    if r.is_ok() {
        clear_topbar_pause_state();
    }
    cleaner_release(tm_dir().join("rtaskmgr-win32.exe").is_file());
    r
}
