//! Shared WinRust installation paths and metadata (`%ProgramFiles%\WinRust`, `version.txt`, and HKLM Uninstall metadata).
use crate::tr;
use std::{
    fs,
    path::{Path, PathBuf},
};

mod backup;
mod channel;
mod close;
mod dev_prefs;
mod notify;
pub mod owned;
mod paths;
mod stale;
mod transition;
mod updates;

pub use backup::{
    BackupHealth, BlockedVersion, PreviousBackupInfo, blocked_version_file_in,
    clear_blocked_version_in, is_version_in_list, parse_backup_info, parse_blocked_version,
    parse_revoked_versions, previous_backup_info, previous_backup_info_for,
    previous_backup_info_in, previous_backup_info_raw_in, previous_dir_in, previous_meta_file_in,
    read_blocked_version, read_blocked_version_in, read_revoked_versions, read_revoked_versions_in,
    record_revoked_versions_in, revoked_versions_file_in, update_mode_summary,
    update_mode_summary_for, update_mode_summary_for_channel, write_blocked_version_in,
};

pub use channel::{
    DEV_WAIT_BASELINE_VALUE, DevBuildIdentity, DevCheckState, DevUpdateDecision,
    UPDATE_CHANNEL_VALUE, UpdateChannel, clear_dev_build_in, compare_dev_build,
    dev_build_file_in, dev_downloads_dir, dev_update_state_file, dev_wait_baseline,
    format_dev_build, installed_dev_build, installed_dev_build_in, installed_version_display,
    parse_dev_build, parse_dev_update_state, plugin_build_marker, plugins_build_file_in,
    plugins_refresh_pending, plugins_refresh_pending_for_home, plugins_refresh_pending_in,
    read_dev_update_state, should_offer_stable_after_wait, should_refresh_plugins,
    update_channel, write_dev_build_in, write_dev_update_state, write_dev_update_state_signed,
};
pub use dev_prefs::{
    DEV_AUTO_UPDATE_VALUE, DEV_NOTIFY_ONLY_VALUE, DevProgress, DevWatchAction,
    desktop_dev_downloads_dir, dev_autoupdate_enabled, dev_autoupdate_enabled_for, dev_dl_exe,
    dev_notify_only_enabled, dev_notify_only_enabled_for, dev_progress_file, dev_watch_action,
    evaluate_progress_staleness, extract_embedded_dev_identity_from_bytes,
    extract_embedded_dev_identity_from_exe, new_dev_progress_op_id, parse_dev_progress,
    read_dev_progress, task_enabled_for_channel, unattended_signed_allowed, write_dev_progress,
    write_dev_progress_in, write_dev_progress_owned,
};

pub use notify::{
    DevLaunchPlan, DevNoticeAction, UpdateNotice, filter_stable_release,
    filter_stable_release_for, filter_stable_release_with_revoked, format_notice_uri,
    format_updater_args, is_target_already_installed, parse_dev_uri, parse_notify_id,
    resolve_dev_action, stable_release_offered, stable_release_offered_with_revoked,
};
pub use paths::{component_exe_paths, update_target_for_backup};
pub use stale::{
    CompState, component_statuses, is_running_stale, matches_exe_or_old,
    read_last_install_log_autoupdate, restart_all_stale_components, restart_stale_component,
    restart_stale_topbar, restart_stale_topbar_if, running_exe_snapshot, stale_components,
};
pub use transition::{
    PendingStable, PendingStableKind, clear_pending_stable_in, clear_wait_baseline_reg,
    expected_marker_for_home, map_wait_baseline_delete, parse_pending_stable,
    pending_stable_file_in, persist_stable_channel_reg, read_pending_stable_entry_in,
    read_pending_stable_in, record_own_release_in, retry_installed_apply_in, run_stage2_with_dev_backup_in,
    write_pending_stable_entry_in, write_pending_stable_in, write_plugin_markers_in,
};
pub use transition::write_atomic;
pub use updates::{
    LatestStableCheck, RELEASE_BASE, RELEASES_FIT_CPU, ReleasePolicy, check_latest_unelevated,
    check_latest_unelevated_info, evaluate_unelevated_offer, friendly_update_error,
    is_fullscreen_or_busy, is_up_to_date, latest_stable_version, no_release_for_cpu,
    parse_apply_uri, parse_manifest_version, parse_release_policy, parse_ver,
    stable_installer_asset, stable_installer_asset_for, stable_manifest_names,
    stable_manifest_names_for, up_to_date,
};

