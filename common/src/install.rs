//! Shared WinRust installation paths and metadata (`%ProgramFiles%\WinRust`, `version.txt`, and HKLM Uninstall metadata).
use crate::t;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// The "Installed apps" entry in HKLM: WinRust can be removed from Windows Settings even when the downloaded exe is gone (#178).
pub const ARP_KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\WinRust";

/// `%ProgramFiles%\WinRust`, where the installed `WinRust.exe` and its update markers live.
pub fn home() -> PathBuf {
    PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into())).join("WinRust")
}

/// `%ProgramFiles%\WinRust\WinRust.exe`.
pub fn self_exe() -> PathBuf {
    home().join("WinRust.exe")
}

/// `%ProgramFiles%\WinRust\WinRust Updater.exe`: installed only when `rust-settings` is not installed.
pub fn updater_exe() -> PathBuf {
    home().join("WinRust Updater.exe")
}

/// `%ProgramFiles%\rust-settings\rust-settings.exe`.
pub fn settings_exe() -> PathBuf {
    PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into()))
        .join("rust-settings")
        .join("rust-settings.exe")
}

/// True when WinRust Settings is installed (in which case Settings handles updates and standalone Updater is removed).
pub fn settings_installed() -> bool {
    settings_exe().is_file()
}

/// `%ProgramFiles%\WinRust\version.txt`.
pub fn version_file() -> PathBuf {
    home().join("version.txt")
}

fn installed_version_in(home_dir: &Path, arp_display_version: Option<&str>) -> Option<String> {
    let ver_txt = fs::read_to_string(home_dir.join("version.txt")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let plug_txt = fs::read_to_string(home_dir.join("plugins.txt")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    // If WinRust.exe updated but an interrupted run left plugins on an older version, report the older plugin version
    // so the updater still offers to finish applying the release.
    if let (Some(v), Some(p)) = (&ver_txt, &plug_txt) {
        if let (Some(vv), Some(pv)) = (parse_ver(v), parse_ver(p)) {
            if pv < vv {
                return Some(p.clone());
            }
        }
    }
    if let Some(v) = ver_txt {
        return Some(v);
    }
    let v = arp_display_version?.trim();
    if v.is_empty() {
        return None;
    }
    Some(if v.starts_with('v') { v.to_string() } else { format!("v{v}") })
}

/// The installed WinRust version: `version.txt` first, falling back to the HKLM Uninstall `DisplayVersion` value.
pub fn installed_version() -> Option<String> {
    let arp = crate::reg::get_text(ARP_KEY, "DisplayVersion");
    installed_version_in(&home(), arp.as_deref())
}

/// Whether automatic updates are enabled (`HKLM\...\Uninstall\WinRust\AutoUpdate != 0`). Defaults to `true` when missing.
pub fn autoupdate_enabled() -> bool {
    crate::reg::get_dword(ARP_KEY, "AutoUpdate") != Some(0)
}

/// `%ProgramData%\WinRust\update-state.txt` (world-readable status written by `WinRust.exe autoupdate`).
pub fn update_state_file() -> PathBuf {
    PathBuf::from(std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into()))
        .join("WinRust")
        .join("update-state.txt")
}

/// Last recorded updater check state: `(last_check_unix_secs, latest_version_or_empty, last_result_note)`.
pub fn read_update_state() -> (Option<u64>, Option<String>, String) {
    let Ok(text) = fs::read_to_string(update_state_file()) else {
        return (None, None, String::new());
    };
    let (mut checked, mut latest, mut note) = (None, None, String::new());
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("checked=") {
            checked = v.trim().parse::<u64>().ok();
        } else if let Some(v) = line.strip_prefix("latest=") {
            let v = v.trim();
            latest = (!v.is_empty()).then(|| v.to_string());
        } else if let Some(v) = line.strip_prefix("note=") {
            note = v.trim().to_string();
        }
    }
    (checked, latest, note)
}

/// Writes the last updater check state under `%ProgramData%\WinRust\update-state.txt`.
pub fn write_update_state(checked_secs: u64, latest: Option<&str>, note: &str) -> std::io::Result<()> {
    let path = update_state_file();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let clean_note = note.replace(['\r', '\n'], " ");
    let body = format!("checked={checked_secs}\nlatest={}\nnote={clean_note}\n", latest.unwrap_or(""));
    fs::write(path, body)
}

