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

/// Parsed optional rollout/revocation policy (`policy.txt`) bound to a specific release version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleasePolicy {
    pub version: String,
    pub rollout: u8,
    pub revoked: Vec<String>,
}

impl ReleasePolicy {
    pub fn default_for(version: String) -> Self {
        Self { version, rollout: 100, revoked: Vec::new() }
    }

    pub fn is_revoked(&self, ver: &str) -> bool {
        let Some(target) = parse_ver(ver.trim()) else { return false };
        self.revoked.iter().any(|r| parse_ver(r).as_deref() == Some(target.as_slice()))
    }

    pub fn is_halted(&self) -> bool {
        self.rollout == 0 || self.is_revoked(&self.version)
    }
}

/// Result of an unelevated Stable release check (indicates when an offer replaces a revoked version).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LatestStableCheck {
    pub version: String,
    pub replaces_revoked: bool,
}

fn parse_rollout_pct(raw: &str) -> Option<u8> {
    if raw == "0" {
        return Some(0);
    }
    if raw.is_empty() || raw.starts_with('0') || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u8>().ok().filter(|&n| n <= 100)
}

fn norm_ver(s: &str) -> Option<String> {
    let t = s.trim();
    parse_ver(t)?;
    Some(match t.strip_prefix(['v', 'V']) {
        Some(rest) => format!("v{rest}"),
        None => format!("v{t}"),
    })
}

/// Strictly parses `winrust-policy 1` (`policy.txt`) and verifies that its `version` matches `expected_version`.
/// Fails closed on any unknown, duplicate, or malformed directive.
pub fn parse_release_policy(text: &str, expected_version: &str) -> Result<ReleasePolicy, String> {
    let expected_parsed = parse_ver(expected_version.trim()).ok_or("invalid expected manifest version")?;
    let mut lines = text.lines().map(str::trim_end).filter(|l| !l.is_empty());
    if lines.next() != Some("winrust-policy 1") {
        return Err("not a WinRust release policy".into());
    }
    let ver_line = lines.next().and_then(|l| l.strip_prefix("version ")).ok_or("policy has no version")?;
    if ver_line != ver_line.trim() {
        return Err(format!("bad policy version line: {ver_line}"));
    }
    let ver_norm = norm_ver(ver_line).ok_or_else(|| format!("bad policy version: {ver_line}"))?;
    if parse_ver(&ver_norm).as_deref() != Some(expected_parsed.as_slice()) {
        return Err(format!("policy version {ver_norm} does not match manifest version {expected_version}"));
    }
    let mut rollout: Option<u8> = None;
    let mut revoked = Vec::new();
    for l in lines {
        if let Some(raw) = l.strip_prefix("rollout ") {
            if rollout.is_some() {
                return Err("duplicate rollout line in policy".into());
            }
            rollout = Some(parse_rollout_pct(raw).ok_or_else(|| format!("bad rollout line: {l}"))?);
        } else if let Some(raw) = l.strip_prefix("revoke ") {
            if raw != raw.trim() {
                return Err(format!("bad revoke line: {l}"));
            }
            let norm = norm_ver(raw).ok_or_else(|| format!("bad revoke line: {l}"))?;
            if !revoked.contains(&norm) {
                revoked.push(norm);
            }
        } else {
            return Err(format!("unknown policy line: {l}"));
        }
    }
    Ok(ReleasePolicy { version: ver_norm, rollout: rollout.unwrap_or(100), revoked })
}