/// The "Installed apps" entry in HKLM: WinRust can be removed from Windows Settings even when the downloaded exe is gone (#178).
pub const ARP_KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\WinRust";

/// `%ProgramFiles%\WinRust`, where the installed `WinRust.exe` and its update markers live.
pub fn home() -> PathBuf {
    PathBuf::from(crate::launch::program_files_dir()).join("WinRust")
}

/// `%ProgramFiles%\WinRust\WinRust.exe`.
pub fn self_exe() -> PathBuf {
    home().join("WinRust.exe")
}

/// `%ProgramFiles%\WinRust\WinRust Updater.exe`: installed only when `rust-settings` is not installed.
pub fn updater_exe() -> PathBuf {
    home().join("WinRust Updater.exe")
}

/// `%ProgramFiles%\rust-settings\rust-settings.exe`.
pub fn settings_exe() -> PathBuf {
    PathBuf::from(crate::launch::program_files_dir())
        .join("rust-settings")
        .join("rust-settings.exe")
}

/// True when WinRust Settings is installed (in which case Settings handles updates and standalone Updater is removed).
pub fn settings_installed() -> bool {
    settings_exe().is_file()
}

/// `%ProgramFiles%\WinRust\version.txt`.
pub fn version_file() -> PathBuf {
    home().join("version.txt")
}

