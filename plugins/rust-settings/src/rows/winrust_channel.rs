//! Developer update channel UI state, dialogs, anonymous checks, and unelevated GCM downloads in WinRust Settings.
use super::*;
use super::winrust_apply::{ElevatedErr, run_elevated_hidden};
use super::winrust_channel_io::{GIT_DOWNLOAD_URL, ask_settings, resolve_latest_stable_readonly};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use winrust_common::dev_updates::{
    Arch, AuthMode, DevBuild, DevError, SystemCmdRunner, WinHttpClient, discover_latest,
    download_and_verify, enable_dev_spec, gcm_missing_spec, gcm_signin_spec, request_token,
    stable_restore_spec,
};
use winrust_common::dialog::{BTN_PRIMARY, BTN_SECONDARY};
use winrust_common::install::{
    DevUpdateDecision, UpdateChannel, compare_dev_build, dev_downloads_dir,
    installed_dev_build, plugins_refresh_pending, read_dev_update_state, update_channel,
    write_dev_update_state,
};

#[derive(Clone, Default)]
pub(super) struct DevUiState {
    pub(super) busy: bool,
    pub(super) is_error: bool,
    pub(super) needs_git: bool,
    pub(super) available: Option<DevBuild>,
    pub(super) downloaded_zip: Option<PathBuf>,
    pub(super) note: String,
    pub(super) epoch: u64,
}

static DEV_STATE: std::sync::Mutex<Option<DevUiState>> = std::sync::Mutex::new(None);
static DEV_EPOCH: AtomicU64 = AtomicU64::new(1);

fn bump_epoch() -> u64 { DEV_EPOCH.fetch_add(1, Ordering::AcqRel) + 1 }
fn current_epoch() -> u64 { DEV_EPOCH.load(Ordering::Acquire) }
fn now_secs() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

pub(super) fn current_dev_ui() -> DevUiState {
    if let Some(st) = DEV_STATE.lock().unwrap().clone() {
        return st;
    }
    let saved = read_dev_update_state();
    DevUiState { note: saved.note, ..Default::default() }
}

pub(super) fn invalidate_dev_state() {
    bump_epoch();
    *DEV_STATE.lock().unwrap() = None;
}

/// Checks `busy` BEFORE bumping `epoch` so rapid clicks never invalidate an active worker.
fn begin_dev_check(slot: &mut Option<DevUiState>, epoch: &AtomicU64) -> Option<u64> {
    if slot.as_ref().is_some_and(|s| s.busy) {
        return None;
    }
    let ep = epoch.fetch_add(1, Ordering::AcqRel) + 1;
    *slot = Some(DevUiState {
        busy: true,
        epoch: ep,
        note: t!("Поиск сборок разработчика…", "Checking for developer builds…", tw: "正在檢查開發者建置…").into(),
        ..Default::default()
    });
    Some(ep)
}

pub(crate) fn winrust_dev_channel_on() -> Option<bool> {
    winrust_common::install::self_exe().is_file().then(|| update_channel() == UpdateChannel::Developer)
}

pub(crate) fn handle_dev_notice() {
    use winrust_common::install::DevLaunchPlan;
    match winrust_common::install::resolve_dev_action(update_channel(), plugins_refresh_pending()) {
        DevLaunchPlan::OpenDevRecovery => {
            *DEV_STATE.lock().unwrap() = Some(DevUiState { is_error: true, epoch: bump_epoch(), note: super::winrust_channel_io::pending_note(), ..Default::default() });
            ping();
        }
        DevLaunchPlan::OpenDevCheck => check_dev_builds_anon(),
        DevLaunchPlan::OpenStableUpdates => note(super::winrust_channel_io::stale_notice_note()),
    }
}

pub(crate) fn check_dev_builds_anon() {
    let ep = {
        let mut g = DEV_STATE.lock().unwrap();
        let Some(ep) = begin_dev_check(&mut g, &DEV_EPOCH) else { return };
        ep
    };
    ping();
    std::thread::spawn(move || {
        let Some(arch) = Arch::current() else {
            finish_dev_check(ep, Err(DevError::UnsupportedArch), None);
            return;
        };
        let res = discover_latest(arch, &WinHttpClient);
        let installed = installed_dev_build();
        finish_dev_check(ep, res, installed);
    });
}

