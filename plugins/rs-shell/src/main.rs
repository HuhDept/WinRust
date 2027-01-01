// rs-shell              run as the user's shell: wallpaper, Run keys + Startup folders, topbar (restarted when it dies),
//                       explorer.exe as the fallback shell if topbar keeps dying
// rs-shell --enable     make it THIS user's shell (HKCU Winlogon\Shell; other users and the system are untouched)
// rs-shell --disable    back to the normal shell (deletes that one value)
// rs-shell --dry-run    print what it would start, change nothing
// rs-shell --overlay    run NEXT TO explorer.exe (it stays the shell): topbar + desktop + keep the bar alive. Started at logon by the "rs-overlay" scheduled task (HKCU Run as the fallback).
// Put it next to topbar.exe. Recovery from a black screen: Ctrl+Alt+Del -> Task Manager -> run explorer.exe,
// then `rs-shell --disable`; or sign in as another admin and run `reg delete` on the key printed by --enable.
// Also: starts `rust-explorer.exe --desktop` (desktop icons), Win+D = show desktop / bring the windows back (winrust-common),
// Win+E = file manager (rust-explorer.exe if next to us). Put rust-explorer.exe next to rs-shell.exe.
// shortcuts: Win+D only minimizes ordinary top-level windows (no per-monitor / virtual-desktop logic),
// Run .exe entries are started directly via winrust_common::launch::new_instance (CreateProcessW / ShellExecuteW; Task Manager's disabled list in StartupApproved is honoured;
// HKCU RunOnce entries are run once and removed; no HKLM RunOnce or startup-delay rules), topbar's "open" still shells out to explorer.exe for /select; upgrade when those matter.
mod autostart;
mod desktop_identity;
mod desktop_restore;
mod lnk;
mod overlay;
mod overlay_boot;
mod restarts;
mod runonce;
mod schedule;
mod shell;
mod topbar_policy;
mod topbar_task;
mod watch;

use autostart::{autostart, night_light_cmd, startup_run};
use overlay::{DesktopPolicy, bootstrap, overlay, replace_on};
use shell::{find_exe, run_shell};
use std::{os::windows::process::CommandExt, process::Command};
use winrust_common::{reg, startup};

const WINLOGON: &str = r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
pub(crate) const NO_WINDOW: u32 = 0x0800_0000;

/// A Command with null std handles. After FreeConsole() the shell has no valid ones, and spawn() inheriting
/// them fails with "The handle is invalid" (this broke every start the first time).
pub(crate) fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    c
}

fn reg(args: &[&str]) -> Option<String> {
    let o = Command::new("reg").args(args).creation_flags(NO_WINDOW).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}


