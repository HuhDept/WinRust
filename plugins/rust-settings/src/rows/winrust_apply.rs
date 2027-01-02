//! Elevated WinRust update apply, restart, and runner helpers.

use super::*;
use super::winrust_updates::{WR_CHECK, WrCheck, current_wr_state};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ElevatedErr {
    Missing,
    Canceled,
    Blocked,
    Failed,
}

/// Runs `exe` with `args_str` silently elevated (`runas` + `SW_HIDE`), distinguishing user cancel vs antivirus/missing exe.
pub(super) fn run_elevated_hidden(exe: &std::path::Path, args_str: &str) -> Result<u32, ElevatedErr> {
    use windows_sys::Win32::{
        Foundation::GetLastError,
        System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
    };
    if !exe.is_file() {
        return Err(ElevatedErr::Missing);
    }
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let args = wide(args_str);
    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = SEE_MASK_NOCLOSEPROCESS;
    sei.lpVerb = verb.as_ptr();
    sei.lpFile = file.as_ptr();
    sei.lpParameters = args.as_ptr();
    sei.nShow = SW_HIDE;
    if unsafe { ShellExecuteExW(&mut sei) } == 0 || sei.hProcess.is_null() {
        let err = unsafe { GetLastError() };
        return Err(match err {
            1223 => ElevatedErr::Canceled, // ERROR_CANCELLED
            225 | 226 => ElevatedErr::Blocked, // ERROR_VIRUS_INFECTED | ERROR_VIRUS_DELETED
            2 | 3 => ElevatedErr::Missing, // ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND
            _ => ElevatedErr::Failed,
        });
    }
    let mut code = 1u32;
    unsafe {
        WaitForSingleObject(sei.hProcess, INFINITE);
        let read = GetExitCodeProcess(sei.hProcess, &mut code);
        CloseHandle(sei.hProcess);
        if read != 0 { Ok(code) } else { Err(ElevatedErr::Failed) }
    }
}

fn approved_apply_args(version: &str) -> Option<String> {
    winrust_common::install::parse_ver(version).map(|_| format!("autoupdate approved {version}"))
}

fn apply_reached_target(now_ver: &str, target_ver: &str, replaces_revoked: bool) -> bool {
    winrust_common::install::parse_ver(now_ver.trim())
        .zip(winrust_common::install::parse_ver(target_ver.trim()))
        .is_some_and(|(cur, tgt)| if replaces_revoked { cur == tgt } else { cur >= tgt })
}

