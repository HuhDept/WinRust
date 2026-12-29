//! Read-only Stable baseline lookup and allowlisted external link / folder launchers for Developer updates.
use super::*;
use winrust_common::dev_updates::is_valid_commit_sha;
use winrust_common::dialog::{BTN_CANCEL, DialogSpec, DialogTheme, ask_with_theme};
use std::sync::{Mutex, atomic::{AtomicBool, Ordering}, mpsc};

pub(super) const GIT_DOWNLOAD_URL: &str = "https://git-scm.com/download/win";

static CHANNEL_OP_BUSY: AtomicBool = AtomicBool::new(false);

/// RAII guard preventing overlapping channel transitions, downloads, and plugin refresh retries.
pub(super) struct ChannelOpGuard<'a>(&'a AtomicBool);
impl<'a> ChannelOpGuard<'a> {
    pub(super) fn try_acquire(flag: &'a AtomicBool) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| Self(flag))
    }
}
impl Drop for ChannelOpGuard<'_> {
    fn drop(&mut self) { self.0.store(false, Ordering::Release); }
}

pub(super) fn begin_channel_op() -> Option<ChannelOpGuard<'static>> { ChannelOpGuard::try_acquire(&CHANNEL_OP_BUSY) }
pub(super) fn channel_op_busy() -> bool { CHANNEL_OP_BUSY.load(Ordering::Acquire) }

struct AskReq { spec: DialogSpec, tx: mpsc::Sender<i32> }
static ASK_QUEUE: Mutex<(bool, Vec<AskReq>)> = Mutex::new((false, Vec::new()));

fn enqueue_ask(q: &Mutex<(bool, Vec<AskReq>)>, spec: DialogSpec) -> Option<mpsc::Receiver<i32>> {
    let mut g = q.lock().unwrap();
    if g.0 { return None; }
    let (tx, rx) = mpsc::channel();
    g.1.push(AskReq { spec, tx });
    Some(rx)
}

fn close_ask_queue(q: &Mutex<(bool, Vec<AskReq>)>) -> Vec<AskReq> {
    let mut g = q.lock().unwrap();
    g.0 = true;
    std::mem::take(&mut g.1)
}

/// Shows a themed Settings dialog on the UI thread so modal ownership stays same-thread and deadlock-free.
pub(super) fn ask_settings_from_worker(owner: HWND, spec: DialogSpec) -> i32 {
    unsafe {
        if owner.is_null() || IsWindow(owner) == 0 { return BTN_CANCEL; }
        let same_thread = GetWindowThreadProcessId(owner, std::ptr::null_mut()) == windows_sys::Win32::System::Threading::GetCurrentThreadId();
        if same_thread { return ask_settings(owner, &spec); }
        let Some(rx) = enqueue_ask(&ASK_QUEUE, spec) else { return BTN_CANCEL };
        if PostMessageW(owner, WM_ASK_DIALOG, 0, 0) == 0 {
            let _ = close_ask_queue_pop(&ASK_QUEUE);
            return BTN_CANCEL;
        }
        rx.recv().unwrap_or(BTN_CANCEL)
    }
}

fn close_ask_queue_pop(q: &Mutex<(bool, Vec<AskReq>)>) -> Vec<AskReq> {
    let mut g = q.lock().unwrap();
    std::mem::take(&mut g.1)
}

pub(crate) fn handle_ask_dialog(hwnd: HWND) {
    let reqs = close_ask_queue_pop(&ASK_QUEUE);
    for req in reqs {
        let ans = ask_settings(hwnd, &req.spec);
        let _ = req.tx.send(ans);
    }
}

pub(crate) fn drain_ask_dialogs() {
    for req in close_ask_queue(&ASK_QUEUE) {
        let _ = req.tx.send(BTN_CANCEL);
    }
}

