use super::*;

pub(crate) fn probe_latest() -> Result<Option<String>, String> {
    probe_latest_with_mode(true)
}

pub(super) fn probe_latest_background() -> Result<Option<String>, String> {
    probe_latest_with_mode(false)
}

fn probe_latest_with_mode(manual: bool) -> Result<Option<String>, String> {
    if i18n::install::update_channel() == i18n::install::UpdateChannel::Developer {
        return Ok(None);
    }
    let r = probe_with_mode(manual).map(|opt| opt.filter(|v| dev_channel::stable_allowed_by_wait(v)));
    match &r {
        Ok(Some(v)) => save_state(Some(v), &format!("Update available: {v}")),
        Ok(None) => save_state(None, "Up to date"),
        Err(e) => save_state(None, e),
    }
    r
}

/// The installed WinRust version being tracked (so a standalone `WinRust Updater.exe` still detects updates
/// for an older `v0.8.6` `WinRust.exe` and stays intact even after updating to `v0.8.7`).
pub(crate) fn tracked_version() -> String {
    i18n::install::installed_version().unwrap_or_else(|| current().to_string())
}

pub(super) fn is_standalone_updater() -> bool {
    let me = env::current_exe().ok().and_then(|p| p.canonicalize().ok());
    let upd = i18n::install::updater_exe().canonicalize().ok();
    me.is_some() && me == upd
}

pub(super) fn probe() -> Result<Option<String>, String> {
    probe_with_mode(true)
}

pub(super) fn probe_with_mode(manual: bool) -> Result<Option<String>, String> {
    if !i18n::install::RELEASES_FIT_CPU {
        return Err(i18n::install::no_release_for_cpu());
    }
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let work = env::temp_dir().join(format!("winrust-vercheck-{}-{nonce}", std::process::id()));
    fs::create_dir(&work).map_err(|e| e.to_string())?;
    let base_ver = tracked_version();
    let wait_base = i18n::install::dev_wait_baseline();
    let allow_equal = i18n::install::update_channel() == i18n::install::UpdateChannel::Stable
        && wait_base.is_some()
        && i18n::install::installed_dev_build().is_some();
    let h = home();
    let seed = recovery::machine_rollout_seed();
    let r = engine::available_version_with_policy(BASE, &work, Some(&h), KEY, &base_ver, allow_equal, manual, &seed, &CurlTransport)
        .map(|opt| opt.filter(|v| !allow_equal || wait_base.as_deref().is_none_or(|b| i18n::install::should_offer_stable_after_wait(b, v))));
    let _ = fs::remove_dir_all(&work);
    r
}

pub(crate) fn manual_check(confirm: impl FnOnce(&str) -> bool) -> Result<String, String> {
    if i18n::install::update_channel() == i18n::install::UpdateChannel::Developer {
        return Err(tr!("installer.update_channel_is_set_to_developer_switc").into());
    }
    let result = probe().map(|opt| opt.filter(|v| dev_channel::stable_allowed_by_wait(v)));
    let available = matches!(result, Ok(Some(_)));
    let applied = engine::manual_update(result, confirm, |v| autoupdate(Some(v)))?;
    Ok(applied.unwrap_or_else(|| if available {
        tr!("installer.update_canceled").into()
    } else { String::new() }))
}

pub(super) fn check(work: &Path, approved: Option<&str>) -> Result<String, String> {
    if i18n::install::update_channel() == i18n::install::UpdateChannel::Developer {
        return Err(tr!("installer.update_channel_is_set_to_developer_switc").into());
    }
    if let Some(v) = approved && !dev_channel::stable_allowed_by_wait(v) {
        return Ok(tr!("installer.waiting_for_next_stable_release").into());
    }
    if !i18n::install::RELEASES_FIT_CPU {
        return Ok(i18n::install::no_release_for_cpu()); // not an error: the scheduled run still applies this build's own payload
    }
    let running = env::current_exe().ok().and_then(|p| p.canonicalize().ok()).zip(self_exe().canonicalize().ok());
    let running_own = if running.is_some_and(|(running, own)| running == own) {
        ver(current())
    } else if is_standalone_updater() {
        ver(&tracked_version())
    } else {
        None
    };
    let cfg = ReleaseConfig { base: BASE, approved, work, home: &home(), running_own: running_own.as_deref(), key: KEY };
    let wait_base = i18n::install::dev_wait_baseline();
    let seed = recovery::machine_rollout_seed();
    let gate = engine::ReleaseGateConfig {
        allow_restore: false,
        wait_baseline: wait_base.as_deref(),
        manual: approved.is_some(),
        machine_seed: &seed,
    };
    engine::check_release_with_gate(&cfg, &gate, &CurlTransport, &targets, &put, &mut |to_ver| {
        recovery::snapshot_before_update(to_ver)
    })
}

