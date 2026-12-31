use crate::*;
mod cleanup;

pub(crate) const TASK: &str = "rs-search";

pub(crate) fn index_request(args: &[String]) -> Option<(char, &str)> {
    let [drive, sid] = args else { return None };
    let [d] = drive.as_bytes() else { return None };
    (d.is_ascii_uppercase() && winrust_common::reg::valid_sid(sid)).then_some((*d as char, sid))
}

#[test]
fn index_request_requires_exactly_one_letter_and_a_sid() {
    let sid = "S-1-5-21-1-2-3-1001";
    assert_eq!(index_request(&["D".into(), sid.into()]), Some(('D', sid)));
    for args in [vec![], vec!["D"], vec!["", sid], vec!["D:", sid], vec!["d", sid], vec!["Ｄ", sid],
                 vec!["D", ""], vec!["D", "S-1-5 --install"], vec!["D", sid, "--install"]] {
        assert!(index_request(&args.into_iter().map(str::to_string).collect::<Vec<_>>()).is_none());
    }
}

pub(crate) fn ps(script: &str) -> Result<String, String> {
    let o = std::process::Command::new(winrust_common::launch::system_program("powershell"))
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|e| winrust_common::trf!("rust_search.cannot_run_powershell", e = e))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&o.stderr).into_owned())
    }
}

/// Escapes a value for a PowerShell single-quoted literal (`'...'`), including Unicode single-quote
/// characters that PowerShell also parses as string delimiters.
fn ps_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
    }
    out
}

pub(crate) fn whoami_script(whoami: &str) -> String {
    format!("& '{}' /user /fo csv /nh", ps_escape(whoami))
}

pub(crate) fn install_dir() -> std::path::PathBuf {
    PathBuf::from(winrust_common::launch::program_files_dir()).join("rs-search")
}

pub(crate) fn system_cache_dir() -> std::path::PathBuf {
    PathBuf::from(winrust_common::launch::windows_dir()).join(r"System32\config\systemprofile\AppData\Local\rs-search")
}

/// Registers and starts one boot task per drive. A drive whose task was disabled (Task Scheduler, `Disable-ScheduledTask`)
/// stays disabled and is not started: reinstalling or updating must not bring back a drive the user turned off.
pub(crate) fn task_script(drives: &[char], exe: &str, sid: &str) -> String {
    assert!(drives.iter().all(char::is_ascii_alphabetic), "invalid drive letters: {drives:?}");
    assert!(winrust_common::reg::valid_sid(sid), "invalid SID: {sid}");
    let list = drives.iter().map(|d| format!("'{d}'")).collect::<Vec<_>>().join(",");
    let exe = ps_escape(exe);
    format!(
        "$off = @(Get-ScheduledTask -TaskName '{TASK}-*' -ErrorAction SilentlyContinue | Where-Object State -eq 'Disabled' | ForEach-Object TaskName); \
         Unregister-ScheduledTask -TaskName {TASK} -Confirm:$false -ErrorAction SilentlyContinue; \
         $t = New-ScheduledTaskTrigger -AtStartup; \
         $s = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -Priority 4 -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1); \
         foreach ($d in {list}) {{ \
           $n = \"{TASK}-$d\"; \
           $a = New-ScheduledTaskAction -Execute '{exe}' -Argument \"-d $d --serve --allow {sid}\"; \
           Register-ScheduledTask -TaskName $n -Action $a -Trigger $t -Settings $s -User SYSTEM -RunLevel Highest -Force | Out-Null; \
           if ($off -contains $n) {{ Disable-ScheduledTask -TaskName $n | Out-Null; \"off $d\" }} else {{ Start-ScheduledTask -TaskName $n }} \
         }}"
    )
}

/// Runs `rs --serve` for every fixed NTFS or ReFS drive at boot, as SYSTEM, from Program Files (admin-only writable:
/// a SYSTEM task must never run a binary from a user-writable folder). The installing user gets the pipes.
pub(crate) fn install() -> Result<(), String> {
    // the installer passes the signed-in user's SID when UAC was answered with another administrator
    let (sid, who) = match env::var(winrust_common::reg::SID_ENV).ok().filter(|s| winrust_common::reg::valid_sid(s)) {
        Some(sid) => (sid, String::new()),
        None => {
            let who = ps(&whoami_script(&winrust_common::launch::system_program("whoami")))?;
            (who.trim().rsplit('"').nth(1).unwrap_or("").to_string(), who) // "DOM\user","S-1-5-..."
        }
    };
    if !winrust_common::reg::valid_sid(&sid) {
        return Err(winrust_common::trf!("rust_search.cannot_determine_your_sid_from", who = who));
    }
    let drives = fixed_indexed_drives();
    if drives.is_empty() {
        return Err(winrust_common::tr!("rust_search.no_fixed_ntfs_or_refs").into());
    }
    let _ = ps(&format!("Get-ScheduledTask -TaskName '{TASK}*' -ErrorAction SilentlyContinue | Stop-ScheduledTask; Start-Sleep 1"));
    let dir = install_dir();
    let dst = dir.join("rs.exe");
    let me = env::current_exe().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| winrust_common::trf!("rust_search.run_as_admin", dir.display(), e = e))?;
    if me.canonicalize().ok() != dst.canonicalize().ok() {
        std::fs::copy(&me, &dst).map_err(|e| winrust_common::trf!("rust_search.copy_to", dst.display(), e = e))?;
    }
    let off: Vec<String> = ps(&task_script(&drives, &dst.display().to_string(), &sid))?.lines().filter_map(|l| l.trim().strip_prefix("off ")).map(|d| format!("{d}:")).collect();
    let names: Vec<String> = drives.iter().map(|d| format!("{d}:")).filter(|d| !off.contains(d)).collect();
    println!("{}", winrust_common::trf!("rust_search.installed_to_for_and_started", dst.display(), names.join(" ")));
    if !off.is_empty() {
        println!("{}", winrust_common::trf!("rust_search.kept_disabled", off.join(" ")));
    }
    Ok(())
}