fn finish_dev_check(ep: u64, res: Result<DevBuild, DevError>, installed: Option<winrust_common::install::DevBuildIdentity>) {
    if ep != current_epoch() {
        return; // discard stale result from a previous channel
    }
    let next = match res {
        Ok(b) => match compare_dev_build(installed.as_ref(), &b) {
            DevUpdateDecision::UpdateAvailable => {
                let short = b.short_sha().to_string();
                let _ = write_dev_update_state(now_secs(), Some(&b), &format!("Commit {short} available"));
                DevUiState {
                    available: Some(b),
                    epoch: ep,
                    note: tf!("Доступна сборка: Commit {short}", "Available: Commit {short}", tw: "可用建置：Commit {short}"),
                    ..Default::default()
                }
            }
            DevUpdateDecision::UpToDate | DevUpdateDecision::DowngradeRefused => {
                if plugins_refresh_pending() {
                    let _ = write_dev_update_state(now_secs(), None, "Plugin refresh pending");
                    DevUiState { is_error: true, epoch: ep, note: super::winrust_channel_io::pending_note(), ..Default::default() }
                } else {
                    let _ = write_dev_update_state(now_secs(), None, "Up to date");
                    DevUiState { epoch: ep, note: t!("Установлена последняя сборка разработчика", "Already on the latest developer build", tw: "已是最新開發者建置").into(), ..Default::default() }
                }
            }
        },
        Err(e) => {
            let msg = e.message();
            let _ = write_dev_update_state(now_secs(), None, &msg);
            DevUiState { is_error: true, needs_git: matches!(e, DevError::GitMissing | DevError::GcmMissing), epoch: ep, note: msg, ..Default::default() }
        }
    };
    *DEV_STATE.lock().unwrap() = Some(next);
    ping();
}

pub(crate) fn download_dev_build(hwnd: HWND) {
    let build = {
        let mut g = DEV_STATE.lock().unwrap();
        let Some(st) = g.as_mut() else { return };
        if st.busy { return; }
        let Some(b) = st.available.clone() else { return };
        st.busy = true;
        st.is_error = false;
        st.needs_git = false;
        st.note = t!("Проверка входа в GitHub (GCM)…", "Checking GitHub sign-in (GCM)…", tw: "正在檢查 GitHub 登入狀態 (GCM)…").into();
        b
    };
    let ep = bump_epoch();
    if let Some(st) = DEV_STATE.lock().unwrap().as_mut() { st.epoch = ep; }
    ping();
    let h = hwnd as isize;
    std::thread::spawn(move || {
        let runner = SystemCmdRunner;
        let tok = match request_token(AuthMode::ExistingOnly, &runner) {
            Ok(t) => Ok(t),
            Err(DevError::AuthRequired) => {
                if ask_settings(h as HWND, &gcm_signin_spec()) == BTN_PRIMARY {
                    request_token(AuthMode::AllowInteractive, &runner)
                } else {
                    Err(DevError::AuthCancelled)
                }
            }
            Err(e) => Err(e),
        };
        let next = match tok {
            Ok(token) => {
                if ep == current_epoch() {
                    if let Some(st) = DEV_STATE.lock().unwrap().as_mut() {
                        st.note = t!("Загрузка и проверка SHA-256 архива…", "Downloading and verifying archive SHA-256…", tw: "正在下載並驗證壓縮檔 SHA-256…").into();
                    }
                    ping();
                }
                match download_and_verify(&build, &dev_downloads_dir(), &WinHttpClient, &token) {
                    Ok(art) => DevUiState {
                        available: Some(build),
                        downloaded_zip: Some(art.zip_path),
                        epoch: ep,
                        note: t!("Архив проверен (SHA-256). Требуется ручная установка, пока dev-сборки не подписываются.", "Archive verified (SHA-256). Manual install required until dev builds are publisher-signed.", tw: "壓縮檔已驗證 (SHA-256)。在開發者建置具備發行者簽章前需手動安裝。").into(),
                        ..Default::default()
                    },
                    Err(e) => DevUiState { is_error: true, available: Some(build), epoch: ep, note: e.message(), ..Default::default() },
                }
            }
            Err(e) => {
                if matches!(e, DevError::GitMissing | DevError::GcmMissing)
                    && ask_settings(h as HWND, &gcm_missing_spec(matches!(e, DevError::GitMissing))) == BTN_PRIMARY
                {
                    super::winrust_channel_io::open_dev_url(GIT_DOWNLOAD_URL);
                }
                DevUiState {
                    is_error: !matches!(e, DevError::AuthCancelled),
                    needs_git: matches!(e, DevError::GitMissing | DevError::GcmMissing),
                    available: Some(build),
                    epoch: ep,
                    note: e.message(),
                    ..Default::default()
                }
            },
        };
        if ep == current_epoch() {
            *DEV_STATE.lock().unwrap() = Some(next);
            ping();
        }
    });
}