/// Extracts the release version string (e.g. `v0.8.7`) from a release manifest body.
/// Handles `winrust-manifest 1` + `version v0.8.7`, `version=v0.8.7`, and a bare `v0.8.7` line.
pub fn parse_manifest_version(text: &str) -> Option<String> {
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with("winrust-manifest") {
            continue;
        }
        if let Some(v) = l.strip_prefix("version=").or_else(|| l.strip_prefix("version "))
            && let Some(n) = norm_ver(v)
        {
            return Some(n);
        }
        if let Some(n) = norm_ver(l) {
            return Some(n);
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

fn classify_http_response(ok: bool, stdout: &str, stderr: &str) -> Result<(u16, String), String> {
    let (body, code) = stdout.rsplit_once("\n__HTTP__").map_or((stdout, 0), |(b, c)| (b, c.trim().parse::<u16>().unwrap_or(0)));
    if ok && code == 404 {
        return Ok((404, String::new()));
    }
    if code == 429 || code == 403 {
        return Err(friendly_update_error(&format!("GitHub HTTP {code} rate limit")));
    }
    if code >= 500 {
        return Err(friendly_update_error(&format!("HTTP {code}")));
    }
    if !ok || (code != 0 && code >= 400) {
        let msg = if !stderr.trim().is_empty() { stderr.trim().to_string() } else { format!("HTTP {code} {body}") };
        return Err(friendly_update_error(&msg));
    }
    Ok((code, body.to_string()))
}

fn fetch_text_http(url: &str) -> Result<(u16, String), String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new(crate::launch::system_program("curl.exe"))
        .args(["-q", "-sSL", "--proto", "=https", "--proto-redir", "=https", "--retry", "1", "--max-time", "15", "-w", "\n__HTTP__%{http_code}", url])
        .args(crate::proxy::curl_args())
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| friendly_update_error(&e.to_string()))?;
    classify_http_response(out.status.success(), &String::from_utf8_lossy(&out.stdout), &String::from_utf8_lossy(&out.stderr))
}

fn latest_stable_policy() -> Result<ReleasePolicy, String> {
    let Some((manifest_name, _)) = stable_manifest_names() else { return Err(no_release_for_cpu()); };
    let (code, body) = fetch_text_http(&format!("{RELEASE_BASE}/latest/download/{manifest_name}"))?;
    if code == 404 {
        return Err(friendly_update_error("HTTP 404"));
    }
    let version = parse_manifest_version(&body)
        .ok_or_else(|| friendly_update_error(if !body.trim().is_empty() { &body } else { "invalid manifest response" }))?;
    // Fetch optional separate policy.txt bound to `version`: 404 means normal 100% unrevoked release;
    // any non-404 network error, malformed syntax, or version mismatch fails closed.
    let (pcode, pbody) = fetch_text_http(&format!("{RELEASE_BASE}/download/{version}/policy.txt"))?;
    if pcode == 404 {
        Ok(ReleasePolicy::default_for(version))
    } else {
        parse_release_policy(&pbody, &version)
    }
}

/// Pure evaluation of an unelevated Stable release check against policy, local revocations, wait baseline, and channel.
pub fn evaluate_unelevated_offer(
    policy: &ReleasePolicy,
    installed_ver: &str,
    local_revoked: &[String],
    wait_baseline: Option<&str>,
    has_dev: bool,
    channel: super::UpdateChannel,
) -> Option<LatestStableCheck> {
    if policy.is_halted() || super::is_version_in_list(&policy.version, local_revoked) {
        return None;
    }
    let mut merged = local_revoked.to_vec();
    for rv in &policy.revoked {
        if !super::is_version_in_list(rv, &merged) {
            merged.push(rv.clone());
        }
    }
    if !super::stable_release_offered_with_revoked(&policy.version, Some(installed_ver.trim()), wait_baseline, has_dev, channel, &merged) {
        return None;
    }
    let replaces_revoked = super::is_version_in_list(installed_ver.trim(), &merged)
        && !super::is_version_in_list(&policy.version, &merged);
    Some(LatestStableCheck { version: policy.version.clone(), replaces_revoked })
}

/// Fetches the latest eligible Stable release version (rejecting halted or locally revoked releases).
pub fn latest_stable_version() -> Result<String, String> {
    let policy = latest_stable_policy()?;
    if policy.is_halted() || super::is_version_in_list(&policy.version, &super::read_revoked_versions()) {
        return Err(trf!("common_lib.release_paused_or_revoked", v = policy.version));
    }
    Ok(policy.version)
}

/// Checks GitHub's latest release manifest and optional `policy.txt` without administrator privileges.
/// Strictly read-only (for showing whether an update or revocation replacement is available before UAC).
/// Full Ed25519 signature + SHA-256 verification still runs in the elevated updater before applying anything.
pub fn check_latest_unelevated_info(installed_ver: &str) -> Result<Option<LatestStableCheck>, String> {
    let policy = latest_stable_policy()?;
    if parse_ver(installed_ver.trim()).is_none() {
        return Err(tr!("common_lib.installed_winrust_version_not_found").into());
    }
    let local_revoked = super::read_revoked_versions();
    let wait = super::dev_wait_baseline();
    let has_dev = wait.is_some() && super::installed_dev_build().is_some();
    let offered = evaluate_unelevated_offer(&policy, installed_ver, &local_revoked, wait.as_deref(), has_dev, super::update_channel());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let note = match &offered {
        Some(c) => format!("Update available: {}", c.version),
        None => "Up to date".into(),
    };
    let _ = write_update_state(now, offered.as_ref().map(|c| c.version.as_str()), &note);
    Ok(offered)
}

