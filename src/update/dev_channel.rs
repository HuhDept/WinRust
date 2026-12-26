//! Developer update channel state transitions, anonymous probing, and verified Stable restoration.
use super::*;
pub(crate) use super::channel_logic::DevProbeOutcome;
pub(super) use super::channel_logic::{
    clear_wait_after_stage2_in, did_apply_newer_stable, evaluate_dev_probe, expected_plugin_marker,
    finalize_restore_in, parse_embedded_dev_build, pending_in as plugins_refresh_pending_in,
    record_manual_build_in, retry_installed_apply_in, run_stage2_with_dev_backup_in,
    write_plugin_markers_in,
};
pub(super) use i18n::install::should_refresh_plugins;
use i18n::install::DevBuildIdentity;

include!(concat!(env!("OUT_DIR"), "/dev_build.rs"));

pub(super) fn embedded_dev_build() -> Option<DevBuildIdentity> {
    parse_embedded_dev_build(EMBEDDED_DEV_BUILD)
}
use i18n::dev_updates::{self, Arch, DevError, WinHttpClient};
use i18n::install::{
    DEV_WAIT_BASELINE_VALUE, PendingStable, UPDATE_CHANNEL_VALUE,
    UpdateChannel, dev_wait_baseline,
    installed_dev_build, should_offer_stable_after_wait, update_channel, write_dev_update_state,
};

pub(super) fn persist_stable_channel_reg() -> Result<(), String> {
    run("reg", &["add", ARP, "/v", UPDATE_CHANNEL_VALUE, "/t", "REG_DWORD", "/d", "0", "/f"])?;
    let _ = run("reg", &["delete", ARP, "/v", DEV_WAIT_BASELINE_VALUE, "/f"]);
    Ok(())
}

pub(crate) fn set_channel(channel: UpdateChannel) -> Result<String, String> {
    let val = channel.to_dword().to_string();
    run("reg", &["add", ARP, "/v", UPDATE_CHANNEL_VALUE, "/t", "REG_DWORD", "/d", &val, "/f"])?;
    if channel == UpdateChannel::Developer {
        let _ = run("reg", &["delete", ARP, "/v", DEV_WAIT_BASELINE_VALUE, "/f"]);
        return Ok(t!("Канал обновлений: Developer", "Update channel: Developer", tw: "更新頻道：開發者").into());
    }
    Ok(t!("Канал обновлений: Stable", "Update channel: Stable", tw: "更新頻道：穩定版").into())
}

/// Switches channel back to Stable without downgrading, waiting until a Stable release newer than `baseline`.
pub(crate) fn wait_for_next_stable(baseline: &str) -> Result<String, String> {
    if ver(baseline.trim()).is_none() {
        return Err(tf!("Неверная версия Stable: {baseline}", "Invalid Stable version: {baseline}", tw: "無效的穩定版版本：{baseline}"));
    }
    run("reg", &["add", ARP, "/v", UPDATE_CHANNEL_VALUE, "/t", "REG_DWORD", "/d", "0", "/f"])?;
    run("reg", &["add", ARP, "/v", DEV_WAIT_BASELINE_VALUE, "/t", "REG_SZ", "/d", baseline.trim(), "/f"])?;
    let _ = write_dev_update_state(now_secs(), None, &format!("Waiting for Stable newer than {}", baseline.trim()));
    Ok(tf!("Ожидание следующего стабильного выпуска после {}", "Waiting for next Stable release after {}", tw: "將等待 {} 之後的下一個穩定版發行", baseline.trim()))
}

