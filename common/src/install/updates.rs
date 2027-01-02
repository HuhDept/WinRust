//! Release version parsing, friendly update error formatting, and unelevated GitHub check.
use super::write_update_state;
use crate::tr;

/// Official signed releases base URL.
pub const RELEASE_BASE: &str = "https://github.com/HuhDept/WinRust/releases";

/// Official releases ship native x64 and ARM64 exes. A build for another CPU must not take them: the updater would
/// replace its native programs with emulated ones. Such a build is updated by building a newer one and running it.
pub const RELEASES_FIT_CPU: bool = super::releases_fit_arch(std::env::consts::ARCH);

/// Signed Stable manifest filenames `(manifest, sig)` for a Rust CPU architecture.
pub const fn stable_manifest_names_for(arch: &str) -> Option<(&'static str, &'static str)> {
    match arch.as_bytes() {
        b"x86_64" => Some(("manifest.txt", "manifest.sig")),
        b"aarch64" => Some(("manifest-arm64.txt", "manifest-arm64.sig")),
        _ => None,
    }
}

/// Signed Stable manifest filenames for the current CPU architecture.
pub const fn stable_manifest_names() -> Option<(&'static str, &'static str)> {
    stable_manifest_names_for(std::env::consts::ARCH)
}

/// Official Stable release installer asset name for a Rust CPU architecture.
pub const fn stable_installer_asset_for(arch: &str) -> Option<&'static str> {
    match arch.as_bytes() {
        b"x86_64" => Some("WinRust.exe"),
        b"aarch64" => Some("WinRust-arm64.exe"),
        _ => None,
    }
}

/// Official Stable release installer asset name for the current CPU architecture.
pub const fn stable_installer_asset() -> Option<&'static str> {
    stable_installer_asset_for(std::env::consts::ARCH)
}

/// What the update checks answer when `RELEASES_FIT_CPU` is false.
pub fn no_release_for_cpu() -> String {
    tr!("common_lib.no_arm64_releases_build_the_newer_versio").into()
}

/// Parses a strict numeric version token like `v0.8.7` or `0.8.7` into numeric components.
/// Rejects whitespace, signs, quotes, control characters, and trailing arguments.
pub fn parse_ver(s: &str) -> Option<Vec<u64>> {
    let rest = s.strip_prefix(['v', 'V']).unwrap_or(s);
    if rest.is_empty() {
        return None;
    }
    rest.split('.').map(|p| (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).then(|| p.parse::<u64>().ok()).flatten()).collect()
}

/// Strictly parses `winrust-update://apply/v0.8.8` and returns `Some("v0.8.8")` only for valid version strings.
pub fn parse_apply_uri(uri: &str) -> Option<String> {
    let raw = uri.trim().trim_matches('"');
    let rest = raw
        .strip_prefix("winrust-update://apply/")
        .or_else(|| {
            let (scheme, tail) = raw.split_once("://apply/")?;
            scheme.eq_ignore_ascii_case("winrust-update").then_some(tail)
        })?;
    let ver = rest.trim_end_matches('/');
    parse_ver(ver)?;
    Some(if ver.starts_with('v') || ver.starts_with('V') {
        format!("v{}", &ver[1..])
    } else {
        format!("v{ver}")
    })
}

/// Extracts the release version string (e.g. `v0.8.7`) from a release manifest body.
/// Handles `winrust-manifest 1` + `version v0.8.7`, `version=v0.8.7`, and a bare `v0.8.7` line.
pub fn parse_manifest_version(text: &str) -> Option<String> {
    let norm = |s: &str| match s.strip_prefix(['v', 'V']) {
        Some(rest) => format!("v{rest}"),
        None => format!("v{s}"),
    };
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with("winrust-manifest") {
            continue;
        }
        if let Some(v) = l.strip_prefix("version=").or_else(|| l.strip_prefix("version ")) {
            let v = v.trim();
            if parse_ver(v).is_some() {
                return Some(norm(v));
            }
        }
        if parse_ver(l).is_some() {
            return Some(norm(l));
        }
    }
    None
}

