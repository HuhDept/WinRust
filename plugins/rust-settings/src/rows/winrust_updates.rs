//! WinRust auto-update state, background checks, settings, and rows.

use super::*;

#[derive(Clone, Default)]
pub(super) struct WrCheck {
    pub(super) busy: bool,
    pub(super) is_error: bool,
    pub(super) replaces_revoked: bool,
    pub(super) prog_label: Option<String>,
    pub(super) prog_pct: u8,
    pub(super) latest: Option<String>,
    pub(super) note: String,
}

pub(super) static WR_CHECK: std::sync::Mutex<Option<WrCheck>> = std::sync::Mutex::new(None);
static WR_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub(super) fn clear_wr_check() {
    WR_EPOCH.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    *WR_CHECK.lock().unwrap() = None;
}

fn localize_saved_note(note: &str) -> String {
    if note.is_empty() {
        String::new()
    } else if winrust_common::install::is_up_to_date(note) {
        tr!("rust_settings.up_to_date_3").into()
    } else if let Some(v) = note.strip_prefix("Update available: ") {
        trf!("rust_settings.update_available", v = v)
    } else {
        note.to_string()
    }
}

fn filter_latest_version_for(
    raw_latest: Option<String>,
    installed_ver: Option<&str>,
    wait_baseline: Option<&str>,
    channel: winrust_common::install::UpdateChannel,
) -> Option<String> {
    winrust_common::install::filter_stable_release(raw_latest, installed_ver, wait_baseline, channel)
}

fn filter_latest_version(raw_latest: Option<String>, installed_ver: Option<&str>) -> Option<String> {
    filter_latest_version_for(
        raw_latest, installed_ver, winrust_common::install::dev_wait_baseline().as_deref(),
        winrust_common::install::update_channel(),
    )
}

fn filter_latest_with_wait(raw_latest: Option<String>, installed_ver: Option<&str>, wait_baseline: Option<&str>) -> Option<String> {
    let has_dev = wait_baseline.is_some() && winrust_common::install::installed_dev_build().is_some();
    let revoked = winrust_common::install::read_revoked_versions();
    winrust_common::install::filter_stable_release_with_revoked(raw_latest, installed_ver, wait_baseline, has_dev, winrust_common::install::UpdateChannel::Stable, &revoked)
}

pub(super) fn current_wr_state() -> WrCheck {
    if let Some(c) = WR_CHECK.lock().unwrap().clone() {
        return c;
    }
    let (_ts, raw_latest, raw_note) = winrust_common::install::read_update_state();
    let latest = filter_latest_version(raw_latest, winrust_common::install::installed_version().as_deref());
    let note = if latest.is_none() && raw_note.starts_with("Update available:") {
        localize_saved_note("Up to date")
    } else {
        localize_saved_note(&raw_note)
    };
    WrCheck { latest, note, ..Default::default() }
}

/// Automatically checks once when entering the WinRust Updates page if no previous check exists for the active channel.
pub(crate) fn maybe_auto_check_winrust() {
    if winrust_common::install::plugins_refresh_pending() {
        return; // keep offline recovery immediately visible
    }
    if winrust_common::install::update_channel() == winrust_common::install::UpdateChannel::Developer {
        let saved = winrust_common::install::read_dev_update_state();
        if saved.checked.is_none() && saved.note.is_empty() && !super::winrust_channel::current_dev_ui().busy {
            super::winrust_channel::check_dev_builds_anon();
        }
        return;
    }
    if WR_CHECK.lock().unwrap().is_some() { return; }
    let (checked, latest, note) = winrust_common::install::read_update_state();
    if checked.is_none() && latest.is_none() && note.is_empty() {
        check_winrust_unelevated();
    }
}

pub(crate) fn check_winrust_for_channel() {
    if winrust_common::install::update_channel() == winrust_common::install::UpdateChannel::Developer {
        super::winrust_channel::check_dev_builds_anon();
    } else {
        check_winrust_unelevated();
    }
}