fn installed_version_in(home_dir: &Path, arp_display_version: Option<&str>) -> Option<String> {
    let ver_txt = fs::read_to_string(home_dir.join("version.txt")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let plug_txt = fs::read_to_string(home_dir.join("plugins.txt")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    // If WinRust.exe updated but an interrupted run left plugins on an older version, report the older plugin version
    // so the updater still offers to finish applying the release.
    if let (Some(v), Some(p)) = (&ver_txt, &plug_txt)
        && let (Some(vv), Some(pv)) = (parse_ver(v), parse_ver(p))
            && pv < vv {
                return Some(p.clone());
            }
    if let Some(v) = ver_txt {
        return Some(v);
    }
    let v = arp_display_version?.trim();
    if v.is_empty() {
        return None;
    }
    Some(if v.starts_with('v') { v.to_string() } else { format!("v{v}") })
}

/// The installed WinRust version: `version.txt` first, falling back to the HKLM Uninstall `DisplayVersion` value.
pub fn installed_version() -> Option<String> {
    let arp = crate::reg::get_text(ARP_KEY, "DisplayVersion");
    installed_version_in(&home(), arp.as_deref())
}

/// Whether official GitHub releases ship native binaries for `arch` (`std::env::consts::ARCH`).
pub const fn releases_fit_arch(arch: &str) -> bool {
    updates::stable_manifest_names_for(arch).is_some()
}

/// Whether automatic updates are enabled given CPU release support and the `AutoUpdate` registry DWORD.
/// Official releases ship x64 and ARM64 binaries, so other architectures keep automatic updates off.
pub const fn autoupdate_enabled_for(releases_fit_cpu: bool, reg_value: Option<u32>) -> bool {
    releases_fit_cpu && !matches!(reg_value, Some(0))
}

/// Whether automatic updates are enabled (`HKLM\...\Uninstall\WinRust\AutoUpdate != 0`) and official releases match this CPU.
pub fn autoupdate_enabled() -> bool {
    autoupdate_enabled_for(RELEASES_FIT_CPU, crate::reg::get_dword(ARP_KEY, "AutoUpdate"))
}

/// Whether the background watcher should notify (ask before installing) instead of silently installing Stable updates.
/// Defaults to `true` (`None` or any non-zero value) so Stable updates never silently replace binaries unless the user
/// explicitly opts into silent auto-install (`AutoUpdateNotifyOnly = 0`).
pub const fn notify_only_enabled_for(reg_value: Option<u32>) -> bool {
    !matches!(reg_value, Some(0))
}

/// Whether the background watcher should notify (ask before installing) instead of silently installing Stable updates.
pub fn notify_only_enabled() -> bool {
    notify_only_enabled_for(crate::reg::get_dword(ARP_KEY, "AutoUpdateNotifyOnly"))
}

/// `%ProgramData%\WinRust\update-state.txt` (world-readable status written by `WinRust.exe autoupdate`).
pub fn update_state_file() -> PathBuf {
    PathBuf::from(crate::launch::program_data_dir())
        .join("WinRust")
        .join("update-state.txt")
}

/// Parses `update-state.txt`, discarding any `latest=` value that is not a valid version token.
pub fn parse_update_state(text: &str) -> (Option<u64>, Option<String>, String) {
    let (mut checked, mut latest, mut note) = (None, None, String::new());
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("checked=") {
            checked = v.trim().parse::<u64>().ok();
        } else if let Some(v) = line.strip_prefix("latest=") {
            let v = v.trim();
            latest = parse_ver(v).map(|_| v.to_string());
        } else if let Some(v) = line.strip_prefix("note=") {
            note = v.trim().to_string();
        }
    }
    (checked, latest, note)
}

/// Last recorded updater check state: `(last_check_unix_secs, latest_version_or_empty, last_result_note)`.
pub fn read_update_state() -> (Option<u64>, Option<String>, String) {
    let Ok(text) = fs::read_to_string(update_state_file()) else {
        return (None, None, String::new());
    };
    parse_update_state(&text)
}

/// Writes the last updater check state under `%ProgramData%\WinRust\update-state.txt`.
/// Best-effort: standard users may not have write access to a SYSTEM-created folder, in which case callers keep state in memory.
pub fn write_update_state(checked_secs: u64, latest: Option<&str>, note: &str) -> std::io::Result<()> {
    let path = update_state_file();
    let clean_latest = latest.filter(|v| parse_ver(v).is_some()).unwrap_or("");
    let clean_note = note.replace(['\r', '\n'], " ");
    let body = format!("checked={checked_secs}\nlatest={clean_latest}\nnote={clean_note}\n");
    write_atomic(&path, &body)
}

/// Localized display label for a component id (`topbar`, `rust-explorer`, ...).
pub fn component_label(id: &str) -> &'static str {
    match id {
        "topbar" => tr!("common_lib.taskbar_topbar"),
        "rust-explorer" => tr!("common_lib.explorer_replacement"),
        "rust-explorer-app" => tr!("common_lib.file_manager"),
        "winrust-shot" => tr!("common_lib.screenshot"),
        "rust-search" => tr!("common_lib.file_search"),
        "rtaskmgr-win32" => tr!("common_lib.task_manager_2"),
        "rust-settings" => tr!("common_lib.settings"),
        "rust-shortcuts" => tr!("common_lib.shortcuts"),
        "mod-store" => tr!("common_lib.mod_store"),
        "photoview" => tr!("common_lib.photo_viewer"),
        "wiztree" => tr!("common_lib.disk_analysis"),
        "wintools" => tr!("common_lib.notepad_calculator_co"),
        "debloat" => tr!("common_lib.debloat"),
        "purge" => tr!("common_lib.purge"),
        _ => "WinRust",
    }
}