/// What the updater logs and saves when there was nothing to replace.
pub fn up_to_date(version: &str) -> String {
    trf!("common_lib.up_to_date", version)
}

/// How `up_to_date` ends in each language: the saved note stays in the language of the moment it was written.
const UP_TO_DATE: [&str; 13] = ["всё актуально", "up to date", "最新です", "atualizado", "已是最新", "al día", "auf dem neuesten Stand", "à jour", "güncel", "已是最新版本", "усе актуально", "محدّث", "aktualne"];

/// A saved update note or log line that says "nothing to update", in whatever language it was written.
pub fn is_up_to_date(note: &str) -> bool {
    note == "Up to date" || !note.is_empty() && note.split("; ").all(|n| {
        n.split_once([':', '：']).is_some_and(|(v, rest)| parse_ver(v.trim()).is_some() && UP_TO_DATE.contains(&rest.trim()))
    })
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
        return tr!("common_lib.update_failed_github_rate_limit_reached").into();
    }
    if lower.contains("curl: (6)")
        || lower.contains("could not resolve")
        || lower.contains("no internet")
        || lower.contains("network is unreachable")
    {
        return tr!("common_lib.update_failed_no_internet_connection_or").into();
    }
    if lower.contains("curl: (28)") || lower.contains("timed out") || lower.contains("timeout") {
        return tr!("common_lib.update_failed_connection_to_github_timed").into();
    }
    if lower.contains("curl: (7)") || lower.contains("failed to connect") || lower.contains("connection refused") {
        return tr!("common_lib.update_failed_could_not_connect_to_githu").into();
    }
    if lower.contains("502") || lower.contains("503") || lower.contains("504") || lower.contains("bad gateway") || lower.contains("service unavailable") {
        return tr!("common_lib.update_failed_github_servers_are_tempora").into();
    }
    if lower.contains("returned error: 404") || lower.contains("http 404") {
        return tr!("common_lib.update_failed_release_files_were_not_fou").into();
    }
    if lower.contains("access is denied") || lower.contains("os error 5") {
        return tr!("common_lib.update_failed_permission_denied_approve").into();
    }
    if lower.contains("hash") || lower.contains("signature") || lower.contains("invalid sig") {
        return tr!("common_lib.update_failed_verification_failed_invali").into();
    }
    raw.trim().to_string()
}

fn parse_manifest_http_response(ok: bool, stdout: &str, stderr: &str) -> Result<String, String> {
    let (body, code) = stdout.rsplit_once("\n__HTTP__").map_or((stdout, 0), |(b, c)| (b, c.trim().parse::<u16>().unwrap_or(0)));
    if code == 429 || code == 403 { return Err(friendly_update_error(&format!("GitHub HTTP {code} rate limit"))); }
    if code == 404 { return Err(friendly_update_error("HTTP 404")); }
    if code >= 500 { return Err(friendly_update_error(&format!("HTTP {code}"))); }
    if !ok || (code != 0 && code >= 400) {
        let msg = if !stderr.trim().is_empty() { stderr.trim().to_string() } else { format!("HTTP {code} {body}") };
        return Err(friendly_update_error(&msg));
    }
    parse_manifest_version(body).ok_or_else(|| friendly_update_error(if !body.trim().is_empty() { body } else { "invalid manifest response" }))
}

/// Arguments for downloading a release asset over HTTPS with explicit connect and stall timeouts so a
/// blackholed route or stalled proxy stream triggers `--retry` instead of hanging until `--max-time`.
pub fn release_download_curl_args(dst: &std::path::Path, url: &str) -> Vec<String> {
    vec![
        // -q first: the .curlrc of the user would be read with our rights, and it can name a file to write
        "-q".into(),
        "-sSL".into(),
        "--proto".into(), "=https".into(),
        "--proto-redir".into(), "=https".into(),
        "--connect-timeout".into(), "20".into(),
        "--speed-limit".into(), "1024".into(),
        "--speed-time".into(), "30".into(),
        "--retry".into(), "2".into(),
        "--retry-connrefused".into(),
        "--max-time".into(), "600".into(),
        "-w".into(), "%{http_code}".into(),
        "-o".into(), dst.to_string_lossy().into_owned(),
        url.into(),
    ]
}