/// Explicitly restores the owner-signed official Stable release (`approved_ver`).
/// Allows same-version or older Stable restoration ONLY here, keeping full Ed25519 + SHA-256 verification mandatory.
pub(crate) fn return_to_stable(approved_ver: &str) -> Result<String, String> {
    if ver(approved_ver.trim()).is_none() {
        return Err(tf!("Неверная версия Stable: {approved_ver}", "Invalid Stable version: {approved_ver}", tw: "無效的穩定版版本：{approved_ver}"));
    }
    if !i18n::install::RELEASES_FIT_CPU {
        return Err(i18n::install::no_release_for_cpu());
    }
    let Some(lock) = UpdateLock::acquire() else {
        return Err(t!("обновление уже выполняется", "autoupdate: already running", ar: "التحديث التلقائي: يعمل بالفعل", ja: "自動更新: 実行中です", pt: "autoupdate: já em execução", zh: "自动更新：正在运行", es: "actualización automática: ya está en ejecución", tw: "自動更新：正在執行中", uk: "автооновлення: уже виконується").into());
    };
    sweep();
    let work = home().join(format!("update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let cfg = ReleaseConfig { base: BASE, approved: Some(approved_ver.trim()), work: &work, home: &home(), running_own: None, key: KEY };
    let r = engine::check_release_with_restore(&cfg, true, &CurlTransport, &targets, &put);
    let swapped_self = r.as_ref().is_ok_and(|m| m.contains("WinRust.exe"));
    if swapped_self {
        sync_arp_version(approved_ver.trim());
    }
    let _ = fs::remove_dir_all(&work);
    let own = if r.is_err() {
        Ok(String::new())
    } else if swapped_self {
        // Persist restore:<ver> and hide dev-build.txt so Stage 2 computes `stable:<ver>` and retries persist Stable.
        drop(lock);
        let pending = PendingStable::restore(approved_ver.trim());
        run_stage2_with_dev_backup_in(&home(), Some(&pending), run_self_apply, persist_stable_channel_reg)
    } else {
        let w2 = home().join(format!("update-self-{}", std::process::id()));
        let _ = fs::create_dir_all(&w2);
        let out = from_self(&w2);
        let _ = fs::remove_dir_all(&w2);
        out
    };
    let res = finalize_restore_in(&home(), approved_ver.trim(), combine_outcomes(r, own), persist_stable_channel_reg);
    match &res {
        Ok(m) => {
            log(&format!("autoupdate return-stable: {m}"));
            save_state(None, "Up to date");
        }
        Err(e) => {
            log(&format!("autoupdate return-stable: ERROR {e}"));
            save_state(None, &i18n::install::friendly_update_error(e));
        }
    }
    res
}

/// Fetches the latest Stable manifest version without modifying `update-state.txt`.
pub(crate) fn probe_stable_version_readonly() -> Result<String, String> {
    let work = env::temp_dir().join(format!("winrust-stable-probe-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let res = available_version(BASE, &work, KEY, "v0.0.0", &CurlTransport);
    let _ = fs::remove_dir_all(&work);
    res?.ok_or_else(|| t!("Не удалось определить последнюю стабильную версию.", "Could not resolve the latest Stable release.", tw: "無法取得最新的穩定版版本。").into())
}

/// Strictly retries `autoupdate apply` on the installed `WinRust.exe` without ever falling back to downloads or Stable.
pub(crate) fn retry_plugin_refresh() -> Result<(), String> {
    let me = env::current_exe().map_err(|e| e.to_string())?;
    let target = self_exe();
    let same = me.canonicalize().ok().zip(target.canonicalize().ok()).is_some_and(|(a, b)| a == b);
    retry_installed_apply_in(&me, &target, &home(), current(), |exe, args| {
        if same {
            autoupdate_apply()
        } else {
            let o = Command::new(exe).args(args).creation_flags(0x0800_0000).output().map_err(|e| format!("autoupdate apply: {e}"))?;
            let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            if o.status.success() {
                Ok(out)
            } else if !err.is_empty() {
                Err(err)
            } else if !out.is_empty() {
                Err(out)
            } else {
                Err(format!("autoupdate apply: exit {}", o.status))
            }
        }
    })
}

/// Strictly anonymous check for the newest eligible `main` build or pending local plugin refresh.
/// Never invokes GCM, never downloads or executes unsigned artifacts, and never reports UpToDate while plugins are pending.
pub(crate) fn probe_dev_outcome() -> Result<DevProbeOutcome, DevError> {
    let installed = installed_dev_build();
    let pending = plugins_refresh_pending_in(&home(), current());
    if pending {
        let note = match &installed {
            Some(id) => format!("Plugin refresh pending for Commit {}", id.short_sha()),
            None => "Plugin refresh pending".into(),
        };
        let _ = write_dev_update_state(now_secs(), None, &note);
        return Ok(DevProbeOutcome::RefreshPending(installed));
    }
    let arch = Arch::current().ok_or(DevError::UnsupportedArch)?;
    match dev_updates::discover_latest(arch, &WinHttpClient) {
        Ok(build) => match evaluate_dev_probe(installed.as_ref(), &build, false) {
            DevProbeOutcome::UpdateAvailable(b) => {
                let _ = write_dev_update_state(now_secs(), Some(&b), &format!("Commit {} available", b.short_sha()));
                Ok(DevProbeOutcome::UpdateAvailable(b))
            }
            DevProbeOutcome::RefreshPending(id) => {
                let _ = write_dev_update_state(now_secs(), None, "Plugin refresh pending");
                Ok(DevProbeOutcome::RefreshPending(id))
            }
            DevProbeOutcome::UpToDate => {
                let _ = write_dev_update_state(now_secs(), None, "Up to date");
                Ok(DevProbeOutcome::UpToDate)
            }
        },
        Err(e) => {
            let _ = write_dev_update_state(now_secs(), None, &e.message());
            Err(e)
        }
    }
}

/// Returns whether a Stable update `stable_ver` should proceed given any active wait-for-next-stable baseline.
pub(super) fn stable_allowed_by_wait(stable_ver: &str) -> bool {
    match dev_wait_baseline() {
        Some(baseline) => should_offer_stable_after_wait(&baseline, stable_ver),
        None => true,
    }
}

/// Clears `dev-build.txt` and `DevWaitBaseline` only after a newer Stable release actually finishes applying.
pub(super) fn clear_dev_after_stable_apply(applied_newer_stable: bool) {
    clear_wait_after_stage2_in(&home(), applied_newer_stable, update_channel(), dev_wait_baseline().is_some(), || {
        let _ = run("reg", &["delete", ARP, "/v", DEV_WAIT_BASELINE_VALUE, "/f"]);
    });
}