/// Returns `(id, localized label)` for every WinRust component currently installed under `pf` (`%ProgramFiles%`).
/// Paths must match `src/install/*.rs` (`bar_dir`, `rx_dir`, `files_dir`/`FILES_EXE`, `prog_dir`, `tm_dir`,
/// `st_dir`, `ks_dir`, `pv_dir`, `wz_dir`, `wt_dir`, `db_dir`, `pu_dir`).
pub fn installed_components_in(pf: &Path) -> Vec<(&'static str, &'static str)> {
    let checks: &[(&str, &str)] = &[
        ("topbar", r"topbar\topbar.exe"),
        ("rust-explorer", r"rust-explorer\rust-explorer.exe"),
        ("rust-explorer-app", r"winrust-files\rs-files.exe"),
        ("winrust-shot", r"winrust-shot\rs-shot.exe"),
        ("rust-search", r"rs-search\rs.exe"),
        ("rtaskmgr-win32", r"rtaskmgr\rtaskmgr-win32.exe"),
        ("rust-settings", r"rust-settings\rust-settings.exe"),
        ("rust-shortcuts", r"rust-shortcuts\rust-shortcuts.exe"),
        ("mod-store", r"mod-store\mod-store.exe"),
        ("photoview", r"photoview\photoview.exe"),
        ("wiztree", r"winrust-disk\wiztree.exe"),
        ("wintools", r"wintools\wintools.exe"),
        ("debloat", r"debloat\debloat.exe"),
        ("purge", r"purge\purge.exe"),
    ];
    checks
        .iter()
        .filter(|(_, rel)| pf.join(rel).is_file())
        .map(|(id, _)| (*id, component_label(id)))
        .collect()
}

/// Returns `(id, label)` for every WinRust component currently installed under `%ProgramFiles%`.
pub fn installed_components() -> Vec<(&'static str, &'static str)> {
    let pf = PathBuf::from(crate::launch::program_files_dir());
    installed_components_in(&pf)
}