pub(crate) fn uninstall_script() -> String {
    format!("Get-ScheduledTask -TaskName '{TASK}*' -ErrorAction SilentlyContinue | ForEach-Object {{ Stop-ScheduledTask -InputObject $_; Unregister-ScheduledTask -InputObject $_ -Confirm:$false }}; Start-Sleep 1")
}

pub(crate) fn uninstall() -> Result<(), String> {
    ps(&uninstall_script())?;
    cleanup::uninstall_files(&install_dir(), &system_cache_dir())?;
    println!("{}", winrust_common::tr!("rust_search.uninstalled"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_script_escapes_single_quotes_in_exe() {
        let s = task_script(&['C'], r"C:\Program Files\O'Brien’s\rs.exe", "S-1-5-21-1-2-3-1001");
        assert!(s.contains(r"-Execute 'C:\Program Files\O''Brien’’s\rs.exe'"), "{s}");
    }

    #[test]
    fn whoami_script_quotes_full_path_and_escapes_quotes() {
        assert_eq!(whoami_script(r"C:\Windows\System32\whoami.exe"), r"& 'C:\Windows\System32\whoami.exe' /user /fo csv /nh");
        assert_eq!(whoami_script(r"C:\Win's\System32\whoami.exe"), r"& 'C:\Win''s\System32\whoami.exe' /user /fo csv /nh");
    }

    #[test]
    #[should_panic(expected = "invalid drive letters")]
    fn task_script_rejects_non_letter_drive() {
        let _ = task_script(&['C', '\''], r"C:\Program Files\rs-search\rs.exe", "S-1-5-21-1-2-3-1001");
    }

    #[test]
    #[should_panic(expected = "invalid SID")]
    fn task_script_rejects_invalid_sid() {
        let _ = task_script(&['C'], r"C:\Program Files\rs-search\rs.exe", "S-1-5-21-1\"; calc");
    }

    #[test]
    fn install_and_uninstall_scripts_cover_ntfs_and_refs_drives() {
        let install = task_script(&['C', 'E'], r"C:\Program Files\rs-search\rs.exe", "S-1-5-21-1-2-3-1001");
        assert!(install.contains("foreach ($d in 'C','E')"), "{install}");
        assert!(install.contains(r#"$n = "rs-search-$d""#), "{install}");
        assert!(install.contains(r#"-Argument "-d $d --serve --allow S-1-5-21-1-2-3-1001""#), "{install}");
        let un = uninstall_script();
        assert!(un.contains("Get-ScheduledTask -TaskName 'rs-search*'"), "{un}");
        assert!(un.contains("Unregister-ScheduledTask"), "{un}");
    }

    #[test]
    fn install_paths_ignore_bogus_environment() {
        let root = std::env::temp_dir().join(format!("rs-install-paths-{}", std::process::id()));
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "install::tests::install_paths_ignore_bogus_environment_child"])
            .env("RS_TEST_BOGUS_PF", root.join("ProgramFiles"))
            .env("RS_TEST_BOGUS_WIN", root.join("Windows"))
            .status()
            .unwrap();
        assert!(status.success(), "child test failed");
    }

    #[test]
    #[ignore = "run by install_paths_ignore_bogus_environment with bogus environment variables"]
    fn install_paths_ignore_bogus_environment_child() {
        let bogus_pf = PathBuf::from(std::env::var_os("RS_TEST_BOGUS_PF").expect("bogus ProgramFiles"));
        let bogus_win = PathBuf::from(std::env::var_os("RS_TEST_BOGUS_WIN").expect("bogus Windows"));
        unsafe {
            std::env::set_var("ProgramFiles", &bogus_pf);
            std::env::set_var("SystemRoot", &bogus_win);
            std::env::set_var("windir", &bogus_win);
            std::env::remove_var("RS_TEST_BOGUS_PF");
            std::env::remove_var("RS_TEST_BOGUS_WIN");
        }
        assert_eq!(std::env::var_os("ProgramFiles").as_deref(), Some(bogus_pf.as_os_str()));
        assert_eq!(std::env::var_os("SystemRoot").as_deref(), Some(bogus_win.as_os_str()));
        assert_eq!(install_dir(), PathBuf::from(winrust_common::launch::program_files_dir()).join("rs-search"));
        assert!(!install_dir().starts_with(&bogus_pf));
        assert_eq!(system_cache_dir(), PathBuf::from(winrust_common::launch::windows_dir()).join(r"System32\config\systemprofile\AppData\Local\rs-search"));
        assert!(!system_cache_dir().starts_with(&bogus_win));
    }
}