/// Returns `(id, label)` for every WinRust component currently installed under `pf` (`%ProgramFiles%`).
/// Paths must match `src/install/*.rs` (`bar_dir`, `rx_dir`, `files_dir`/`FILES_EXE`, `prog_dir`, `tm_dir`,
/// `st_dir`, `ks_dir`, `pv_dir`, `wz_dir`, `wt_dir`, `db_dir`, `pu_dir`).
pub fn installed_components_in(pf: &Path) -> Vec<(&'static str, &'static str)> {
    let checks: &[(&str, &str, &str)] = &[
        ("topbar", "Taskbar (topbar)", r"topbar\topbar.exe"),
        ("rust-explorer", "Explorer replacement", r"rust-explorer\rust-explorer.exe"),
        ("rust-explorer-app", "File manager", r"winrust-files\rs-files.exe"),
        ("rust-search", "File search", r"rs-search\rs.exe"),
        ("rtaskmgr-win32", "Task Manager", r"rtaskmgr\rtaskmgr-win32.exe"),
        ("rust-settings", "Settings", r"rust-settings\rust-settings.exe"),
        ("rust-shortcuts", "Shortcuts", r"rust-shortcuts\rust-shortcuts.exe"),
        ("photoview", "Photo viewer", r"photoview\photoview.exe"),
        ("wiztree", "Disk analysis", r"winrust-disk\wiztree.exe"),
        ("wintools", "Notepad, Calculator & co.", r"wintools\wintools.exe"),
        ("debloat", "Debloat", r"debloat\debloat.exe"),
        ("purge", "Purge", r"purge\purge.exe"),
    ];
    checks
        .iter()
        .filter(|(_, _, rel)| pf.join(rel).is_file())
        .map(|(id, label, _)| (*id, *label))
        .collect()
}

/// Returns `(id, label)` for every WinRust component currently installed under `%ProgramFiles%`.
pub fn installed_components() -> Vec<(&'static str, &'static str)> {
    let pf = PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into()));
    installed_components_in(&pf)
}

/// `Some(enabled)` when `WinRust.exe` is installed under `%ProgramFiles%\WinRust`, or `None` when not installed.
pub fn autoupdate_state() -> Option<bool> {
    self_exe().is_file().then(autoupdate_enabled)
}

/// Official signed releases base URL.
pub const RELEASE_BASE: &str = "https://github.com/The-Rustceeans/WinRust/releases";

/// Parses a version string like `v0.8.7` or `0.8.7` into numeric components.
pub fn parse_ver(s: &str) -> Option<Vec<u64>> {
    let s = s.trim().strip_prefix('v').unwrap_or(s.trim());
    let parts: Option<Vec<u64>> = s.split('.').map(|p| p.parse::<u64>().ok()).collect();
    parts.filter(|v| !v.is_empty())
}

/// Extracts the release version string (e.g. `v0.8.7`) from a `manifest.txt` body.
/// Handles `winrust-manifest 1` + `version v0.8.7`, `version=v0.8.7`, and a bare `v0.8.7` line.
pub fn parse_manifest_version(text: &str) -> Option<String> {
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with("winrust-manifest") {
            continue;
        }
        if let Some(v) = l.strip_prefix("version=").or_else(|| l.strip_prefix("version ")) {
            let v = v.trim();
            if parse_ver(v).is_some() {
                return Some(if v.starts_with('v') { v.to_string() } else { format!("v{v}") });
            }
        }
        if parse_ver(l).is_some() {
            return Some(if l.starts_with('v') { l.to_string() } else { format!("v{l}") });
        }
    }
    None
}

