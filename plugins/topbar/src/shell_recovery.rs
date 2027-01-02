//! Recovers Windows Explorer on sign-in when `rs-shell.exe` was removed or quarantined (#4996).

use std::path::{Path, PathBuf};

const RS_SHELL_KEY: &str = r"HKCU\Software\rs-shell";
const RS_SHELL_EXE: &str = "rs-shell.exe";

#[derive(Debug, PartialEq, Eq)]
struct RecoveryAction {
    clear_replace_explorer: bool,
    clear_winlogon_shell: bool,
    start_explorer: bool,
}

/// Extracts the `rs-shell.exe` path when `HKCU\...\Winlogon\Shell` points to it, ignoring unrelated shells.
fn parse_rs_shell_path(val: &str) -> Option<PathBuf> {
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return None;
    }
    let exe = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next()?
    } else {
        let lower = trimmed.to_ascii_lowercase();
        let idx = lower.find(RS_SHELL_EXE)?;
        if lower[..idx].contains(".exe") {
            return None;
        }
        let end = idx + RS_SHELL_EXE.len();
        let at_boundary = idx == 0 || matches!(trimmed.as_bytes()[idx - 1], b'\\' | b'/');
        let at_end = end == trimmed.len() || trimmed.as_bytes()[end].is_ascii_whitespace();
        if !at_boundary || !at_end {
            return None;
        }
        &trimmed[..end]
    };
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    name.eq_ignore_ascii_case(RS_SHELL_EXE).then(|| PathBuf::from(exe))
}

/// Pure decision rule for missing `rs-shell.exe` recovery at sign-in.
fn plan_recovery(
    replace_explorer: bool,
    native_desktop: bool,
    winlogon_is_rs_shell: bool,
    rs_shell_running: bool,
    rs_shell_on_disk: bool,
    explorer_ready: bool,
) -> Option<RecoveryAction> {
    let overlay_active = replace_explorer && !native_desktop;
    if (!overlay_active && !winlogon_is_rs_shell) || rs_shell_running || rs_shell_on_disk {
        return None;
    }
    Some(RecoveryAction {
        clear_replace_explorer: replace_explorer,
        clear_winlogon_shell: winlogon_is_rs_shell,
        start_explorer: !explorer_ready,
    })
}

fn is_full_path(p: &Path) -> bool {
    let s = p.to_string_lossy();
    let b = s.as_bytes();
    p.is_absolute()
        || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/'))
        || s.starts_with(r"\\")
}

fn candidate_paths(
    program_files: &Path,
    local_app_data: Option<&Path>,
    current_exe_dir: Option<&Path>,
    winlogon_rs_shell: Option<&Path>,
) -> Vec<PathBuf> {
    let mut paths = vec![
        program_files.join(r"rust-explorer\rs-shell.exe"),
        program_files.join(r"topbar\rs-shell.exe"),
    ];
    if let Some(local) = local_app_data {
        paths.push(local.join(r"plugin-launcher\bin\rs-shell.exe"));
    }
    if let Some(dir) = current_exe_dir {
        paths.push(dir.join(RS_SHELL_EXE));
    }
    if let Some(shell_path) = winlogon_rs_shell
        && is_full_path(shell_path)
    {
        paths.push(shell_path.to_path_buf());
    }
    paths
}

fn show_warning() {
    let text = tr!("topbar.rs_shell_missing_recovery");
    std::thread::spawn(move || unsafe {
        use std::ptr::null_mut;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW,
        };
        MessageBoxW(
            null_mut(),
            crate::wide(text).as_ptr(),
            crate::wide("WinRust").as_ptr(),
            MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND,
        );
    });
}

/// Checks once on startup whether Explorer replacement expects `rs-shell.exe` while it is missing,
/// and falls back to Windows Explorer with a one-time notice.
pub(crate) fn recover_if_missing() {
    let replace_explorer = winrust_common::reg::get_dword(RS_SHELL_KEY, "ReplaceExplorer") == Some(1);
    let native_desktop = winrust_common::reg::get_dword(RS_SHELL_KEY, "NativeDesktop") == Some(1);
    let winlogon_shell = winrust_common::reg::get_text(winrust_common::proc::HKCU_WINLOGON, "Shell");
    let winlogon_rs_shell = winlogon_shell.as_deref().and_then(parse_rs_shell_path);

    if (!replace_explorer || native_desktop) && winlogon_rs_shell.is_none() {
        return;
    }

    let rs_shell_running = !winrust_common::proc::pids(RS_SHELL_EXE).is_empty();
    let pf = PathBuf::from(winrust_common::launch::program_files_dir());
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    let rs_shell_on_disk = candidate_paths(
        &pf,
        local.as_deref(),
        exe_dir.as_deref(),
        winlogon_rs_shell.as_deref(),
    )
    .iter()
    .any(|p| p.is_file());
    let explorer_ready = winrust_common::settings::explorer_ready();

    let Some(action) = plan_recovery(
        replace_explorer,
        native_desktop,
        winlogon_rs_shell.is_some(),
        rs_shell_running,
        rs_shell_on_disk,
        explorer_ready,
    ) else {
        return;
    };

    if action.clear_replace_explorer {
        let _ = winrust_common::reg::set_dword(RS_SHELL_KEY, "ReplaceExplorer", 0);
    }
    if action.clear_winlogon_shell {
        let _ = winrust_common::reg::delete_value(winrust_common::proc::HKCU_WINLOGON, "Shell");
    }
    if action.start_explorer {
        let _ = winrust_common::proc::start_shell_explorer();
    }
    show_warning();
}

