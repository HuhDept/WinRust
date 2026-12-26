//! Read-only Stable baseline lookup and allowlisted external link / folder launchers for Developer updates.
use super::*;
use winrust_common::dev_updates::is_valid_commit_sha;
use winrust_common::dialog::{DialogSpec, DialogTheme, ask_with_theme};

pub(super) const GIT_DOWNLOAD_URL: &str = "https://git-scm.com/download/win";

/// Resolves the live `rust-settings` theme, Aurora backdrop, custom accent, and corners for modal dialogs.
pub(super) fn settings_dialog_theme() -> DialogTheme {
    crate::glass::reload_aurora();
    let t = crate::draw::theme();
    let st = winrust_common::style::style();
    DialogTheme {
        bg: t.bg, card: t.card, sep: t.sep, hover: t.hover, accent: t.accent,
        fg: t.fg, dim: t.dim, light: t.light, square: t.square, glass: t.glass,
        glows: st.glows(), accent_primary_buttons: true,
        use_style_backdrop: matches!(st, winrust_common::style::Style::Road | winrust_common::style::Style::Ruby | winrust_common::style::Style::Terminal | winrust_common::style::Style::Win98),
    }
}

pub(super) fn ask_settings(owner: HWND, spec: &DialogSpec) -> i32 {
    ask_with_theme(owner, spec, Some(settings_dialog_theme()))
}

pub(super) fn pending_note() -> String {
    t!("Обновление плагинов не завершено — повторите без повторной загрузки.", "Plugin refresh incomplete — retry without downloading again.", tw: "外掛程式重新整理尚未完成，請直接重試（無需重新下載）。").into()
}

pub(super) fn stale_notice_note() -> String {
    t!("Канал обновлён до Stable — уведомление канала разработчика больше не активно.", "Update channel is now Stable — this developer notification is no longer active.", tw: "更新頻道目前已設為穩定版，此開發者通知已不再生效。").into()
}

pub(super) fn dev_action_rows(st: &super::winrust_channel::DevUiState, pending: bool) -> Vec<Row> {
    let mut rows = Vec::new();
    if !st.busy {
        if pending {
            rows.push(Row::Item(t!("Повторить обновление плагинов", "Retry plugin refresh", tw: "重試重新整理外掛程式").into(), String::new(), Cmd::WinRustDevRetry));
        }
        if let Some(b) = &st.available {
            let short = b.short_sha();
            rows.push(Row::Item(tf!("Скачать сборку (Commit {short})", "Download build (Commit {short})", tw: "下載建置 (Commit {short})"), String::new(), Cmd::WinRustDevDownload));
            rows.push(Row::Item(tf!("Открыть коммит {short} на GitHub", "Open commit {short} on GitHub", tw: "在 GitHub 開啟 commit {short}"), String::new(), Cmd::WinRustDevOpenUrl(b.commit_url())));
        }
        if st.needs_git {
            rows.push(Row::Item(t!("Скачать Git for Windows", "Download Git for Windows", tw: "下載 Git for Windows").into(), String::new(), Cmd::WinRustDevOpenUrl(GIT_DOWNLOAD_URL.into())));
        }
        if let Some(dir) = st.downloaded_zip.as_deref().and_then(|p| p.parent()) {
            rows.push(Row::Item(t!("Открыть папку загрузок", "Open download folder", tw: "開啟下載資料夾").into(), String::new(), Cmd::WinRustDevOpenFolder(dir.to_string_lossy().into_owned())));
        }
    }
    rows
}

pub(super) fn is_allowed_external_url(url: &str) -> bool {
    url == GIT_DOWNLOAD_URL
        || url.strip_prefix("https://github.com/HuhDept/WinRust/commit/").is_some_and(is_valid_commit_sha)
}

pub(crate) fn open_dev_url(url: &str) {
    if !is_allowed_external_url(url) {
        return;
    }
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(), wide("open").as_ptr(), wide(url).as_ptr(),
            std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL,
        );
    }
}

pub(crate) fn open_dev_folder(dir: &str) {
    if !std::path::Path::new(dir).is_dir() {
        return;
    }
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(), wide("open").as_ptr(), wide(dir).as_ptr(),
            std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL,
        );
    }
}

/// Fetches the latest Stable manifest version without modifying `update-state.txt`.
pub(super) fn resolve_latest_stable_readonly() -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let url = format!("{}/latest/download/manifest.txt", winrust_common::install::RELEASE_BASE);
    let out = std::process::Command::new(winrust_common::launch::system_program("curl.exe"))
        .args(["-sSL", "--retry", "1", "--max-time", "15", "-w", "\n__HTTP__%{http_code}", &url])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| winrust_common::install::friendly_update_error(&e.to_string()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let (body, code) = stdout.rsplit_once("\n__HTTP__").map_or((stdout.as_ref(), 0), |(b, c)| (b, c.trim().parse::<u16>().unwrap_or(0)));
    if !out.status.success() || (code != 0 && code >= 400) {
        return Err(winrust_common::install::friendly_update_error(&format!("GitHub HTTP {code}")));
    }
    winrust_common::install::parse_manifest_version(body)
        .ok_or_else(|| t!("Не удалось определить последнюю стабильную версию.", "Could not resolve the latest Stable release.", tw: "無法取得最新的穩定版版本。").into())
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
}
