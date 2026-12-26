//! Developer update channel row, confirmation dialogs, and anonymous checks in standalone WinRust Updater.
use super::layout::*;
use crate::*;
use i18n::dev_updates::{DevBuild, enable_dev_spec, is_valid_commit_sha, stable_restore_spec};
use i18n::dialog::{BTN_PRIMARY, BTN_SECONDARY, ask};
use i18n::install::{UpdateChannel, installed_dev_build, update_channel};
use std::sync::{Arc, Mutex};

pub(super) fn row_dev() -> Box4 { [24.0, 232.0, UW_W - 24.0, 276.0] }
thread_local! {
    static VER_LINK_BOX: Cell<Box4> = const { Cell::new([0.0; 4]) };
}
pub(super) fn header_ver_box() -> Box4 { VER_LINK_BOX.get() }
pub(super) unsafe fn set_header_ver_box(dc: HDC, ver_line: &str, label: &str, b: Box4, size: f32) {
    let Some(pos) = ver_line.find(label).filter(|_| installed_dev_build().is_some()) else {
        VER_LINK_BOX.set([0.0; 4]);
        return;
    };
    let prefix = &ver_line[..pos + label.len()];
    let f = CreateFontW(-px(size), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(winrust_common::style::sans_face()).as_ptr());
    let of = SelectObject(dc, f);
    let mut r = RECT::default();
    DrawTextW(dc, wide(prefix).as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(dc, of);
    DeleteObject(f);
    let right = (b[0] + r.right as f32 / SCALE.get().max(0.01)).min(b[2]);
    VER_LINK_BOX.set([b[0], b[1], right, b[3]]);
}

pub(super) fn is_allowed_url(url: &str) -> bool {
    url == "https://git-scm.com/download/win"
        || url.strip_prefix("https://github.com/HuhDept/WinRust/commit/").is_some_and(is_valid_commit_sha)
        || url.strip_prefix("https://github.com/HuhDept/WinRust/actions/runs/").is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
}

pub(super) fn open_allowed_url(url: &str) {
    if !is_allowed_url(url) {
        return;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(hwnd: HWND, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize;
    }
    unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), 1) };
}

pub(super) fn installed_label() -> String {
    match installed_dev_build() {
        Some(dev) => dev.display_label(),
        None => update::tracked_version(),
    }
}

pub(super) fn open_installed_commit() {
    if let Some(dev) = installed_dev_build() {
        open_allowed_url(&dev.commit_url());
    }
}

pub(super) fn retry_label() -> &'static str {
    t!("Повторить", "Retry refresh", tw: "重試重新整理")
}

pub(super) fn pending_status(dev: Option<&i18n::install::DevBuildIdentity>) -> String {
    match dev {
        Some(id) => {
            let short = id.short_sha();
            tf!("Обновление плагинов для Commit {short} не завершено. Нажмите «Повторить», чтобы завершить без загрузки.", "Plugin refresh incomplete for Commit {short}. Click Retry refresh to finish from the installed build.", tw: "Commit {short} 的外掛程式重新整理尚未完成。請按一下「重試重新整理」以直接完成（無需重新下載）。")
        }
        None => t!("Обновление плагинов не завершено. Нажмите «Повторить», чтобы завершить без загрузки.", "Plugin refresh incomplete. Click Retry refresh to finish from the installed build.", tw: "外掛程式重新整理尚未完成。請按一下「重試重新整理」以直接完成（無需重新下載）。").into(),
    }
}

pub(super) fn spawn_dev_check(hwnd: HWND, st: Arc<Mutex<State>>) {
    let ep = {
        let mut s = st.lock().unwrap();
        if s.busy { return; }
        s.busy = true;
        s.has_error = false;
        s.prog_active = false;
        s.epoch = s.epoch.wrapping_add(1);
        s.status = t!("Поиск сборок разработчика…", "Checking for developer builds…", tw: "正在檢查開發者建置…").into();
        s.epoch
    };
    let h = hwnd as isize;
    unsafe { InvalidateRect(hwnd, null(), 0) };
    thread::spawn(move || {
        let res = update::probe_dev_outcome();
        let saved = i18n::install::read_dev_update_state();
        let mut s = st.lock().unwrap();
        if s.epoch != ep { return; }
        s.busy = false;
        s.checked = saved.checked;
        match res {
            Ok(update::DevProbeOutcome::UpdateAvailable(b)) => {
                let short = b.short_sha().to_string();
                s.dev_build = Some(b);
                s.retry_refresh = false;
                s.latest = Some(format!("Commit {short}"));
                s.has_error = false;
                s.status = tf!("Доступна сборка Commit {short}. Для загрузки используйте WinRust Settings (без прав администратора) или GitHub Actions.", "Available: Commit {short}. Download in unelevated WinRust Settings or via GitHub Actions.", tw: "可用建置：Commit {short}。請於一般權限的 WinRust 設定或 GitHub Actions 下載。");
            }
            Ok(update::DevProbeOutcome::RefreshPending(id)) => {
                s.dev_build = None;
                s.retry_refresh = true;
                s.latest = Some(retry_label().into());
                s.has_error = true;
                s.status = pending_status(id.as_ref());
            }
            Ok(update::DevProbeOutcome::UpToDate) => {
                s.dev_build = None;
                s.retry_refresh = false;
                s.latest = None;
                s.has_error = false;
                s.status = t!("Установлена последняя сборка разработчика", "Already on the latest developer build", tw: "已是最新開發者建置").into();
            }
            Err(e) => {
                let pending = i18n::install::plugins_refresh_pending();
                s.retry_refresh = pending;
                s.latest = pending.then(|| retry_label().into());
                s.has_error = true;
                s.status = if pending {
                    format!("{} ({})", pending_status(installed_dev_build().as_ref()), e.message())
                } else {
                    e.message()
                };
            }
        }
        drop(s);
        super::workers::post(h);
    });
}