/// Applies a detected update silently in-place inside Settings (never opens `WinRust Updater.exe` GUI).
pub(crate) fn run_winrust_apply(version: String) {
    let channel = winrust_common::install::update_channel();
    if channel == winrust_common::install::UpdateChannel::Developer {
        return;
    }
    let before_ver = winrust_common::install::installed_version().unwrap_or_default();
    let replaces_revoked = current_wr_state().replaces_revoked
        || winrust_common::install::is_version_in_list(&before_ver, &winrust_common::install::read_revoked_versions());
    if !replaces_revoked
        && winrust_common::install::filter_stable_release(
            Some(version.clone()),
            Some(&before_ver),
            winrust_common::install::dev_wait_baseline().as_deref(),
            channel,
        ).is_none()
    {
        return;
    }
    let Some(args) = approved_apply_args(&version) else {
        return;
    };
    {
        let mut g = WR_CHECK.lock().unwrap();
        if g.as_ref().is_some_and(|c| c.busy) {
            return;
        }
        *g = Some(WrCheck {
            busy: true,
            is_error: false,
            replaces_revoked,
            prog_label: Some(trf!("rust_settings.updating_winrust_to", version = version)),
            prog_pct: 5,
            latest: Some(version.clone()),
            note: trf!("rust_settings.updating_to", version = version),
        });
    }
    ping();

    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let done_anim = done.clone();
    let v_anim = version.clone();
    std::thread::spawn(move || {
        let mut pct = 5u8;
        while !done_anim.load(std::sync::atomic::Ordering::Relaxed) && pct < 92 {
            std::thread::sleep(std::time::Duration::from_millis(360));
            pct = (pct + 4).min(92);
            let mut g = WR_CHECK.lock().unwrap();
            // Re-check after locking so a completed update cannot be overwritten with busy progress.
            if done_anim.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            if let Some(c) = g.as_mut() {
                c.prog_pct = pct;
                c.prog_label = Some(trf!("rust_settings.updating_winrust_to_2", v_anim = v_anim));
            }
            drop(g);
            ping();
        }
    });

    std::thread::spawn(move || {
        let started_at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let self_exe = winrust_common::install::self_exe();
        let upd_exe = winrust_common::install::updater_exe();
        let primary = if self_exe.is_file() { self_exe.clone() } else { upd_exe.clone() };
        let mut code = run_elevated_hidden(&primary, &args);
        let mut used_legacy = false;
        // Legacy v0.8.6/v0.8.7/v0.8.8 WinRust.exe exits with code 2 on `autoupdate approved`: fall back silently.
        if code == Ok(2) {
            if upd_exe.is_file() && upd_exe != primary {
                code = run_elevated_hidden(&upd_exe, &args);
            } else if self_exe.is_file() {
                used_legacy = true;
                code = run_elevated_hidden(&self_exe, "autoupdate");
                if code == Ok(0) {
                    code = run_elevated_hidden(&self_exe, "autoupdate");
                }
            }
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);

        let now_ver = winrust_common::install::installed_version().unwrap_or_default();
        let reached_target = apply_reached_target(&now_ver, &version, replaces_revoked);
        let (disk_ts, _, disk_note) = winrust_common::install::read_update_state();
        let fresh_disk_err = disk_ts.is_some_and(|ts| ts >= started_at)
            && !disk_note.is_empty()
            && !winrust_common::install::is_up_to_date(&disk_note)
            && !disk_note.starts_with("Update available:");
        let log_note = winrust_common::install::read_last_install_log_autoupdate().unwrap_or_default();
        let err_detail = if fresh_disk_err {
            winrust_common::install::friendly_update_error(&disk_note)
        } else if !log_note.is_empty() && !winrust_common::install::is_up_to_date(&log_note) {
            winrust_common::install::friendly_update_error(&log_note)
        } else if used_legacy && !winrust_common::install::autoupdate_enabled() {
            tr!("rust_settings.enable_auto_update_to_apply_this_update").into()
        } else {
            tr!("rust_settings.update_failed_please_try_again_later").into()
        };

        let next = match code {
            Err(ElevatedErr::Canceled) => WrCheck {
                busy: false,
                is_error: true,
                replaces_revoked,
                prog_label: None,
                prog_pct: 0,
                latest: Some(version),
                note: tr!("rust_settings.update_canceled").into(),
            },
            Err(ElevatedErr::Missing) => WrCheck {
                busy: false,
                is_error: true,
                replaces_revoked,
                prog_label: None,
                prog_pct: 0,
                latest: Some(version),
                note: tr!("rust_settings.winrust_exe_not_found_it_may_have_been_q").into(),
            },
            Err(ElevatedErr::Blocked) => WrCheck {
                busy: false,
                is_error: true,
                replaces_revoked,
                prog_label: None,
                prog_pct: 0,
                latest: Some(version),
                note: tr!("rust_settings.update_blocked_by_antivirus").into(),
            },
            Ok(0) if reached_target => WrCheck {
                busy: false,
                is_error: false,
                replaces_revoked: false,
                prog_label: None,
                prog_pct: 100,
                latest: None,
                note: tr!("rust_settings.update_complete").into(),
            },
            Ok(_) | Err(ElevatedErr::Failed) => WrCheck {
                busy: false,
                is_error: true,
                replaces_revoked,
                prog_label: None,
                prog_pct: 0,
                latest: Some(version),
                note: err_detail,
            },
        };
        *WR_CHECK.lock().unwrap() = Some(next);
        ping();
    });
}