/// Resolves the live `rust-settings` theme, Aurora backdrop, custom accent, and corners for modal dialogs.
pub(super) fn settings_dialog_theme() -> DialogTheme {
    crate::glass::reload_aurora();
    let t = crate::draw::theme();
    let resolved = winrust_common::style::resolved();
    let glows = match resolved.backdrop { winrust_common::style::BackdropKind::TintedGlows(g) => Some(g), _ => None };
    DialogTheme {
        bg: t.bg, card: t.card, sep: t.sep, hover: t.hover, accent: t.accent,
        fg: t.fg, dim: t.dim, light: t.light, square: t.square, glass: t.glass,
        glows, accent_primary_buttons: true,
        use_style_backdrop: crate::glass::use_style_backdrop(resolved.backdrop),
    }
}

pub(super) fn ask_settings(owner: HWND, spec: &DialogSpec) -> i32 {
    ask_with_theme(owner, spec, Some(settings_dialog_theme()))
}

pub(super) fn pending_note() -> String {
    tr!("rust_settings.plugin_refresh_incomplete_retry_without").into()
}

pub(super) fn stale_notice_note() -> String {
    tr!("rust_settings.update_channel_is_now_stable_this_develo").into()
}

pub(super) fn winrust_dev_rows() -> Vec<Row> {
    use winrust_common::install::{UpdateChannel, installed_dev_build, plugins_refresh_pending, update_channel};
    let mut rows = vec![
        Row::Header(tr!("rust_settings.developer").into()),
        Row::Switch(tr!("rust_settings.receive_developer_builds").into(), super::winrust_channel::winrust_dev_channel_on, Op::WinRustDevChannel),
    ];
    if update_channel() == UpdateChannel::Developer {
        return rows; // status and actions are shown in the primary update controls
    }
    let st = super::winrust_channel::current_dev_ui();
    let pending = plugins_refresh_pending();
    if !(installed_dev_build().is_some() || pending || st.needs_git || st.downloaded_zip.is_some()) {
        return rows;
    }
    let note = if pending && (st.note.is_empty() || winrust_common::install::is_up_to_date(&st.note)) { pending_note() } else { st.note.clone() };
    if !note.is_empty() { rows.push(Row::Info(tr!("rust_settings.main_build").into(), note)); }
    rows.extend(dev_action_rows(&st, pending));
    rows
}

pub(super) fn dev_action_rows(st: &super::winrust_channel::DevUiState, pending: bool) -> Vec<Row> {
    let mut rows = Vec::new();
    if !st.busy && !channel_op_busy() {
        if pending {
            rows.push(Row::Item(tr!("rust_settings.retry_plugin_refresh").into(), String::new(), Cmd::WinRustDevRetry));
        }
        if let Some(b) = &st.available {
            let short = b.short_sha();
            rows.push(Row::Item(trf!("rust_settings.download_build_commit", short = short), String::new(), Cmd::WinRustDevDownload));
            rows.push(Row::Item(trf!("rust_settings.open_commit_on_github", short = short), String::new(), Cmd::WinRustDevOpenUrl(b.commit_url())));
        }
        if st.needs_git {
            rows.push(Row::Item(tr!("rust_settings.download_git_for_windows").into(), String::new(), Cmd::WinRustDevOpenUrl(GIT_DOWNLOAD_URL.into())));
        }
        if let Some(dir) = st.downloaded_zip.as_deref().and_then(|p| p.parent()) {
            rows.push(Row::Item(tr!("rust_settings.open_download_folder").into(), String::new(), Cmd::WinRustDevOpenFolder(dir.to_string_lossy().into_owned())));
        }
    }
    rows
}

pub(super) fn is_allowed_external_url(url: &str) -> bool {
    url == GIT_DOWNLOAD_URL
        || url.strip_prefix("https://github.com/HuhDept/WinRust/commit/").is_some_and(is_valid_commit_sha)
}

pub(crate) fn open_dev_url(url: &str) {
    if is_allowed_external_url(url) {
        let _ = winrust_common::launch::url(url);
    }
}

pub(crate) fn open_dev_folder(dir: &str) {
    if !std::path::Path::new(dir).is_dir() {
        return;
    }
    // Keep ShellExecuteW for verified local folders so names ending in `.exe`/`.cmd` are not misclassified as programs.
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(), wide("open").as_ptr(), wide(dir).as_ptr(),
            std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL,
        );
    }
}