pub(super) fn spawn_retry_refresh(hwnd: HWND, st: Arc<Mutex<State>>) {
    let ep = {
        let mut s = st.lock().unwrap();
        if s.busy { return; }
        s.busy = true;
        s.has_error = false;
        s.epoch = s.epoch.wrapping_add(1);
        s.status = t!("Повторное обновление плагинов…", "Retrying plugin refresh…", tw: "正在重試重新整理外掛程式…").into();
        s.epoch
    };
    let h = hwnd as isize;
    unsafe { InvalidateRect(hwnd, null(), 0) };
    thread::spawn(move || {
        let res = update::retry_plugin_refresh();
        let pending = i18n::install::plugins_refresh_pending();
        let mut s = st.lock().unwrap();
        if s.epoch != ep { return; }
        s.busy = false;
        if res.is_ok() && !pending {
            s.retry_refresh = false;
            s.latest = None;
            s.has_error = false;
            s.status = t!("Плагины обновлены.", "Plugins refreshed.", tw: "外掛程式已重新整理。").into();
        } else {
            s.retry_refresh = true;
            s.latest = Some(retry_label().into());
            s.has_error = true;
            s.status = res.err().map(|e| i18n::install::friendly_update_error(&e)).unwrap_or_else(|| t!("Обновление плагинов не завершено.", "Plugin refresh is still incomplete.", tw: "外掛程式重新整理仍未完成。").into());
        }
        drop(s);
        super::workers::post(h);
    });
}

pub(super) fn handle_dev_action(build: &DevBuild) {
    // WinRust Updater.exe runs elevated (requireAdministrator); never bypass fail-closed GCM checks.
    open_allowed_url(&build.run_url());
}

fn reset_channel_state(s: &mut State, r: Result<String, String>) -> bool {
    s.epoch = s.epoch.wrapping_add(1);
    s.dev_on = update_channel() == UpdateChannel::Developer;
    s.dev_build = None;
    let pending = i18n::install::plugins_refresh_pending();
    s.retry_refresh = pending;
    if pending {
        s.latest = Some(retry_label().into());
        s.has_error = true;
        s.status = match r {
            Ok(_) => pending_status(installed_dev_build().as_ref()),
            Err(e) => format!("{} ({})", pending_status(installed_dev_build().as_ref()), i18n::install::friendly_update_error(&e)),
        };
    } else {
        s.latest = None;
        s.has_error = r.is_err();
        s.status = match r { Ok(m) => m, Err(e) => i18n::install::friendly_update_error(&e) };
    }
    pending
}

pub(super) fn handle_dev_toggle(hwnd: HWND, st: Arc<Mutex<State>>) {
    let currently_dev = update_channel() == UpdateChannel::Developer;
    if !currently_dev {
        if ask(hwnd, &enable_dev_spec()) != BTN_PRIMARY {
            return;
        }
        let r = update::set_channel(UpdateChannel::Developer);
        let mut s = st.lock().unwrap();
        let pending = reset_channel_state(&mut s, r);
        let ok = s.dev_on;
        drop(s);
        unsafe { InvalidateRect(hwnd, null(), 0) };
        if ok && !pending {
            spawn_dev_check(hwnd, st);
        }
        return;
    }
    if installed_dev_build().is_none() {
        let r = update::set_channel(UpdateChannel::Stable);
        let mut s = st.lock().unwrap();
        reset_channel_state(&mut s, r);
        drop(s);
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    let h = hwnd as isize;
    thread::spawn(move || {
        let stable_ver = match update::probe_stable_version_readonly() {
            Ok(v) => v,
            Err(e) => {
                let mut s = st.lock().unwrap();
                s.has_error = true;
                s.status = e;
                drop(s);
                super::workers::post(h);
                return;
            }
        };
        let res = match ask(h as HWND, &stable_restore_spec(&stable_ver)) {
            BTN_PRIMARY => update::return_to_stable(&stable_ver),
            BTN_SECONDARY => update::wait_for_next_stable(&stable_ver),
            _ => return,
        };
        let mut s = st.lock().unwrap();
        reset_channel_state(&mut s, res);
        drop(s);
        super::workers::post(h);
    });
}