/// `Some(enabled)` when `WinRust.exe` is installed under `%ProgramFiles%\WinRust`, or `None` when not installed.
pub fn autoupdate_state() -> Option<bool> {
    self_exe().is_file().then(autoupdate_enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_version_prefers_marker_and_prefixes_arp_fallback() {
        let dir = std::env::temp_dir().join(format!("winrust-install-meta-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        assert_eq!(installed_version_in(&dir, None), None);
        assert_eq!(installed_version_in(&dir, Some("  ")), None);
        assert_eq!(installed_version_in(&dir, Some("0.8.7")).as_deref(), Some("v0.8.7"));
        assert_eq!(installed_version_in(&dir, Some("v0.8.7")).as_deref(), Some("v0.8.7"));

        fs::write(dir.join("version.txt"), " v0.8.8\r\n").unwrap();
        assert_eq!(installed_version_in(&dir, Some("0.8.7")).as_deref(), Some("v0.8.8"));

        // Interrupted update where WinRust.exe reached v0.8.8 while plugins.txt stayed on v0.8.7
        fs::write(dir.join("plugins.txt"), "v0.8.7\r\n").unwrap();
        assert_eq!(installed_version_in(&dir, Some("0.8.8")).as_deref(), Some("v0.8.7"));
        fs::write(dir.join("plugins.txt"), "v0.8.8\r\n").unwrap();
        assert_eq!(installed_version_in(&dir, Some("0.8.8")).as_deref(), Some("v0.8.8"));
        let _ = fs::remove_file(dir.join("plugins.txt"));

        fs::write(dir.join("version.txt"), "   \n").unwrap();
        assert_eq!(installed_version_in(&dir, Some("0.8.7")).as_deref(), Some("v0.8.7"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn installed_components_matches_real_program_files_layout() {
        let dir = std::env::temp_dir().join(format!("winrust-components-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for rel in [
            r"rs-search\rs.exe",
            r"rtaskmgr\rtaskmgr-win32.exe",
            r"winrust-disk\wiztree.exe",
            r"winrust-files\rs-files.exe",
            r"winrust-shot\rs-shot.exe",
            r"wintools\wintools.exe",
            r"debloat\debloat.exe",
        ] {
            let p = dir.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, b"").unwrap();
        }
        let ids: Vec<&str> = installed_components_in(&dir).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, vec!["rust-explorer-app", "winrust-shot", "rust-search", "rtaskmgr-win32", "wiztree", "wintools", "debloat"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn friendly_update_errors_map_rate_limit_and_network_cases() {
        assert!(friendly_update_error("GitHub HTTP 429 Too Many Requests").contains("GitHub"));
        assert!(friendly_update_error("GitHub HTTP 429 Too Many Requests").contains("лимит"));
        assert!(friendly_update_error("curl: (22) The requested URL returned error: 403").contains("лимит"));
        assert!(friendly_update_error("curl: (6) Could not resolve host: github.com").contains("интернет"));
        assert!(friendly_update_error("curl: (28) Operation timed out").contains("ожидания"));
        assert!(friendly_update_error("curl: (7) Failed to connect").contains("подключиться"));
        assert!(friendly_update_error("HTTP 503 Service Unavailable").contains("недоступны"));
    }

    #[test]
    fn an_up_to_date_note_is_known_in_any_language() {
        assert!(is_up_to_date(&up_to_date("v0.8.9")));
        for n in ["Up to date", "v0.8.9: up to date", "v0.8.9 : à jour", "v0.8.9：已是最新", "v0.8.9: всё актуально; v0.8.9: всё актуально", "v0.8.9: محدّث", "v0.8.9: aktualne"] {
            assert!(is_up_to_date(n), "{n}");
        }
        for n in ["", "v0.8.9: обновлено topbar.exe", "v0.8.9: up to date; topbar.exe: hash does not match the manifest", "Update available: v0.9.0", "ERROR up to date"] {
            assert!(!is_up_to_date(n), "{n}");
        }
    }

    #[test]
    fn parse_manifest_version_reads_supported_formats() {
        assert_eq!(parse_manifest_version("winrust-manifest 1\nversion v0.8.7\nabc file.exe\n").as_deref(), Some("v0.8.7"));
        assert_eq!(parse_manifest_version("v0.8.7\nabc file.exe\n").as_deref(), Some("v0.8.7"));
        assert_eq!(parse_manifest_version("version=0.8.8\n").as_deref(), Some("v0.8.8"));
        assert_eq!(parse_manifest_version("version v0.9.0\n").as_deref(), Some("v0.9.0"));
        assert_eq!(parse_manifest_version("<html>rate limit</html>"), None);
    }

    #[test]
    fn running_stale_detects_old_image_and_older_start_time() {
        assert!(is_running_stale(r"c:\program files\topbar\topbar.exe.old", r"c:\program files\topbar\topbar.exe", None, None));
        assert!(is_running_stale(r"c:\program files\topbar\topbar.exe.old123", r"c:\program files\topbar\topbar.exe", None, None));
        assert!(is_running_stale(r"c:\program files\topbar\topbar.exe", r"c:\program files\topbar\topbar.exe", Some(100), Some(20_000_000)));
        assert!(!is_running_stale(r"c:\program files\topbar\topbar.exe", r"c:\program files\topbar\topbar.exe", Some(20_000_000), Some(100)));
        assert!(!is_running_stale(r"c:\other\topbar.exe", r"c:\program files\topbar\topbar.exe", Some(100), Some(20_000_000)));
    }

    #[test]
    fn apply_uri_accepts_only_valid_versions() {
        assert_eq!(parse_apply_uri("winrust-update://apply/v0.8.8").as_deref(), Some("v0.8.8"));
        assert_eq!(parse_apply_uri("\"winrust-update://apply/0.8.9/\"").as_deref(), Some("v0.8.9"));
        assert_eq!(parse_apply_uri("WINRUST-UPDATE://apply/V1.0.0").as_deref(), Some("v1.0.0"));
        assert_eq!(parse_apply_uri("winrust-update://apply/../../calc"), None);
        assert_eq!(parse_apply_uri("winrust-update://apply/ v0.8.8"), None);
        assert_eq!(parse_apply_uri("winrust-update://apply/+0.8.8"), None);
        assert_eq!(parse_apply_uri("winrust-update://apply/v0.8.8 --lang=en"), None);
        assert_eq!(parse_apply_uri("winrust-update://other/v0.8.8"), None);
        assert_eq!(parse_apply_uri("ms-settings:winrust"), None);
    }

    #[test]
    fn parse_ver_accepts_only_strict_numeric_versions() {
        assert_eq!(parse_ver("v0.8.9"), Some(vec![0, 8, 9]));
        assert_eq!(parse_ver("V1.2.3"), Some(vec![1, 2, 3]));
        assert_eq!(parse_ver("0.9.0"), Some(vec![0, 9, 0]));
        assert_eq!(parse_ver("1.2.3.4"), Some(vec![1, 2, 3, 4]));

        for bad in [
            "",
            "v",
            "V",
            "vv0.8.9",
            " v0.8.9",
            "v0.8.9 ",
            "v0.8.9\t",
            "v0.8.9\n",
            "v0.8.9\r",
            "v0.8.9\0",
            "v9.9.9 --lang=en",
            "--lang=en",
            "\"v0.8.9\"",
            "'v0.8.9'",
            "+0.8.9",
            "v+0.8.9",
            "0.+8.9",
            "-0.8.9",
            "0..9",
            ".0.9",
            "0.9.",
            "v0.8.9-rc1",
            "v0.8.9;calc",
            "../../calc",
            "v999999999999999999999999.0.0",
        ] {
            assert_eq!(parse_ver(bad), None, "expected None for {bad:?}");
        }
    }

    #[test]
    fn parse_update_state_validates_latest_version() {
        assert_eq!(
            parse_update_state("checked=1700000000\nlatest=v0.8.9\nnote=Update available: v0.8.9\n"),
            (Some(1700000000), Some("v0.8.9".into()), "Update available: v0.8.9".into())
        );
        assert_eq!(
            parse_update_state("checked=42\nlatest=  0.9.0 \r\nnote=Up to date\r\n"),
            (Some(42), Some("0.9.0".into()), "Up to date".into())
        );

        for bad in [
            "",
            "v9.9.9 --lang=en",
            "--lang=en",
            "\"v0.9.0\"",
            "v0.9.0\0--yes",
            "v0.9.0\t--lang=en",
            "+0.9.0",
            "arbitrary text",
            "v0.9.0-beta",
        ] {
            let body = format!("checked=123\nlatest={bad}\nnote=Update available: {bad}\n");
            let (checked, latest, note) = parse_update_state(&body);
            assert_eq!(checked, Some(123));
            assert_eq!(latest, None, "expected invalid latest={bad:?} to be rejected");
            assert_eq!(note, format!("Update available: {bad}").trim());
        }

        // A later invalid latest= line clears an earlier valid one.
        let (_, latest, _) = parse_update_state("latest=v0.9.0\nlatest=v9.9.9 --lang=en\n");
        assert_eq!(latest, None);
    }

    #[test]
    fn autoupdate_policy_supports_x64_and_arm64_and_disables_other_arches() {
        assert!(releases_fit_arch("x86_64"));
        assert!(releases_fit_arch("aarch64"));
        assert!(!releases_fit_arch("x86"));
        assert_eq!(stable_manifest_names_for("x86_64"), Some(("manifest.txt", "manifest.sig")));
        assert_eq!(stable_manifest_names_for("aarch64"), Some(("manifest-arm64.txt", "manifest-arm64.sig")));
        assert_eq!(stable_manifest_names_for("x86"), None);
        assert_eq!(stable_installer_asset_for("x86_64"), Some("WinRust.exe"));
        assert_eq!(stable_installer_asset_for("aarch64"), Some("WinRust-arm64.exe"));
        assert_eq!(stable_installer_asset_for("x86"), None);
        // Supported arch: enabled by default (missing or non-zero), disabled only when registry is 0.
        assert!(autoupdate_enabled_for(true, None));
        assert!(autoupdate_enabled_for(true, Some(1)));
        assert!(!autoupdate_enabled_for(true, Some(0)));
        // Unsupported arch: always disabled regardless of registry state.
        assert!(!autoupdate_enabled_for(false, None));
        assert!(!autoupdate_enabled_for(false, Some(1)));
        assert!(!autoupdate_enabled_for(false, Some(0)));
        // Stable notify-only defaults to ON unless explicitly opted out via 0 (#4796).
        assert!(notify_only_enabled_for(None));
        assert!(notify_only_enabled_for(Some(1)));
        assert!(notify_only_enabled_for(Some(2)));
        assert!(!notify_only_enabled_for(Some(0)));
    }
}