fn manifest_curl_args(url: &str) -> [&str; 16] {
    [
        "-q",
        "-sSL",
        "--proto", "=https",
        "--proto-redir", "=https",
        "--connect-timeout", "10",
        "--retry", "1",
        "--retry-connrefused",
        "--max-time", "15",
        "-w",
        "\n__HTTP__%{http_code}",
        url,
    ]
}

/// Fetches the latest Stable release version from the arch-specific manifest over stdout (no temp files or state writes).
pub fn latest_stable_version() -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let Some((manifest_name, _)) = stable_manifest_names() else { return Err(no_release_for_cpu()); };
    let url = format!("{RELEASE_BASE}/latest/download/{manifest_name}");
    let out = std::process::Command::new(crate::launch::system_program("curl.exe"))
        .args(manifest_curl_args(&url))
        .args(crate::proxy::curl_args())
        .creation_flags(0x0800_0000).output().map_err(|e| friendly_update_error(&e.to_string()))?;
    parse_manifest_http_response(out.status.success(), &String::from_utf8_lossy(&out.stdout), &String::from_utf8_lossy(&out.stderr))
}

/// Checks GitHub's latest release manifest without administrator privileges.
/// Strictly read-only (for showing whether an update is available before prompting UAC).
/// Full Ed25519 signature + SHA-256 verification still runs in the elevated updater before applying anything.
pub fn check_latest_unelevated(installed_ver: &str) -> Result<Option<String>, String> {
    let latest = latest_stable_version()?;
    if parse_ver(installed_ver.trim()).is_none() {
        return Err(tr!("common_lib.installed_winrust_version_not_found").into());
    }
    let wait = super::dev_wait_baseline();
    let has_dev = wait.is_some() && super::installed_dev_build().is_some();
    let offered = super::stable_release_offered(&latest, Some(installed_ver.trim()), wait.as_deref(), has_dev, super::update_channel());
    let newer = offered.then_some(latest);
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

#[cfg(test)]
mod tests {
    use super::{manifest_curl_args, release_download_curl_args};
    use std::path::Path;

    #[test]
    fn manifest_curl_args_enforce_https_and_connect_timeout() {
        let args = manifest_curl_args("https://example.test/manifest.txt");
        assert_eq!(args[0], "-q");
        assert!(args.windows(2).any(|w| w == ["--proto", "=https"]));
        assert!(args.windows(2).any(|w| w == ["--proto-redir", "=https"]));
        assert!(args.windows(2).any(|w| w == ["--connect-timeout", "10"]));
        assert!(args.contains(&"--retry-connrefused"));
        assert_eq!(args.last().copied(), Some("https://example.test/manifest.txt"));
    }

    #[test]
    fn release_download_curl_args_enforce_https_and_stall_timeouts() {
        let args = release_download_curl_args(Path::new(r"C:\Temp\WinRust.exe"), "https://example.test/WinRust.exe");
        assert_eq!(args.first().map(String::as_str), Some("-q"), "-q must be first to disable .curlrc");
        assert!(args.windows(2).any(|w| w == ["--proto", "=https"]));
        assert!(args.windows(2).any(|w| w == ["--proto-redir", "=https"]));
        assert!(args.windows(2).any(|w| w == ["--connect-timeout", "20"]));
        assert!(args.windows(2).any(|w| w == ["--speed-limit", "1024"]));
        assert!(args.windows(2).any(|w| w == ["--speed-time", "30"]));
        assert!(args.iter().any(|a| a == "--retry-connrefused"));
        assert_eq!(args.last().map(String::as_str), Some("https://example.test/WinRust.exe"));
    }
}