/// After install / uninstall: the task and the installer copy exist exactly while at least one plugin is installed. An
/// antivirus can take the search's exe; its uninstall still needs the journal in home() to give Windows Search back.
pub(crate) fn updater_sync() {
    if PLUGINS.iter().any(|p| (p.installed)()) || leftovers("rust-search") || leftovers("topbar") {
        soft(tr!("installer.automatic_updates_were_not_enabled"), enable());
    } else {
        let _ = crate::task::stop(TASK); // fails when the watcher is not running; what matters is that home() goes below
        let _ = crate::task::delete(TASK);
        soft(UPDATER_LNK, i18n::install::owned::remove_file(&start_lnk(UPDATER_LNK)));
        soft("WinRust Updater.exe", i18n::install::owned::remove_file(&i18n::install::updater_exe()));
        soft("winrust-dev-dl.exe", i18n::install::owned::remove_file(&i18n::install::dev_dl_exe()));
        notify_ui::unregister_toast();
        soft(ARP, reg_del_tree(ARP));
        // removed from "Installed apps" this very copy runs from there: its own exe has to stay
        let own = env::current_exe().and_then(|p| p.canonicalize()).ok().zip(home().canonicalize().ok()).is_some_and(|(me, h)| me.starts_with(h));
        let r = swap::remove_dir(&home(), if own { 1 } else { 50 });
        if !own {
            soft("WinRust", r);
        }
    }
}

/// Switches between notify-before-installing (default) and silent auto-install.
pub(crate) fn set_notify_only(on: bool) -> Result<String, String> {
    run("reg", &["add", ARP, "/v", "AutoUpdateNotifyOnly", "/t", "REG_DWORD", "/d", if on { "1" } else { "0" }, "/f"])?;
    let msg = if on {
        tr!("installer.notify_before_installing_enabled").to_string()
    } else {
        tr!("installer.silent_auto_install_enabled").to_string()
    };
    log(&format!("autoupdate: {msg}"));
    Ok(msg)
}

/// Turns automatic updates on or off: persists `AutoUpdate` in HKLM and enables or disables the scheduled task.
pub(crate) fn set_autoupdate(on: bool) -> Result<String, String> {
    if on && !i18n::install::RELEASES_FIT_CPU {
        return Err(i18n::install::no_release_for_cpu());
    }
    run("reg", &["add", ARP, "/v", "AutoUpdate", "/t", "REG_DWORD", "/d", if on { "1" } else { "0" }, "/f"])?;
    if on {
        enable()?;
        let msg = tr!("installer.automatic_updates_enabled").to_string();
        log(&format!("autoupdate: {msg}"));
        Ok(msg)
    } else {
        if let Err(e) = crate::task::set_enabled(TASK, false) {
            log(&format!("autoupdate: disable task: {e}"));
            return Err(trf!("installer.checks_disabled_but_could_not_disable_th", e = e));
        }
        let msg = tr!("installer.automatic_updates_disabled").to_string();
        log(&format!("autoupdate: {msg}"));
        Ok(msg)
    }
}

/// Keeps `WinRust Updater.exe` and its Start Menu shortcut mutually exclusive with `rust-settings`:
/// - When `rust-settings` IS installed: removes `WinRust Updater.exe` (or moves it aside to `.old` if running)
///   and deletes the `WinRust Updater` Start Menu shortcut so Settings handles all updates.
/// - When `rust-settings` is NOT installed (and at least one plugin is installed): creates or swap-updates
///   `WinRust Updater.exe` from `source_exe` when missing or different, and ensures the `WinRust Updater`
///   Start Menu shortcut exists.
pub(crate) fn sync_updater_presence(source_exe: &Path) {
    let upd_exe = i18n::install::updater_exe();
    let lnk = start_lnk(UPDATER_LNK);
    if PLUGINS.iter().any(|p| (p.installed)()) {
        sync_dev_dl_helper();
    }
    if i18n::install::settings_installed() {
        let _ = fs::remove_file(&lnk);
        if upd_exe.is_file() && fs::remove_file(&upd_exe).is_err() {
            let old = PathBuf::from(format!("{}.old", upd_exe.display()));
            let _ = fs::remove_file(&old);
            let _ = fs::rename(&upd_exe, &old);
        }
        notify_ui::refresh_toast_if_registered();
        return;
    }
    if !PLUGINS.iter().any(|p| (p.installed)()) {
        return;
    }
    let plan = swap::plan_updater_sync(source_exe, &upd_exe, &lnk);
    match plan.binary {
        swap::BinarySync::Keep => {}
        swap::BinarySync::Copy => soft("WinRust Updater.exe", put(source_exe, &upd_exe)),
        swap::BinarySync::Swap => soft("WinRust Updater.exe", swap::swap_all(source_exe, std::slice::from_ref(&upd_exe))),
    }
    if plan.write_shortcut {
        let target = if upd_exe.is_file() { upd_exe } else { self_exe() };
        soft(UPDATER_LNK, shortcut(&lnk, &target, "--updater"));
    }
    notify_ui::refresh_toast_if_registered();
}