/// Turns raw curl / HTTP / network / updater errors into concise, user-friendly messages.
pub fn friendly_update_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("429")
        || lower.contains("rate limit")
        || lower.contains("too many requests")
        || lower.contains("secondary rate")
        || (lower.contains("403") && lower.contains("github"))
        || lower.contains("returned error: 403")
    {
        return t!(
            "Ошибка обновления: превышен лимит запросов GitHub. Попробуйте позже.",
            "Update failed: GitHub rate limit reached. Please try again later.",
            ja: "更新エラー: GitHub のレート制限に達しました。しばらくしてから再試行してください。",
            pt: "Falha na atualização: limite de requisições do GitHub atingido. Tente novamente mais tarde.",
            zh: "更新失败：已达到 GitHub 请求频率限制，请稍后再试。"
        ).into();
    }
    if lower.contains("curl: (6)")
        || lower.contains("could not resolve")
        || lower.contains("no internet")
        || lower.contains("network is unreachable")
    {
        return t!(
            "Ошибка обновления: нет подключения к интернету или не найден GitHub.",
            "Update failed: No internet connection or could not reach GitHub.",
            ja: "更新エラー: インターネット接続がないか、GitHub に接続できません。",
            pt: "Falha na atualização: sem conexão com a internet ou não foi possível acessar o GitHub.",
            zh: "更新失败：没有网络连接或无法访问 GitHub。"
        ).into();
    }
    if lower.contains("curl: (28)") || lower.contains("timed out") || lower.contains("timeout") {
        return t!(
            "Ошибка обновления: время ожидания GitHub истекло. Попробуйте снова.",
            "Update failed: Connection to GitHub timed out. Please try again.",
            ja: "更新エラー: GitHub への接続がタイムアウトしました。もう一度お試しください。",
            pt: "Falha na atualização: tempo esgotado ao conectar ao GitHub. Tente novamente.",
            zh: "更新失败：连接 GitHub 超时，请重试。"
        ).into();
    }
    if lower.contains("curl: (7)") || lower.contains("failed to connect") || lower.contains("connection refused") {
        return t!(
            "Ошибка обновления: не удалось подключиться к GitHub. Проверьте сеть.",
            "Update failed: Could not connect to GitHub. Check your network and try again.",
            ja: "更新エラー: GitHub に接続できませんでした。ネットワークを確認してください。",
            pt: "Falha na atualização: não foi possível conectar ao GitHub. Verifique sua rede.",
            zh: "更新失败：无法连接到 GitHub，请检查网络。"
        ).into();
    }
    if lower.contains("502") || lower.contains("503") || lower.contains("504") || lower.contains("bad gateway") || lower.contains("service unavailable") {
        return t!(
            "Ошибка обновления: серверы GitHub временно недоступны. Попробуйте позже.",
            "Update failed: GitHub servers are temporarily unavailable. Please try again later.",
            ja: "更新エラー: GitHub サーバーが一時的に利用できません。しばらくしてから再試行してください。",
            pt: "Falha na atualização: servidores do GitHub temporariamente indisponíveis. Tente novamente mais tarde.",
            zh: "更新失败：GitHub 服务器暂时不可用，请稍后再试。"
        ).into();
    }
    if lower.contains("returned error: 404") || lower.contains("http 404") {
        return t!(
            "Ошибка обновления: файлы релиза не найдены на GitHub.",
            "Update failed: Release files were not found on GitHub (404).",
            ja: "更新エラー: GitHub 上にリリースファイルが見つかりませんでした (404)。",
            pt: "Falha na atualização: arquivos da versão não encontrados no GitHub (404).",
            zh: "更新失败：在 GitHub 上未找到发布文件 (404)。"
        ).into();
    }
    if lower.contains("access is denied") || lower.contains("os error 5") {
        return t!(
            "Ошибка обновления: нет прав доступа. Разрешите запрос UAC и попробуйте снова.",
            "Update failed: Permission denied. Approve the administrator prompt and try again.",
            ja: "更新エラー: アクセスが拒否されました。管理者プロンプトを許可して再試行してください。",
            pt: "Falha na atualização: acesso negado. Aprove a permissão de administrador e tente novamente.",
            zh: "更新失败：权限不足，请允许管理员权限提示后重试。"
        ).into();
    }
    if lower.contains("hash") || lower.contains("signature") || lower.contains("sig") {
        return t!(
            "Ошибка обновления: проверка подписи или хеша не пройдена.",
            "Update failed: Verification failed (invalid signature or file hash).",
            ja: "更新エラー: 署名またはハッシュの検証に失敗しました。",
            pt: "Falha na atualização: falha na verificação (assinatura ou hash inválido).",
            zh: "更新失败：校验失败（签名或文件哈希无效）。"
        ).into();
    }
    raw.trim().to_string()
}