/// Convenience wrapper returning only the offered version string.
pub fn check_latest_unelevated(installed_ver: &str) -> Result<Option<String>, String> {
    check_latest_unelevated_info(installed_ver).map(|o| o.map(|c| c.version))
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
    use super::super::UpdateChannel;

    #[test]
    fn parse_release_policy_validates_format_version_binding_and_directives() {
        let p = parse_release_policy("winrust-policy 1\nversion v0.9.2\nrollout 25\nrevoke v0.9.1\nrevoke v0.9.1\n", "v0.9.2").unwrap();
        assert_eq!(p, ReleasePolicy { version: "v0.9.2".into(), rollout: 25, revoked: vec!["v0.9.1".into()] });
        assert!(p.is_revoked("v0.9.1") && !p.is_revoked("v0.9.2") && !p.is_halted());

        let halted = parse_release_policy("winrust-policy 1\nversion v0.9.2\nrollout 0\n", "v0.9.2").unwrap();
        assert!(halted.is_halted());

        let self_rev = parse_release_policy("winrust-policy 1\nversion v0.9.2\nrevoke v0.9.2\n", "v0.9.2").unwrap();
        assert!(self_rev.is_halted());

        // Version mismatch, bad header, unknown lines, and malformed rollout/revoke fail closed.
        for bad in [
            "winrust-policy 1\nversion v0.9.3\nrollout 25\n",
            "winrust-manifest 1\nversion v0.9.2\n",
            "winrust-policy 1\nversion v0.9.2\nrollout 101\n",
            "winrust-policy 1\nversion v0.9.2\nrollout 01\n",
            "winrust-policy 1\nversion v0.9.2\nrollout 10\nrollout 20\n",
            "winrust-policy 1\nversion v0.9.2\nrevoke v+0.9.1\n",
            "winrust-policy 1\nversion v0.9.2\nextra garbage\n",
        ] {
            assert!(parse_release_policy(bad, "v0.9.2").is_err(), "expected err for:\n{bad}");
        }
    }

    #[test]
    fn evaluate_unelevated_offer_supports_revocation_downgrade_and_blocks_halted() {
        // v0.9.2 is installed and revoked by v0.9.1's policy -> v0.9.1 is offered with replaces_revoked=true.
        let downgrade = ReleasePolicy { version: "v0.9.1".into(), rollout: 100, revoked: vec!["v0.9.2".into()] };
        assert_eq!(
            evaluate_unelevated_offer(&downgrade, "v0.9.2", &[], None, false, UpdateChannel::Stable),
            Some(LatestStableCheck { version: "v0.9.1".into(), replaces_revoked: true })
        );
        // Non-revoked v0.9.3 does not downgrade to v0.9.1.
        assert_eq!(evaluate_unelevated_offer(&downgrade, "v0.9.3", &[], None, false, UpdateChannel::Stable), None);
        // Halted or locally revoked release is never offered.
        let halted = ReleasePolicy { version: "v0.9.3".into(), rollout: 0, revoked: vec![] };
        assert_eq!(evaluate_unelevated_offer(&halted, "v0.9.2", &[], None, false, UpdateChannel::Stable), None);
        let normal = ReleasePolicy::default_for("v0.9.3".into());
        assert_eq!(evaluate_unelevated_offer(&normal, "v0.9.2", &["v0.9.3".into()], None, false, UpdateChannel::Stable), None);
        assert_eq!(
            evaluate_unelevated_offer(&normal, "v0.9.2", &[], None, false, UpdateChannel::Stable),
            Some(LatestStableCheck { version: "v0.9.3".into(), replaces_revoked: false })
        );
    }

    #[test]
    fn classify_http_response_requires_success_status_for_404_not_found() {
        assert_eq!(classify_http_response(true, "Not Found\n__HTTP__404", ""), Ok((404, String::new())));
        assert!(classify_http_response(false, "partial\n__HTTP__404", "curl: (56) recv failure").is_err());
        assert_eq!(classify_http_response(true, "ok\n__HTTP__200", ""), Ok((200, "ok".into())));
        assert!(classify_http_response(true, "err\n__HTTP__503", "").is_err());
    }
}