fn main() {
    let a: Vec<String> = winrust_common::launch::args().skip(1).collect();
    let code = match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] => { if !bootstrap() && overlay_boot::claim_supervisor() { run_shell(); } 0 }
        ["--overlay"] => {
            let safe = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows_sys::Win32::UI::WindowsAndMessaging::SM_CLEANBOOT) != 0 };
            let custom_shell = reg::get_text(WINLOGON, "Shell").is_some_and(|s| s.to_ascii_lowercase().contains("rs-shell.exe"));
            if !safe && !custom_shell && !winrust_common::launch::leave_job() { overlay(); }
            0
        }
        ["--dry-run"] => {
            println!("{}", winrust_common::trf!("rs_shell.dry_run.desktop_policy", DesktopPolicy::new(replace_on(), reg::get_dword(r"HKCU\Software\rs-shell", "NativeDesktop") == Some(1))));
            println!("{}", winrust_common::trf!("rs_shell.dry_run.wallpaper", reg::get_text(r"HKCU\Control Panel\Desktop", "WallPaper")));
            let store = autostart::store::enabled().into_iter().map(|t| autostart::store::target(&t));
            autostart().into_iter().map(|e| e.cmd).chain(store).for_each(|c| println!("{}", winrust_common::trf!("rs_shell.dry_run.autostart", c = c)));
            runonce::pending_hkcu_run_once().iter().for_each(|e| println!("{}", winrust_common::trf!("rs_shell.dry_run.runonce", e.name, e.cmd)));
            let night = night_light_cmd(&reg::values(&format!(r"HKCU\{}", startup::RUN_KEY)), &reg::values(&startup::Scope::HkcuRun.approved_path()));
            println!("{}", winrust_common::trf!("rs_shell.dry_run.night_light", night));
            println!("{}", winrust_common::trf!("rs_shell.dry_run.topbar", find_exe("topbar.exe").display(), if find_exe("topbar.exe").exists() { winrust_common::tr!("rs_shell.dry_run.found") } else { winrust_common::tr!("rs_shell.dry_run.missing") }));
            println!("{}", winrust_common::trf!("rs_shell.dry_run.explorer_autostart", startup_run()));
            0
        }
        ["--enable"] => {
            let exe = std::env::current_exe().unwrap_or_default();
            if !find_exe("topbar.exe").exists() {
                eprintln!("{}", winrust_common::trf!("rs_shell.enable.topbar_missing", exe.display()));
                1
            } else if reg(&["add", WINLOGON, "/v", "Shell", "/t", "REG_SZ", "/d", &exe.to_string_lossy(), "/f"]).is_some() {
                println!("{}", winrust_common::trf!("rs_shell.enable.done", WINLOGON = WINLOGON));
                0
            } else { eprintln!("{}", winrust_common::tr!("rs_shell.reg_add_failed")); 1 }
        }
        ["--disable"] => {
            // deleting a value that is not there is fine too
            let _ = reg(&["delete", WINLOGON, "/v", "Shell", "/f"]);
            println!("{}", winrust_common::tr!("rs_shell.disable.done"));
            0
        }
        _ => { eprintln!("{}", winrust_common::tr!("rs_shell.usage")); 2 }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use crate::{autostart::{*, command::expand_env}, lnk::*, overlay::*, shell::find_explorer};

    #[test]
    fn finds_rust_explorer_next_to_shell_then_program_files_folders() {
        let base = std::env::temp_dir().join(format!("winrust-find-explorer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (own, pf) = (base.join("own"), base.join("pf"));
        let (rx_dir, top_dir) = (pf.join("rust-explorer"), pf.join("topbar"));
        std::fs::create_dir_all(&own).unwrap();
        std::fs::create_dir_all(&rx_dir).unwrap();
        std::fs::create_dir_all(&top_dir).unwrap();

        // Missing everywhere: None.
        assert_eq!(find_explorer(&own, &pf), None);

        // Directory named rust-explorer.exe is ignored.
        let own_exe = own.join("rust-explorer.exe");
        std::fs::create_dir(&own_exe).unwrap();
        assert_eq!(find_explorer(&own, &pf), None);
        std::fs::remove_dir(&own_exe).unwrap();

        // Fallback to topbar's folder.
        let top_exe = top_dir.join("rust-explorer.exe");
        std::fs::write(&top_exe, b"top").unwrap();
        assert_eq!(find_explorer(&own, &pf), Some(top_exe));

        // Program Files\rust-explorer takes precedence over topbar.
        let rx_exe = rx_dir.join("rust-explorer.exe");
        std::fs::write(&rx_exe, b"rx").unwrap();
        assert_eq!(find_explorer(&own, &pf), Some(rx_exe));

        // Next to rs-shell.exe takes precedence over Program Files folders.
        std::fs::write(&own_exe, b"own").unwrap();
        assert_eq!(find_explorer(&own, &pf), Some(own_exe));

        let _ = std::fs::remove_dir_all(&base);
    }
    #[test]
    fn native_desktop_overrides_replacement_and_prevents_desktop_respawn() {
        for replace in [false, true] {
            assert_eq!(DesktopPolicy::new(replace, true), DesktopPolicy { replace: false, custom_desktop: false });
        }
        assert_eq!(DesktopPolicy::new(true, false), DesktopPolicy { replace: true, custom_desktop: true });
        assert_eq!(DesktopPolicy::new(false, false), DesktopPolicy { replace: false, custom_desktop: true });
    }
    #[test]
    fn replace_policy_always_implies_custom_desktop() {
        for replace in [false, true] {
            for native in [false, true] {
                let policy = DesktopPolicy::new(replace, native);
                assert!(!policy.replace || policy.custom_desktop);
            }
        }
    }
    #[test]
    fn watches_the_autostart_exes() {
        let list = [r#""C:\a b\Steam.exe" -silent"#.to_string(), r"C:\d\y.exe /background".to_string(), r#""C:\Users\u\Startup\x.lnk""#.to_string()];
        let (exes, untracked) = expected_autostart(&entries(list.into(), vec![]));
        assert_eq!((exes.clone(), untracked), (vec!["steam.exe".to_string(), "y.exe".to_string()], 1));
        let mut seen = std::collections::HashSet::new();
        record_running(&mut seen, &[(1, "STEAM.EXE".to_string()), (2, "explorer.exe".to_string())]);
        assert_eq!(missing_autostart(&exes, &seen), ["y.exe"]);
        record_running(&mut seen, &[(3, "y.exe".to_string())]);
        // one-shot helper exited on the next tick: still counted as started so it is not re-launched
        record_running(&mut seen, &[(2, "explorer.exe".to_string())]);
        assert!(missing_autostart(&exes, &seen).is_empty());
        // Squirrel: the app it starts, not Update.exe
        let sq = [r#"C:\Users\u\AppData\Local\Discord\Update.exe --processStart Discord.exe"#.to_string(), r#""C:\S\Update.exe" --processStart "slack.exe" --process-start-args "--startup""#.to_string()];
        assert_eq!(expected_autostart(&entries(sq.into(), vec![])).0, ["discord.exe", "slack.exe"]);
        // script hosts and shells exit after their script: counted as untracked, not as apps that must keep running
        let scripts = [r#"wscript.exe "C:\x\a.vbs""#.to_string(), r#"powershell.exe -File C:\x\b.ps1"#.to_string(), r#""C:\Windows\System32\cmd.exe" /c C:\x\c.cmd"#.to_string()];
        assert_eq!(expected_autostart(&entries(scripts.into(), vec![])), (vec![], 3));
    }
    #[test]
    fn finds_the_exe_in_run_commands() {
        let exe_path = |cmd: &str| split_exe_command(cmd).map(|(exe, _)| exe);
        assert_eq!(exe_path(r#""C:\a b\x.exe" --hidden"#).as_deref(), Some(r"C:\a b\x.exe"));
        assert_eq!(exe_path(r"C:\d\y.exe /background").as_deref(), Some(r"C:\d\y.exe"));
        assert_eq!(exe_path("script.bat"), None);
        assert!(exe_path(r"%windir%\system32\z.exe").unwrap().to_lowercase().ends_with(r"system32\z.exe"));
    }
    #[test]
    fn splits_and_quotes_unquoted_paths_with_spaces() {
        assert_eq!(
            split_exe_command(r"C:\Program Files\Realtek\Audio\HDA\RAVCpl64.exe -s"),
            Some((r"C:\Program Files\Realtek\Audio\HDA\RAVCpl64.exe".into(), "-s".into()))
        );
        assert_eq!(
            split_exe_command(r"C:\Program Files (x86)\Lenovo\Energy Management\Energy Management.exe"),
            Some((r"C:\Program Files (x86)\Lenovo\Energy Management\Energy Management.exe".into(), String::new()))
        );
        assert_eq!(
            split_exe_command(r"C:\my.exe.dir\app.exe /bg"),
            Some((r"C:\my.exe.dir\app.exe".into(), "/bg".into()))
        );
        assert_eq!(
            split_exe_command(r#""C:\Program Files\App\app.exe" --flag="a b""#),
            Some((r"C:\Program Files\App\app.exe".into(), r#"--flag="a b""#.into()))
        );
        assert_eq!(split_exe_command("launcher --run helper.exe"), None);
        assert_eq!(split_exe_command(r#""C:\Users\u\Startup\FxSound.lnk""#), None);
        assert!(expand_env(r"%NO_SUCH_VAR_12345%foo%windir%").starts_with("%NO_SUCH_VAR_12345%foo"));
    }
    #[test]
    fn night_light_entry_only_when_on() {
        let utf16 = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).chain([0, 0]).collect::<Vec<u8>>();
        let run = vec![("Steam".to_string(), 1, utf16("x")), ("WinRustNightLight".to_string(), 1, utf16("\"C:\\Program Files\\rust-settings\\rust-settings.exe\" --nightlight"))];
        assert_eq!(night_light_cmd(&run, &[]), Some((r"C:\Program Files\rust-settings\rust-settings.exe".to_string(), "--nightlight".to_string())));
        let host = vec![("WinRustNightLight".to_string(), 1, utf16(r#"cmd /c mkdir "%TEMP%\wr-ran""#))];
        assert_eq!(night_light_cmd(&host, &[]), None, "hosts must wait for normal replay");
        let off = vec![("WinRustNightLight".to_string(), 3, vec![3, 0, 0, 0])];
        assert_eq!(night_light_cmd(&run, &off), None, "turned off in Task Manager");
        let empty = vec![("WinRustNightLight".to_string(), 1, vec![0, 0])];
        assert_eq!(night_light_cmd(&empty, &[]), None, "filter off: the value is empty");
    }

    #[test]
    fn parses_lnk_target_exe_from_link_info() {
        const CLSID: [u8; 16] = [0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46];
        // ANSI LocalBasePath + CommonPathSuffix
        let base = b"C:\\Program Files\\FxSound LLC\\FxSound\0";
        let suffix = b"FxSound.exe\0";
        let mut buf = vec![0u8; 76];
        buf[0..4].copy_from_slice(&76u32.to_le_bytes());
        buf[4..20].copy_from_slice(&CLSID);
        buf[0x14..0x18].copy_from_slice(&0x02u32.to_le_bytes());
        let hdr_size = 0x1Cu32;
        let suffix_off = hdr_size + base.len() as u32;
        let info_size = suffix_off + suffix.len() as u32;
        buf.extend_from_slice(&info_size.to_le_bytes());
        buf.extend_from_slice(&hdr_size.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes()); // VolumeIDAndLocalBasePath
        buf.extend_from_slice(&0u32.to_le_bytes()); // VolumeIDOffset
        buf.extend_from_slice(&hdr_size.to_le_bytes()); // LocalBasePathOffset
        buf.extend_from_slice(&0u32.to_le_bytes()); // CommonNetworkRelativeLinkOffset
        buf.extend_from_slice(&suffix_off.to_le_bytes()); // CommonPathSuffixOffset
        buf.extend_from_slice(base);
        buf.extend_from_slice(suffix);
        assert_eq!(parse_lnk_target(&buf).as_deref(), Some(r"C:\Program Files\FxSound LLC\FxSound\FxSound.exe"));
        buf[0x14] |= 0x20; // HasArguments after LinkInfo
        buf.extend_from_slice(b"\x06\x00--sync");
        assert_eq!(winrust_common::launch::shortcut_arguments(&buf), "--sync");
        let mut bad = buf.clone();
        bad[4] = 0xFF;
        assert_eq!(parse_lnk_target(&bad), None);
        assert_eq!(parse_lnk_target(b"not a lnk"), None);
    }
}