/// Restarts one stale component (or all stale components when `id` is `None`) silently in-place from Settings.
pub(crate) fn run_winrust_restart(id: Option<&'static str>) {
    let cur = current_wr_state(); // an update found before (including revocation downgrade flag) stays on offer
    let (latest, replaces_revoked) = (cur.latest, cur.replaces_revoked);
    {
        let mut g = WR_CHECK.lock().unwrap();
        if g.as_ref().is_some_and(|c| c.busy) {
            return;
        }
        let msg: String = tr!("rust_settings.restarting_apps").into();
        *g = Some(WrCheck {
            busy: true,
            is_error: false,
            replaces_revoked,
            prog_label: Some(msg.clone()),
            prog_pct: 40,
            latest: latest.clone(),
            note: msg,
        });
    }
    ping();

    std::thread::spawn(move || {
        let target = id.unwrap_or("all");
        let arg = format!("autoupdate restart {target}");
        let self_exe = winrust_common::install::self_exe();
        let upd_exe = winrust_common::install::updater_exe();
        let primary = if self_exe.is_file() { self_exe.clone() } else { upd_exe.clone() };
        let mut code = run_elevated_hidden(&primary, &arg);
        // Legacy v0.8.6/v0.8.7/v0.8.8 WinRust.exe does not have `autoupdate restart` (or may be missing): use our own elevated helper.
        if matches!(code, Ok(2) | Err(ElevatedErr::Missing))
            && let Ok(me) = std::env::current_exe() {
                code = run_elevated_hidden(&me, &format!("--restart-component {target}"));
            }
        std::thread::sleep(std::time::Duration::from_millis(300));
        let comps = winrust_common::install::installed_components();
        let still_stale = winrust_common::install::stale_components(&comps);
        let target_still_stale = match id {
            Some(cid) => still_stale.contains(cid),
            None => !still_stale.is_empty(),
        };
        let next = match code {
            Err(ElevatedErr::Canceled) => WrCheck {
                busy: false,
                is_error: true,
                replaces_revoked,
                prog_label: None,
                prog_pct: 0,
                latest,
                note: tr!("rust_settings.restart_canceled").into(),
            },
            Ok(0) if !target_still_stale => WrCheck {
                busy: false,
                is_error: false,
                replaces_revoked,
                prog_label: None,
                prog_pct: 100,
                latest,
                note: tr!("rust_settings.done_updated_apps_restarted").into(),
            },
            _ => WrCheck {
                busy: false,
                is_error: true,
                replaces_revoked,
                prog_label: None,
                prog_pct: 0,
                latest,
                note: tr!("rust_settings.could_not_restart_all_apps").into(),
            },
        };
        *WR_CHECK.lock().unwrap() = Some(next);
        ping();
    });
}

/// Runs `WinRust.exe` with `args` silently elevated (used by the Auto-update switch).
pub(crate) fn run_winrust(args: &'static str) {
    let exe = winrust_common::install::self_exe();
    if !exe.is_file() {
        return;
    }
    let toggle = matches!(args, "autoupdate on" | "autoupdate off" | "autoupdate notify on" | "autoupdate notify off" | "autoupdate dev-auto on" | "autoupdate dev-auto off" | "autoupdate dev-notify on" | "autoupdate dev-notify off");
    std::thread::spawn(move || {
        let code = run_elevated_hidden(&exe, args);
        let notice = match code {
            Err(_) => Some(tr!("rust_settings.the_command_was_canceled_or_could_not_st")),
            Ok(0) => None,
            Ok(_) if toggle => Some(tr!("rust_settings.the_update_preference_or_scheduled_task")),
            Ok(_) => None,
        };
        if let Some(msg) = notice {
            unsafe { MessageBoxW(std::ptr::null_mut(), wide(msg).as_ptr(), wide("WinRust").as_ptr(), MB_ICONWARNING) };
        }
        ping();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approved_apply_args_accepts_only_strict_versions() {
        assert_eq!(approved_apply_args("v0.8.9").as_deref(), Some("autoupdate approved v0.8.9"));
        assert_eq!(approved_apply_args("0.9.0").as_deref(), Some("autoupdate approved 0.9.0"));
        assert_eq!(approved_apply_args("V1.2.3").as_deref(), Some("autoupdate approved V1.2.3"));

        for bad in [
            "",
            "v9.9.9 --lang=en",
            "--lang=en",
            " v0.8.9",
            "v0.8.9 ",
            "\"v0.8.9\"",
            "v0.8.9\n",
            "v0.8.9\r",
            "v0.8.9\0",
            "v0.8.9\t--yes",
            "+0.8.9",
            "v+0.8.9",
            "arbitrary text",
        ] {
            assert_eq!(approved_apply_args(bad), None, "expected None for {bad:?}");
        }
    }

    #[test]
    fn run_winrust_apply_bails_early_on_invalid_version() {
        for bad in ["", "v9.9.9 --lang=en", " v0.9.0 ", "\"v0.9.0\"", "v0.9.0\0"] {
            run_winrust_apply(bad.into());
        }
        assert!(WR_CHECK.lock().unwrap().is_none());
    }

    #[test]
    fn apply_reached_target_requires_exact_match_for_revocation_downgrades() {
        assert!(apply_reached_target("v0.9.2", "v0.9.2", false));
        assert!(apply_reached_target("v0.9.3", "v0.9.2", false));
        assert!(!apply_reached_target("v0.9.1", "v0.9.2", false));
        // Revocation downgrade from v0.9.2 -> v0.9.1: staying at v0.9.2 must NOT count as success!
        assert!(!apply_reached_target("v0.9.2", "v0.9.1", true));
        assert!(apply_reached_target("v0.9.1", "v0.9.1", true));
    }
}