#[cfg(test)]
mod tests {
    use super::{RecoveryAction, candidate_paths, parse_rs_shell_path, plan_recovery};
    use std::path::{Path, PathBuf};

    #[test]
    fn parses_only_rs_shell_winlogon_values() {
        assert_eq!(
            parse_rs_shell_path(r"C:\Program Files\rust-explorer\rs-shell.exe"),
            Some(PathBuf::from(r"C:\Program Files\rust-explorer\rs-shell.exe"))
        );
        assert_eq!(
            parse_rs_shell_path(r#""C:\Program Files\rust-explorer\RS-SHELL.EXE" --flag"#),
            Some(PathBuf::from(r"C:\Program Files\rust-explorer\RS-SHELL.EXE"))
        );
        assert_eq!(parse_rs_shell_path("rs-shell.exe"), Some(PathBuf::from("rs-shell.exe")));
        for other in [
            "",
            "   ",
            "explorer.exe",
            r"C:\Windows\explorer.exe",
            r"C:\Custom\CairoDesktop.exe",
            r"C:\Custom\my-rs-shell.exe",
            r"C:\Custom\other.exe C:\Program Files\rust-explorer\rs-shell.exe",
            r#""C:\Custom\other.exe" rs-shell.exe"#,
        ] {
            assert_eq!(parse_rs_shell_path(other), None, "{other}");
        }
    }

    #[test]
    fn skips_recovery_when_not_needed() {
        assert_eq!(plan_recovery(false, false, false, false, false, false), None);
        assert_eq!(plan_recovery(true, true, false, false, false, false), None);
        assert_eq!(plan_recovery(true, false, false, true, false, false), None);
        assert_eq!(plan_recovery(true, false, false, false, true, false), None);
    }

    #[test]
    fn recovers_overlay_mode_when_rs_shell_is_missing() {
        assert_eq!(
            plan_recovery(true, false, false, false, false, false),
            Some(RecoveryAction {
                clear_replace_explorer: true,
                clear_winlogon_shell: false,
                start_explorer: true,
            })
        );
        assert_eq!(
            plan_recovery(true, false, false, false, false, true),
            Some(RecoveryAction {
                clear_replace_explorer: true,
                clear_winlogon_shell: false,
                start_explorer: false,
            })
        );
    }

    #[test]
    fn recovers_direct_shell_mode_even_with_native_desktop_or_replace_off() {
        assert_eq!(
            plan_recovery(false, false, true, false, false, false),
            Some(RecoveryAction {
                clear_replace_explorer: false,
                clear_winlogon_shell: true,
                start_explorer: true,
            })
        );
        assert_eq!(
            plan_recovery(true, true, true, false, false, false),
            Some(RecoveryAction {
                clear_replace_explorer: true,
                clear_winlogon_shell: true,
                start_explorer: true,
            })
        );
    }

    #[test]
    fn collects_expected_candidate_paths() {
        let paths = candidate_paths(
            Path::new(r"C:\Program Files"),
            Some(Path::new(r"C:\Users\me\AppData\Local")),
            Some(Path::new(r"C:\Dev\bin")),
            Some(Path::new(r"D:\Custom\rs-shell.exe")),
        );
        assert_eq!(
            paths,
            vec![
                PathBuf::from(r"C:\Program Files").join(r"rust-explorer\rs-shell.exe"),
                PathBuf::from(r"C:\Program Files").join(r"topbar\rs-shell.exe"),
                PathBuf::from(r"C:\Users\me\AppData\Local").join(r"plugin-launcher\bin\rs-shell.exe"),
                PathBuf::from(r"C:\Dev\bin").join("rs-shell.exe"),
                PathBuf::from(r"D:\Custom\rs-shell.exe"),
            ]
        );
        let with_relative = candidate_paths(
            Path::new(r"C:\Program Files"),
            None,
            None,
            Some(Path::new("rs-shell.exe")),
        );
        assert_eq!(with_relative.len(), 2);
    }
}