pub(crate) fn check_winrust_unelevated() {
    if super::winrust_channel_io::channel_op_busy() { return; }
    let known = current_wr_state().latest.filter(|v| winrust_common::install::parse_ver(v).is_some());
    let ep = {
        let mut g = WR_CHECK.lock().unwrap();
        if g.as_ref().is_some_and(|c| c.busy) {
            return;
        }
        let ep = WR_EPOCH.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
        *g = Some(WrCheck {
            busy: true,
            is_error: false,
            replaces_revoked: false,
            prog_label: None,
            prog_pct: 0,
            latest: known.clone(),
            note: tr!("rust_settings.checking_for_updates").into(),
        });
        ep
    };
    ping();
    let installed = winrust_version();
    let wait = winrust_common::install::dev_wait_baseline();
    std::thread::spawn(move || {
        let res = winrust_common::install::check_latest_unelevated_info(&installed);
        if ep != WR_EPOCH.load(std::sync::atomic::Ordering::Acquire) {
            return; // discard stale Stable result after switching channels
        }
        let next = match res {
            Ok(Some(c)) if c.replaces_revoked || filter_latest_with_wait(Some(c.version.clone()), Some(&installed), wait.as_deref()).is_some() => WrCheck {
                busy: false,
                is_error: false,
                replaces_revoked: c.replaces_revoked,
                prog_label: None,
                prog_pct: 0,
                latest: Some(c.version.clone()),
                note: trf!("rust_settings.update_available", v = c.version),
            },
            Ok(_) => WrCheck {
                busy: false,
                is_error: false,
                replaces_revoked: false,
                prog_label: None,
                prog_pct: 0,
                latest: None,
                note: tr!("rust_settings.up_to_date_3").into(),
            },
            Err(e) => WrCheck {
                busy: false,
                is_error: true,
                replaces_revoked: false,
                prog_label: None,
                prog_pct: 0,
                latest: known, // offline for a moment: the update found before is still there
                note: e,
            },
        };
        *WR_CHECK.lock().unwrap() = Some(next);
        ping();
    });
}

pub(crate) fn winrust_update_rows() -> Vec<Row> {
    let head = |s: &str| Row::Header(s.into());
    let dev_mode = winrust_common::install::update_channel() == winrust_common::install::UpdateChannel::Developer;
    let dev_st = super::winrust_channel::current_dev_ui();
    let pending = winrust_common::install::plugins_refresh_pending();
    let st = current_wr_state();
    let statuses = winrust_common::install::component_statuses(if dev_mode { None } else { st.latest.as_deref() });
    let stale_count = statuses.iter().filter(|(_, _, cs)| *cs == winrust_common::install::CompState::RestartNeeded).count();

    let status = if dev_mode {
        if pending && (dev_st.note.is_empty() || winrust_common::install::is_up_to_date(&dev_st.note)) {
            super::winrust_channel_io::pending_note()
        } else if !dev_st.note.is_empty() {
            dev_st.note.clone()
        } else {
            tr!("rust_settings.not_checked_yet_2").into()
        }
    } else if st.busy || st.is_error {
        st.note.clone()
    } else if let Some(v) = &st.latest {
        trf!("rust_settings.update_available", v = v)
    } else if stale_count > 0 {
        if stale_count == 1 {
            tr!("rust_settings.k_1_running_app_needs_to_restart_to_apply").into()
        } else {
            trf!("rust_settings.running_apps_need_to_restart_to_apply_th", stale_count = stale_count)
        }
    } else if !st.note.is_empty() {
        st.note.clone()
    } else {
        tr!("rust_settings.not_checked_yet_3").into()
    };

    let installed_row = if let Some(dev) = winrust_common::install::installed_dev_build() {
        Row::Item(tr!("rust_settings.installed_version").into(), dev.display_label(), Cmd::WinRustDevOpenUrl(dev.commit_url()))
    } else {
        Row::Info(tr!("rust_settings.installed_version").into(), winrust_version())
    };
    let mut rows = if dev_mode {
        super::winrust_dev_install::developer_section_rows(&dev_st, pending, installed_row)
    } else {
        let mut r = vec![
            head("WinRust"),
            installed_row,
            Row::Info(tr!("rust_settings.status_3").into(), status),
        ];
        if let Some(label) = &st.prog_label {
            r.push(Row::Progress(label.clone(), st.prog_pct));
        }
        r.push(Row::Switch(
            tr!("rust_settings.auto_update_at_boot_and_hourly_when_onli").into(),
            winrust_autoupdate_on,
            Op::WinRustAutoUpdate,
        ));
        r.push(Row::Switch(
            tr!("rust_settings.notify_only_ask_before_installing_2").into(),
            winrust_notify_only_on,
            Op::WinRustNotifyOnly,
        ));
        if !st.busy && !super::winrust_channel_io::channel_op_busy() {
            r.push(Row::Item(
                tr!("rust_settings.check_for_winrust_updates").into(),
                String::new(),
                Cmd::WinRustUpdate,
            ));
            if let Some(v) = st.latest.as_deref().filter(|v| winrust_common::install::parse_ver(v).is_some()) {
                r.push(Row::Item(
                    trf!("rust_settings.update_now", v = v),
                    String::new(),
                    Cmd::WinRustApply(v.to_string()),
                ));
            }
            r.extend(super::winrust_restore::restore_previous_row());
        }
        r
    };
    let primary_busy = if dev_mode { dev_st.busy } else { st.busy } || super::winrust_channel_io::channel_op_busy();
    if !primary_busy && stale_count > 0 {
        rows.push(Row::Item(
            tr!("rust_settings.restart_all_updated_apps").into(),
            trf!("rust_settings.msg", stale_count = stale_count),
            Cmd::WinRustRestartAll,
        ));
    }

    rows.push(head(if stale_count > 0 {
        tr!("rust_settings.installed_components_click_an_app_to_res")
    } else {
        tr!("rust_settings.installed_components")
    }));

    let checked_any = if dev_mode { !dev_st.note.is_empty() } else { st.latest.is_some() || !st.note.is_empty() };
    if statuses.is_empty() {
        rows.push(Row::Info(tr!("rust_settings.components").into(), tr!("rust_settings.none_found_2").into()));
    } else {
        for (id, label, cs) in statuses {
            match cs {
                winrust_common::install::CompState::RestartNeeded if !st.busy => {
                    rows.push(Row::Item(
                        label.into(),
                        tr!("rust_settings.restart_needed").into(),
                        Cmd::WinRustRestart(id),
                    ));
                }
                winrust_common::install::CompState::RestartNeeded => {
                    rows.push(Row::Info(label.into(), tr!("rust_settings.restarting").into()));
                }
                winrust_common::install::CompState::UpdateAvailable => {
                    rows.push(Row::Info(label.into(), tr!("rust_settings.update_available_2").into()));
                }
                winrust_common::install::CompState::UpToDate if !checked_any => {
                    rows.push(Row::Info(label.into(), tr!("rust_settings.installed").into()));
                }
                winrust_common::install::CompState::UpToDate => {
                    rows.push(Row::Info(label.into(), tr!("rust_settings.up_to_date_4").into()));
                }
            }
        }
    }
    if !dev_mode {
        rows.extend(super::winrust_channel_io::winrust_dev_rows());
    }
    rows
}