/// Fetches the latest Stable manifest version without modifying `update-state.txt`.
pub(super) fn resolve_latest_stable_readonly() -> Result<String, String> {
    winrust_common::install::latest_stable_version()
}

pub(super) fn retry_elevation_target<'a>(self_exe: &'a std::path::Path, current_exe: &'a std::path::Path, has_pending_stable: bool) -> (&'a std::path::Path, &'static str) {
    if has_pending_stable { (current_exe, "--retry-plugin-refresh") } else { (self_exe, "autoupdate apply") }
}

/// Elevated helper invoked by Settings when `pending-stable.txt` exists so pre-change Stable
/// launchers that never write `plugins-build.txt` still finalize markers and registry state offline.
pub(crate) fn run_retry_plugin_refresh_cli() -> i32 {
    use std::os::windows::process::CommandExt;
    use winrust_common::install::{clear_wait_baseline_reg, home, persist_stable_channel_reg, retry_installed_apply_in, self_exe};
    if !winrust_common::launch::elevated() {
        return 1;
    }
    let Ok(me) = std::env::current_exe() else {
        return 1;
    };
    let target = self_exe();
    let res = retry_installed_apply_in(
        &me,
        &target,
        &home(),
        |exe, args| {
            let o = std::process::Command::new(exe).args(args).creation_flags(0x0800_0000).output().map_err(|e| format!("autoupdate apply: {e}"))?;
            let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            if o.status.success() { Ok(out) } else if !err.is_empty() { Err(err) } else if !out.is_empty() { Err(out) } else { Err(format!("autoupdate apply: exit {}", o.status)) }
        },
        persist_stable_channel_reg,
        clear_wait_baseline_reg,
    );
    if res.is_ok() { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::is_allowed_external_url;

    #[test]
    fn external_url_allowlist_permits_only_commit_and_git_download() {
        assert!(is_allowed_external_url(super::GIT_DOWNLOAD_URL));
        assert!(is_allowed_external_url("https://github.com/HuhDept/WinRust/commit/d1ccf226a3407f1a6f8c5e27cb175f7d9c777b5a"));
        assert!(!is_allowed_external_url("https://github.com/HuhDept/WinRust/commit/bad"));
        assert!(!is_allowed_external_url("https://evil.example/payload.exe"));
    }

    #[test]
    fn retry_elevation_target_uses_settings_helper_when_pending_stable_exists() {
        let winrust = std::path::Path::new(r"C:\Program Files\WinRust\WinRust.exe");
        let settings = std::path::Path::new(r"C:\Program Files\rust-settings\rust-settings.exe");
        assert_eq!(super::retry_elevation_target(winrust, settings, true), (settings, "--retry-plugin-refresh"));
        assert_eq!(super::retry_elevation_target(winrust, settings, false), (winrust, "autoupdate apply"));
    }

    #[test]
    fn channel_op_guard_blocks_overlap_and_releases_on_drop_and_panic() {
        use std::sync::atomic::AtomicBool;
        let flag = AtomicBool::new(false);
        let g1 = super::ChannelOpGuard::try_acquire(&flag).expect("first acquires");
        assert!(super::ChannelOpGuard::try_acquire(&flag).is_none(), "second blocked while held");
        drop(g1);
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _g2 = super::ChannelOpGuard::try_acquire(&flag).expect("re-acquires after drop");
            panic!("simulated exit");
        }));
        assert!(res.is_err());
        assert!(super::ChannelOpGuard::try_acquire(&flag).is_some(), "released after panic unwind");
    }

    #[test]
    fn ask_queue_cancels_pending_and_rejects_after_close() {
        let q = std::sync::Mutex::new((false, Vec::new()));
        let rx = super::enqueue_ask(&q, winrust_common::dev_updates::enable_dev_spec()).expect("queued");
        for req in super::close_ask_queue(&q) {
            let _ = req.tx.send(winrust_common::dialog::BTN_CANCEL);
        }
        assert_eq!(rx.recv().unwrap(), winrust_common::dialog::BTN_CANCEL);
        assert!(super::enqueue_ask(&q, winrust_common::dev_updates::enable_dev_spec()).is_none());
    }
}