/// Checks GitHub's latest release `manifest.txt` without administrator privileges.
/// Strictly read-only (for showing whether an update is available before prompting UAC).
/// Full Ed25519 signature + SHA-256 verification still runs in the elevated updater before applying anything.
pub fn check_latest_unelevated(installed_ver: &str) -> Result<Option<String>, String> {
    use std::os::windows::process::CommandExt;
    let url = format!("{RELEASE_BASE}/latest/download/manifest.txt");
    let curl = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join(r"System32\curl.exe");
    let out = std::process::Command::new(curl)
        .args(["-sSL", "--retry", "1", "--max-time", "15", "-w", "\n__HTTP__%{http_code}", &url])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| friendly_update_error(&e.to_string()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let (body, code) = match stdout.rsplit_once("\n__HTTP__") {
        Some((b, c)) => (b, c.trim().parse::<u16>().unwrap_or(0)),
        None => (stdout.as_ref(), 0),
    };
    if code == 429 || code == 403 {
        return Err(friendly_update_error(&format!("GitHub HTTP {code} rate limit")));
    }
    if code == 404 {
        return Err(friendly_update_error("HTTP 404"));
    }
    if code >= 500 {
        return Err(friendly_update_error(&format!("HTTP {code}")));
    }
    if !out.status.success() || (code != 0 && code >= 400) {
        let msg = if !stderr.trim().is_empty() { stderr.trim().to_string() } else { format!("HTTP {code} {body}") };
        return Err(friendly_update_error(&msg));
    }
    let Some(latest) = parse_manifest_version(body) else {
        return Err(friendly_update_error(if !body.trim().is_empty() { body } else { "invalid manifest response" }));
    };
    let Some(cur) = parse_ver(installed_ver) else {
        return Err(t!(
            "Версия установленного WinRust не найдена.",
            "Installed WinRust version not found.",
            ja: "インストール済み WinRust のバージョンが見つかりません。",
            pt: "Versão instalada do WinRust não encontrada.",
            zh: "未找到已安装的 WinRust 版本。"
        ).into());
    };
    let new_v = parse_ver(&latest).ok_or_else(|| format!("Invalid version: {latest}"))?;
    let newer = (new_v > cur).then_some(latest.clone());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let note = match &newer {
        Some(v) => format!("Update available: {v}"),
        None => "Up to date".into(),
    };
    let _ = write_update_state(now, newer.as_deref(), &note);
    Ok(newer)
}

/// True when the active desktop is in a fullscreen game/app, busy, or presenting (suppresses update popups).
pub fn is_fullscreen_or_busy() -> bool {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHQueryUserNotificationState(state: *mut i32) -> i32;
    }
    let mut state: i32 = 0;
    let hr = unsafe { SHQueryUserNotificationState(&mut state) };
    if hr != 0 {
        return false;
    }
    // 2 = QUNS_BUSY, 3 = QUNS_RUNNING_D3D_FULL_SCREEN, 4 = QUNS_PRESENTATION_MODE
    matches!(state, 2..=4)
}

/// Runtime status of an installed WinRust component relative to the latest check and running processes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompState {
    UpToDate,
    UpdateAvailable,
    RestartNeeded,
}