pub(crate) fn winrust_version() -> String {
    winrust_common::install::installed_version().unwrap_or_else(|| "-".into())
}

pub(crate) fn winrust_autoupdate_on() -> Option<bool> {
    winrust_common::install::autoupdate_state()
}

pub(crate) fn set_winrust_autoupdate(on: bool) {
    run_winrust(if on { "autoupdate on" } else { "autoupdate off" });
}

pub(crate) fn winrust_notify_only_on() -> Option<bool> {
    winrust_common::install::self_exe().is_file().then(winrust_common::install::notify_only_enabled)
}

pub(crate) fn set_winrust_notify_only(on: bool) {
    run_winrust(if on { "autoupdate notify on" } else { "autoupdate notify off" });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_latest_version_accepts_only_valid_newer_or_unknown_cur() {
        use winrust_common::install::UpdateChannel::{Developer, Stable};
        assert_eq!(filter_latest_version_for(Some("v0.9.0".into()), Some("v0.8.9"), None, Stable).as_deref(), Some("v0.9.0"));
        assert_eq!(filter_latest_version_for(Some("0.10.0".into()), Some("0.9.9"), None, Stable).as_deref(), Some("0.10.0"));
        assert_eq!(filter_latest_version_for(Some("v0.8.9".into()), Some("v0.8.9"), None, Stable), None);
        assert_eq!(filter_latest_version_for(Some("v0.8.8".into()), Some("v0.8.9"), None, Stable), None);
        assert_eq!(filter_latest_version_for(Some("v0.9.0".into()), None, None, Stable).as_deref(), Some("v0.9.0"));
        assert_eq!(filter_latest_version_for(Some("0.9.0".into()), Some("-"), None, Stable).as_deref(), Some("0.9.0"));
        assert_eq!(filter_latest_version_for(None, Some("v0.8.9"), None, Stable), None);
        assert_eq!(filter_latest_version_for(Some("v0.9.0".into()), Some("v0.8.9"), None, Developer), None);
        assert_eq!(filter_latest_with_wait(Some("v0.8.9".into()), Some("v0.8.8"), Some("v0.8.9")), None);
        assert_eq!(filter_latest_with_wait(Some("v0.8.10".into()), Some("v0.8.8"), Some("v0.8.9")).as_deref(), Some("v0.8.10"));
    }

    #[test]
    fn filter_latest_version_rejects_malformed_and_injected_values() {
        use winrust_common::install::UpdateChannel::Stable;
        for bad in [
            "",
            "v9.9.9 --lang=en",
            "--lang=en",
            " v0.9.0",
            "v0.9.0 ",
            "\"v0.9.0\"",
            "v0.9.0\0",
            "v0.9.0\n",
            "v+0.9.0",
            "arbitrary text",
        ] {
            assert_eq!(filter_latest_version_for(Some(bad.into()), Some("v0.8.9"), None, Stable), None, "installed Some: {bad:?}");
            assert_eq!(filter_latest_version_for(Some(bad.into()), None, None, Stable), None, "installed None: {bad:?}");
        }
    }
}

