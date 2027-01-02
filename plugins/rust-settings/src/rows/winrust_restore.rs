//! Safe previous-version restore row and elevated runner for the WinRust Updates page in Settings.

use super::*;
use super::winrust_apply::{ElevatedErr, run_elevated_hidden};
use super::winrust_updates::{WR_CHECK, WrCheck};

/// Row offering to restore the saved previous WinRust version when a valid backup snapshot exists.
pub(super) fn restore_previous_row() -> Option<Row> {
    let info = winrust_common::install::previous_backup_info()?;
    Some(Row::Item(
        trf!("rust_settings.restore_previous_version", v = info.from_version),
        tr!("rust_settings.needs_administrator_rights").into(),
        Cmd::WinRustRestorePrevious(info.from_version),
    ))
}

fn restore_succeeded(version_txt: Option<&str>, target_ver: &str, backup_gone: bool) -> bool {
    backup_gone
        && version_txt
            .and_then(winrust_common::install::parse_ver)
            .zip(winrust_common::install::parse_ver(target_ver))
            .is_some_and(|(cur, tgt)| cur == tgt)
}

fn restore_error_note(started_at: u64, disk_ts: Option<u64>, disk_note: &str) -> String {
    let fresh = disk_ts.is_some_and(|ts| ts >= started_at)
        && !disk_note.is_empty()
        && !winrust_common::install::is_up_to_date(disk_note)
        && !disk_note.starts_with("Update available:");
    if fresh {
        winrust_common::install::friendly_update_error(disk_note)
    } else {
        tr!("rust_settings.could_not_restore_previous").into()
    }
}

/// Runs `WinRust.exe autoupdate restore-previous` silently elevated and reports completion inside Settings.
pub(crate) fn run_winrust_restore_previous(target_ver: String) {
    if super::winrust_channel_io::channel_op_busy() {
        return;
    }
    if winrust_common::install::parse_ver(&target_ver).is_none() {
        return;
    }
    let Some(info) = winrust_common::install::previous_backup_info() else {
        return;
    };
    if info.from_version != target_ver {
        return;
    }
    {
        let mut g = WR_CHECK.lock().unwrap();
        if g.as_ref().is_some_and(|c| c.busy) {
            return;
        }
        let msg = trf!("rust_settings.restoring_previous_version", v = target_ver);
        *g = Some(WrCheck {
            busy: true,
            is_error: false,
            replaces_revoked: false,
            prog_label: Some(msg.clone()),
            prog_pct: 35,
            latest: None,
            note: msg,
        });
    }
    ping();

    std::thread::spawn(move || {
        let started_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let self_exe = winrust_common::install::self_exe();
        let upd_exe = winrust_common::install::updater_exe();
        let primary = if self_exe.is_file() { self_exe } else { upd_exe };
        let code = run_elevated_hidden(&primary, "autoupdate restore-previous");
        // Check version.txt directly (not installed_version()) so a restored snapshot whose from_plugins < from_version
        // still reports success cleanly once version.txt matches target_ver and previous/ is retired.
        let version_txt = std::fs::read_to_string(winrust_common::install::version_file())
            .ok()
            .map(|s| s.trim().to_string());
        let restored = restore_succeeded(
            version_txt.as_deref(),
            &target_ver,
            winrust_common::install::previous_backup_info_raw_in(&winrust_common::install::home()).is_none(),
        );
        let (disk_ts, _, disk_note) = winrust_common::install::read_update_state();
        let next = match code {
            Err(ElevatedErr::Canceled) => WrCheck {
                busy: false,
                is_error: true,
                replaces_revoked: false,
                prog_label: None,
                prog_pct: 0,
                latest: None,
                note: tr!("rust_settings.update_canceled").into(),
            },
            Ok(0) if restored => WrCheck {
                busy: false,
                is_error: false,
                replaces_revoked: false,
                prog_label: None,
                prog_pct: 100,
                latest: None,
                note: trf!("rust_settings.previous_version_restored", v = target_ver),
            },
            _ => WrCheck {
                busy: false,
                is_error: true,
                replaces_revoked: false,
                prog_label: None,
                prog_pct: 0,
                latest: None,
                note: restore_error_note(started_at, disk_ts, &disk_note),
            },
        };
        *WR_CHECK.lock().unwrap() = Some(next);
        ping();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_succeeded_checks_version_marker_and_retired_backup() {
        assert!(restore_succeeded(Some("v0.9.1"), "v0.9.1", true));
        assert!(restore_succeeded(Some("0.9.1"), "v0.9.1", true));
        assert!(!restore_succeeded(Some("v0.9.1"), "v0.9.1", false));
        assert!(!restore_succeeded(Some("v0.9.2"), "v0.9.1", true));
        assert!(!restore_succeeded(None, "v0.9.1", true));
    }

    #[test]
    fn restore_error_note_ignores_stale_disk_notes_older_than_started_at() {
        let fallback: String = tr!("rust_settings.could_not_restore_previous").into();
        assert_eq!(restore_error_note(200, Some(150), "old error from yesterday"), fallback);
        assert_eq!(restore_error_note(200, None, "old error"), fallback);
        assert_eq!(restore_error_note(200, Some(200), "Up to date"), fallback);
        assert_eq!(restore_error_note(200, Some(205), "backup integrity mismatch"), "backup integrity mismatch");
    }
}