/// Ensures the dedicated `asInvoker` `winrust-dev-dl.exe` helper sits in `%ProgramFiles%\WinRust`.
pub(crate) fn sync_dev_dl_helper() {
    let Some((_, bytes)) = PAYLOAD.iter().find(|(n, _)| *n == "winrust-dev-dl.exe") else { return };
    let dst = i18n::install::dev_dl_exe();
    if dst.is_file() && fs::read(&dst).ok().is_some_and(|b| b == *bytes) {
        return;
    }
    let _ = fs::create_dir_all(home());
    let tmp = home().join(format!(".winrust-dev-dl-{}.tmp", std::process::id()));
    if fs::write(&tmp, bytes).is_ok() {
        let res = if dst.is_file() { swap::swap_all(&tmp, std::slice::from_ref(&dst)) } else { put(&tmp, &dst) };
        let _ = fs::remove_file(&tmp);
        soft("winrust-dev-dl.exe", res);
    }
}

pub(super) fn register_watch_task() -> Result<(), String> {
    let upd_exe = i18n::install::updater_exe();
    // On v0.8.8+ `WinRust.exe` itself carries `autoupdate watch`, so removing `WinRust Updater.exe` when
    // `rust-settings` is installed never breaks the scheduled task. Fall back to `WinRust Updater.exe` only
    // when `WinRust.exe` is missing or an older pre-updater release.
    let self_outdated = fs::read_to_string(version_file()).ok().is_some_and(|s| marker_outdated(&s, current()));
    let watch_exe = if !i18n::install::settings_installed() && upd_exe.is_file() && (!self_exe().is_file() || self_outdated) {
        upd_exe
    } else {
        self_exe()
    };
    // SYSTEM: writes Program Files without asking. The minute differs from PC to PC, so they do not all ask GitHub at once.
    crate::task::Task { name: TASK, exe: &watch_exe, args: "autoupdate watch", user: None, highest: true, when: crate::task::When::Hourly(now_secs() / 60 % 60) }.register()
}

pub(super) fn enable() -> Result<(), String> {
    let me = env::current_exe().map_err(|e| e.to_string())?;
    fs::create_dir_all(home()).map_err(|e| e.to_string())?;
    let same = me.canonicalize().ok().zip(self_exe().canonicalize().ok()).is_some_and(|(a, b)| a == b);
    // a long-ago downloaded installer must not replace a newer updater: version.txt would go on calling it current
    let newer = fs::read_to_string(version_file()).ok().filter(|s| self_exe().is_file() && marker_outdated(current(), s));
    let dev_meta = dev_channel::embedded_dev_build();
    let mut need_plugin_refresh = false;
    if !same && newer.is_none() {
        place_own(&me, &self_exe(), &put)?;
        recovery::clear_previous_backup(); // manual installer replaced binaries; prior auto-update backup is now stale
        // installed by hand over another release (or fresh install with no marker yet): keep version.txt current (#836)
        soft("version.txt", i18n::install::record_own_release_in(&home(), current()));
        match dev_channel::record_manual_build_in(&home(), same, newer.is_some(), current(), dev_meta.as_ref()) {
            Ok(pl) => need_plugin_refresh = pl.need_plugin_refresh,
            Err(e) => soft("dev-build.txt", Err(e.to_string())),
        }
    }
    let exe = self_exe().display().to_string();
    let uninstall = format!("\"{exe}\" rollback --yes --ask");
    let vals = [("DisplayName", "REG_SZ", "WinRust"), ("DisplayVersion", "REG_SZ", env!("CARGO_PKG_VERSION")), ("Publisher", "REG_SZ", "Lemxy"), ("DisplayIcon", "REG_SZ", &exe), ("UninstallString", "REG_SZ", &uninstall), ("NoModify", "REG_DWORD", "1"), ("NoRepair", "REG_DWORD", "1")];
    for (name, kind, data) in vals {
        soft(tr!("installer.no_entry_in_installed_apps"), run("reg", &["add", ARP, "/v", name, "/t", kind, "/d", data, "/f"]));
    }
    if let Some(v) = &newer {
        sync_arp_version(v); // the loop above wrote this older copy's version
    }
    let installed_self = self_exe();
    sync_updater_presence(swap::updater_source(newer.is_some(), &installed_self, &me));
    if need_plugin_refresh && dev_channel::plugins_refresh_pending_in(&home(), current()) {
        soft("plugins (retry without redownloading)", run_self_apply().map(|_| ()));
    }
    dev_install::sync_watch_task()
}