/// Returns the executable paths belonging to a component id under `%ProgramFiles%`.
pub fn component_exe_paths(id: &str) -> Vec<PathBuf> {
    let pf = PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into()));
    match id {
        "topbar" => vec![pf.join(r"topbar\topbar.exe"), pf.join(r"topbar\reshell.exe"), pf.join(r"topbar\oxid-settings.exe")],
        "rust-explorer" => vec![pf.join(r"rust-explorer\rs-shell.exe"), pf.join(r"rust-explorer\rust-explorer.exe")],
        "rust-explorer-app" => vec![pf.join(r"winrust-files\rs-files.exe")],
        "rust-search" => vec![pf.join(r"rs-search\rs-launcher.exe"), pf.join(r"rs-search\rs.exe")],
        "rtaskmgr-win32" => vec![pf.join(r"rtaskmgr\rtaskmgr-win32.exe")],
        "rust-settings" => vec![pf.join(r"rust-settings\rust-settings.exe")],
        "rust-shortcuts" => vec![pf.join(r"rust-shortcuts\rust-shortcuts.exe")],
        "photoview" => vec![pf.join(r"photoview\photoview.exe")],
        "wiztree" => vec![pf.join(r"winrust-disk\wiztree.exe")],
        "wintools" => vec![pf.join(r"wintools\wintools.exe")],
        "debloat" => vec![pf.join(r"debloat\debloat.exe")],
        "purge" => vec![pf.join(r"purge\purge.exe")],
        _ => vec![],
    }
}

pub fn matches_exe_or_old(proc_path_lower: &str, target_lower: &str) -> bool {
    proc_path_lower == target_lower || proc_path_lower.starts_with(&format!("{target_lower}.old"))
}

pub fn is_running_stale(proc_path_lower: &str, target_lower: &str, created_100ns: Option<u64>, file_mtime_100ns: Option<u64>) -> bool {
    if proc_path_lower.starts_with(&format!("{target_lower}.old")) {
        return true;
    }
    if proc_path_lower == target_lower {
        if let (Some(c), Some(m)) = (created_100ns, file_mtime_100ns) {
            return c.saturating_add(10_000_000) < m;
        }
    }
    false
}

fn file_mtime_100ns(path: &Path) -> Option<u64> {
    use std::os::windows::fs::MetadataExt;
    fs::metadata(path).ok().map(|m| m.last_write_time())
}

fn process_created_100ns(pid: u32) -> Option<u64> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME},
        System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let (mut created, mut exit, mut kern, mut user): (FILETIME, FILETIME, FILETIME, FILETIME) = std::mem::zeroed();
        let ok = GetProcessTimes(h, &mut created, &mut exit, &mut kern, &mut user) != 0;
        CloseHandle(h);
        ok.then_some(((created.dwHighDateTime as u64) << 32) | (created.dwLowDateTime as u64))
    }
}

/// Snapshot of running processes `(pid, lowercase_exe_path, created_100ns)`.
pub fn running_exe_snapshot() -> Vec<(u32, String, Option<u64>)> {
    crate::proc::list()
        .into_iter()
        .filter_map(|(pid, _)| {
            let p = crate::proc::exe_path(pid)?.to_lowercase();
            Some((pid, p, process_created_100ns(pid)))
        })
        .collect()
}

/// Returns the ids of installed components currently running an older (`.old*` or pre-update) binary.
pub fn stale_components(comps: &[(&'static str, &'static str)]) -> std::collections::HashSet<&'static str> {
    let procs = running_exe_snapshot();
    let mut out = std::collections::HashSet::new();
    for &(id, _) in comps {
        for path in component_exe_paths(id) {
            let target = path.to_string_lossy().to_lowercase();
            let mtime = file_mtime_100ns(&path);
            if procs.iter().any(|(_, p, created)| is_running_stale(p, &target, *created, mtime)) {
                out.insert(id);
                break;
            }
        }
    }
    out
}

