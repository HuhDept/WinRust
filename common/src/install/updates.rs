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

/// Parsed version and optional rollout/revocation directives from a release manifest body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestPolicy {
    pub version: String,
    pub rollout: u8,
    pub revoked: Vec<String>,
}

impl ManifestPolicy {
    pub fn is_revoked(&self, ver: &str) -> bool {
        let Some(target) = parse_ver(ver.trim()) else { return false };
        self.revoked.iter().any(|r| parse_ver(r).as_deref() == Some(target.as_slice()))
    }

    pub fn is_halted(&self) -> bool {
        self.rollout == 0 || self.is_revoked(&self.version)
    }
}

fn parse_rollout_pct(raw: &str) -> Option<u8> {
    let s = raw.trim();
    if s == "0" {
        return Some(0);
    }
    if s.is_empty() || s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<u8>().ok().filter(|&n| n <= 100)
}

/// Parses the version plus optional `rollout <0..=100>` and `revoke <vX.Y.Z>` lines from a release manifest.
pub fn parse_manifest_policy(text: &str) -> Option<ManifestPolicy> {
    let norm = |s: &str| match s.strip_prefix(['v', 'V']) {
        Some(rest) => format!("v{rest}"),
        None => format!("v{s}"),
    };
    let mut version = None;
    let mut rollout = 100u8;
    let mut revoked = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with("winrust-manifest") {
            continue;
        }
        if version.is_none() {
            if let Some(v) = l.strip_prefix("version=").or_else(|| l.strip_prefix("version ")) {
                let v = v.trim();
                if parse_ver(v).is_some() {
                    version = Some(norm(v));
                    continue;
                }
            }
            if parse_ver(l).is_some() {
                version = Some(norm(l));
                continue;
            }
        }
        if let Some(r) = l.strip_prefix("rollout ") {
            if let Some(pct) = parse_rollout_pct(r) {
                rollout = pct;
            }
        } else if let Some(rv) = l.strip_prefix("revoke ") {
            let rv = rv.trim();
            if parse_ver(rv).is_some() {
                let n = norm(rv);
                if !revoked.contains(&n) {
                    revoked.push(n);
                }
            }
        }
    }
    Some(ManifestPolicy { version: version?, rollout, revoked })
}

/// Extracts the release version string (e.g. `v0.8.7`) from a release manifest body.
/// Handles `winrust-manifest 1` + `version v0.8.7`, `version=v0.8.7`, and a bare `v0.8.7` line.
pub fn parse_manifest_version(text: &str) -> Option<String> {
    parse_manifest_policy(text).map(|p| p.version)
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

fn parse_manifest_http_policy(ok: bool, stdout: &str, stderr: &str) -> Result<ManifestPolicy, String> {
    let (body, code) = stdout.rsplit_once("\n__HTTP__").map_or((stdout, 0), |(b, c)| (b, c.trim().parse::<u16>().unwrap_or(0)));
    if code == 429 || code == 403 { return Err(friendly_update_error(&format!("GitHub HTTP {code} rate limit"))); }
    if code == 404 { return Err(friendly_update_error("HTTP 404")); }
    if code >= 500 { return Err(friendly_update_error(&format!("HTTP {code}"))); }
    if !ok || (code != 0 && code >= 400) {
        let msg = if !stderr.trim().is_empty() { stderr.trim().to_string() } else { format!("HTTP {code} {body}") };
        return Err(friendly_update_error(&msg));
    }
    parse_manifest_policy(body).ok_or_else(|| friendly_update_error(if !body.trim().is_empty() { body } else { "invalid manifest response" }))
}

fn latest_stable_policy() -> Result<ManifestPolicy, String> {
    use std::os::windows::process::CommandExt;
    let Some((manifest_name, _)) = stable_manifest_names() else { return Err(no_release_for_cpu()); };
    let url = format!("{RELEASE_BASE}/latest/download/{manifest_name}");
    let out = std::process::Command::new(crate::launch::system_program("curl.exe"))
        .args(["-q", "-sSL", "--retry", "1", "--max-time", "15", "-w", "\n__HTTP__%{http_code}", &url])
        .args(crate::proxy::curl_args())
        .creation_flags(0x0800_0000).output().map_err(|e| friendly_update_error(&e.to_string()))?;
    parse_manifest_http_policy(out.status.success(), &String::from_utf8_lossy(&out.stdout), &String::from_utf8_lossy(&out.stderr))
}

/// Fetches the latest Stable release version from the arch-specific manifest over stdout (no temp files or state writes).
pub fn latest_stable_version() -> Result<String, String> {
    latest_stable_policy().map(|p| p.version)
}

/// Checks GitHub's latest release manifest without administrator privileges.
/// Strictly read-only (for showing whether an update is available before prompting UAC).
/// Full Ed25519 signature + SHA-256 verification still runs in the elevated updater before applying anything.
pub fn check_latest_unelevated(installed_ver: &str) -> Result<Option<String>, String> {
    let policy = latest_stable_policy()?;
    if parse_ver(installed_ver.trim()).is_none() {
        return Err(tr!("common_lib.installed_winrust_version_not_found").into());
    }
    let locally_revoked = super::read_revoked_versions().iter().any(|r| parse_ver(r) == parse_ver(&policy.version));
    let wait = super::dev_wait_baseline();
    let has_dev = wait.is_some() && super::installed_dev_build().is_some();
    let offered = !policy.is_halted()
        && !locally_revoked
        && super::stable_release_offered(&policy.version, Some(installed_ver.trim()), wait.as_deref(), has_dev, super::update_channel());
    let newer = offered.then_some(policy.version);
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
    use super::*;

    #[test]
    fn parse_manifest_policy_reads_rollout_and_revocations_and_defaults_to_full() {
        let legacy = "winrust-manifest 1\nversion v0.9.1\nabc WinRust.exe\n";
        let p = parse_manifest_policy(legacy).unwrap();
        assert_eq!((p.version.as_str(), p.rollout, p.revoked.as_slice()), ("v0.9.1", 100, &[][..]));
        assert!(!p.is_halted());

        let staged = "winrust-manifest 1\nversion v0.9.2\nrollout 25\nrevoke v0.9.1\nabc WinRust.exe\n";
        let p = parse_manifest_policy(staged).unwrap();
        assert_eq!((p.version.as_str(), p.rollout), ("v0.9.2", 25));
        assert!(p.is_revoked("v0.9.1") && !p.is_revoked("v0.9.2") && !p.is_halted());

        let halted = "winrust-manifest 1\nversion v0.9.2\nrollout 0\nabc WinRust.exe\n";
        assert!(parse_manifest_policy(halted).unwrap().is_halted());

        let self_revoked = "winrust-manifest 1\nversion v0.9.2\nrevoke v0.9.2\nabc WinRust.exe\n";
        assert!(parse_manifest_policy(self_revoked).unwrap().is_halted());
    }
}