pub(crate) fn toggle_dev_channel(hwnd: HWND) {
    let exe = winrust_common::install::self_exe();
    if !exe.is_file() { return; }
    let currently_dev = update_channel() == UpdateChannel::Developer;
    if !currently_dev {
        if ask_settings(hwnd, &enable_dev_spec()) != BTN_PRIMARY {
            return;
        }
        super::winrust_updates::clear_wr_check();
        invalidate_dev_state();
        std::thread::spawn(move || {
            if matches!(run_elevated_hidden(&exe, "autoupdate channel dev"), Ok(0)) {
                check_dev_builds_anon();
            }
            ping();
        });
        return;
    }
    if installed_dev_build().is_none() {
        super::winrust_updates::clear_wr_check();
        invalidate_dev_state();
        std::thread::spawn(move || { let _ = run_elevated_hidden(&exe, "autoupdate channel stable"); ping(); });
        return;
    }
    let h = hwnd as isize;
    std::thread::spawn(move || {
        let stable_ver = match resolve_latest_stable_readonly() {
            Ok(v) => v,
            Err(e) => {
                *DEV_STATE.lock().unwrap() = Some(DevUiState { is_error: true, epoch: current_epoch(), note: e, ..Default::default() });
                ping();
                return;
            }
        };
        let args = match ask_settings(h as HWND, &stable_restore_spec(&stable_ver)) {
            BTN_PRIMARY => format!("autoupdate return-stable {stable_ver}"),
            BTN_SECONDARY => format!("autoupdate channel wait-stable {stable_ver}"),
            _ => return,
        };
        super::winrust_updates::clear_wr_check();
        bump_epoch();
        *DEV_STATE.lock().unwrap() = Some(DevUiState { busy: true, epoch: current_epoch(), note: t!("Переключение канала…", "Switching channel…", tw: "正在切換頻道…").into(), ..Default::default() });
        ping();
        let res = run_elevated_hidden(&exe, &args);
        let next = match res {
            Ok(0) => DevUiState { epoch: current_epoch(), note: t!("Канал обновлён.", "Channel updated.", tw: "已更新頻道設定。").into(), ..Default::default() },
            Err(ElevatedErr::Canceled) => DevUiState { epoch: current_epoch(), note: t!("Переключение отменено.", "Channel change canceled.", tw: "已取消切換頻道。").into(), ..Default::default() },
            _ => DevUiState { is_error: true, epoch: current_epoch(), note: t!("Не удалось переключить канал.", "Could not switch update channel.", tw: "無法切換更新頻道。").into(), ..Default::default() },
        };
        *DEV_STATE.lock().unwrap() = Some(next);
        ping();
    });
}

pub(crate) fn retry_dev_plugin_refresh() {
    let exe = winrust_common::install::self_exe();
    if !exe.is_file() { return; }
    let ep = bump_epoch();
    *DEV_STATE.lock().unwrap() = Some(DevUiState { busy: true, epoch: ep, note: t!("Повторное обновление плагинов…", "Retrying plugin refresh…", tw: "正在重試重新整理外掛程式…").into(), ..Default::default() });
    ping();
    std::thread::spawn(move || {
        let res = run_elevated_hidden(&exe, "autoupdate apply");
        let next = match (res, plugins_refresh_pending()) {
            (Ok(0), false) => {
                let _ = write_dev_update_state(now_secs(), None, "Up to date");
                DevUiState { epoch: ep, note: t!("Плагины обновлены.", "Plugins refreshed.", tw: "外掛程式已重新整理。").into(), ..Default::default() }
            }
            (Err(ElevatedErr::Canceled), _) => DevUiState { is_error: true, epoch: ep, note: t!("Повтор отменён. Обновление плагинов всё ещё не завершено.", "Retry canceled. Plugin refresh is still incomplete.", tw: "已取消重試，外掛程式重新整理仍未完成。").into(), ..Default::default() },
            _ => DevUiState { is_error: true, epoch: ep, note: t!("Обновление плагинов не завершено — повторите попытку.", "Plugin refresh is still incomplete — retry again.", tw: "外掛程式重新整理仍未完成，請再試一次。").into(), ..Default::default() },
        };
        if ep == current_epoch() { *DEV_STATE.lock().unwrap() = Some(next); ping(); }
    });
}

pub(super) fn winrust_dev_rows() -> Vec<Row> {
    let mut rows = vec![
        Row::Header(t!("Канал разработчика", "Developer", tw: "開發者").into()),
        Row::Switch(t!("Получать сборки разработчика", "Receive developer builds", tw: "接收開發者建置").into(), winrust_dev_channel_on, Op::WinRustDevChannel),
    ];
    if update_channel() == UpdateChannel::Developer {
        return rows; // status and actions are shown in the primary update controls
    }
    let st = current_dev_ui();
    let pending = plugins_refresh_pending();
    if !(installed_dev_build().is_some() || pending || st.needs_git || st.downloaded_zip.is_some()) {
        return rows;
    }
    let note = if pending && (st.note.is_empty() || winrust_common::install::is_up_to_date(&st.note)) { super::winrust_channel_io::pending_note() } else { st.note.clone() };
    if !note.is_empty() { rows.push(Row::Info(t!("Сборка main", "Main build", tw: "main 建置").into(), note)); }
    rows.extend(super::winrust_channel_io::dev_action_rows(&st, pending));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rapid_repeated_dev_checks_do_not_invalidate_active_worker() {
        let mut slot = None;
        let epoch = AtomicU64::new(1);
        let ep1 = begin_dev_check(&mut slot, &epoch).expect("first starts");
        assert_eq!(begin_dev_check(&mut slot, &epoch), None, "second ignored while busy");
        assert_eq!(epoch.load(Ordering::Acquire), ep1, "epoch must not advance while busy");
        assert_eq!(slot.as_ref().map(|s| (s.busy, s.epoch)), Some((true, ep1)));
    }
}
