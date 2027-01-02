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

/// Runs `WinRust.exe autoupdate restore-previous` silently elevated and reports completion inside Settings.
pub(crate) fn run_winrust_restore_previous(target_ver: String) {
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
            prog_label: Some(msg.clone()),
            prog_pct: 35,
            latest: None,
            note: msg,
        });
    }
    ping();

    std::thread::spawn(move || {
        let self_exe = winrust_common::install::self_exe();
        let upd_exe = winrust_common::install::updater_exe();
        let primary = if self_exe.is_file() { self_exe } else { upd_exe };
        let code = run_elevated_hidden(&primary, "autoupdate restore-previous");
        let restored = winrust_common::install::installed_version().as_deref() == Some(target_ver.as_str())
            && winrust_common::install::previous_backup_info().is_none();
        let (_, _, disk_note) = winrust_common::install::read_update_state();
        let next = match code {
            Err(ElevatedErr::Canceled) => WrCheck {
                busy: false,
                is_error: true,
                prog_label: None,
                prog_pct: 0,
                latest: None,
                note: tr!("rust_settings.update_canceled").into(),
            },
            Ok(0) if restored => WrCheck {
                busy: false,
                is_error: false,
                prog_label: None,
                prog_pct: 100,
                latest: None,
                note: trf!("rust_settings.previous_version_restored", v = target_ver),
            },
            _ => WrCheck {
                busy: false,
                is_error: true,
                prog_label: None,
                prog_pct: 0,
                latest: None,
                note: if !disk_note.is_empty() && !winrust_common::install::is_up_to_date(&disk_note) {
                    winrust_common::install::friendly_update_error(&disk_note)
                } else {
                    tr!("rust_settings.could_not_restore_previous").into()
                },
            },
        };
        *WR_CHECK.lock().unwrap() = Some(next);
        ping();
    });
}