/// Returns `(id, label, state)` for every installed component, matching the updater's real status.
pub fn component_statuses(latest: Option<&str>) -> Vec<(&'static str, &'static str, CompState)> {
    let comps = installed_components();
    let stale = stale_components(&comps);
    let has_update = latest.is_some();
    comps
        .into_iter()
        .map(|(id, label)| {
            let st = if stale.contains(id) {
                CompState::RestartNeeded
            } else if has_update {
                CompState::UpdateAvailable
            } else {
                CompState::UpToDate
            };
            (id, label, st)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_version_prefers_marker_and_prefixes_arp_fallback() {
        let dir = std::env::temp_dir().join(format!("winrust-install-meta-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        assert_eq!(installed_version_in(&dir, None), None);
        assert_eq!(installed_version_in(&dir, Some("  ")), None);
        assert_eq!(installed_version_in(&dir, Some("0.8.7")).as_deref(), Some("v0.8.7"));
        assert_eq!(installed_version_in(&dir, Some("v0.8.7")).as_deref(), Some("v0.8.7"));

        fs::write(dir.join("version.txt"), " v0.8.8\r\n").unwrap();
        assert_eq!(installed_version_in(&dir, Some("0.8.7")).as_deref(), Some("v0.8.8"));

        // Interrupted update where WinRust.exe reached v0.8.8 while plugins.txt stayed on v0.8.7
        fs::write(dir.join("plugins.txt"), "v0.8.7\r\n").unwrap();
        assert_eq!(installed_version_in(&dir, Some("0.8.8")).as_deref(), Some("v0.8.7"));
        fs::write(dir.join("plugins.txt"), "v0.8.8\r\n").unwrap();
        assert_eq!(installed_version_in(&dir, Some("0.8.8")).as_deref(), Some("v0.8.8"));
        let _ = fs::remove_file(dir.join("plugins.txt"));

        fs::write(dir.join("version.txt"), "   \n").unwrap();
        assert_eq!(installed_version_in(&dir, Some("0.8.7")).as_deref(), Some("v0.8.7"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn installed_components_matches_real_program_files_layout() {
        let dir = std::env::temp_dir().join(format!("winrust-components-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for rel in [
            r"rs-search\rs.exe",
            r"rtaskmgr\rtaskmgr-win32.exe",
            r"winrust-disk\wiztree.exe",
            r"winrust-files\rs-files.exe",
            r"wintools\wintools.exe",
            r"debloat\debloat.exe",
        ] {
            let p = dir.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, b"").unwrap();
        }
        let ids: Vec<&str> = installed_components_in(&dir).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, vec!["rust-explorer-app", "rust-search", "rtaskmgr-win32", "wiztree", "wintools", "debloat"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn friendly_update_errors_map_rate_limit_and_network_cases() {
        assert!(friendly_update_error("GitHub HTTP 429 Too Many Requests").contains("GitHub"));
        assert!(friendly_update_error("GitHub HTTP 429 Too Many Requests").contains("лимит"));
        assert!(friendly_update_error("curl: (22) The requested URL returned error: 403").contains("лимит"));
        assert!(friendly_update_error("curl: (6) Could not resolve host: github.com").contains("интернет"));
        assert!(friendly_update_error("curl: (28) Operation timed out").contains("ожидания"));
        assert!(friendly_update_error("curl: (7) Failed to connect").contains("подключиться"));
        assert!(friendly_update_error("HTTP 503 Service Unavailable").contains("недоступны"));
    }

    #[test]
    fn parse_manifest_version_reads_supported_formats() {
        assert_eq!(parse_manifest_version("winrust-manifest 1\nversion v0.8.7\nabc file.exe\n").as_deref(), Some("v0.8.7"));
        assert_eq!(parse_manifest_version("v0.8.7\nabc file.exe\n").as_deref(), Some("v0.8.7"));
        assert_eq!(parse_manifest_version("version=0.8.8\n").as_deref(), Some("v0.8.8"));
        assert_eq!(parse_manifest_version("version v0.9.0\n").as_deref(), Some("v0.9.0"));
        assert_eq!(parse_manifest_version("<html>rate limit</html>"), None);
    }

    #[test]
    fn running_stale_detects_old_image_and_older_start_time() {
        assert!(is_running_stale(r"c:\program files\topbar\topbar.exe.old", r"c:\program files\topbar\topbar.exe", None, None));
        assert!(is_running_stale(r"c:\program files\topbar\topbar.exe.old123", r"c:\program files\topbar\topbar.exe", None, None));
        assert!(is_running_stale(r"c:\program files\topbar\topbar.exe", r"c:\program files\topbar\topbar.exe", Some(100), Some(20_000_000)));
        assert!(!is_running_stale(r"c:\program files\topbar\topbar.exe", r"c:\program files\topbar\topbar.exe", Some(20_000_000), Some(100)));
        assert!(!is_running_stale(r"c:\other\topbar.exe", r"c:\program files\topbar\topbar.exe", Some(100), Some(20_000_000)));
    }
}
