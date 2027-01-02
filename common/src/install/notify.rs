//! Strict notification identifier parsing, URI formatting, and channel-checked routing.
//! Notification identifiers are untrusted input: developer notices never enter Stable apply paths.
use super::{UpdateChannel, parse_ver, should_offer_stable_after_wait};

fn version_in_list(ver: &str, list: &[String]) -> bool {
    let Some(target) = parse_ver(ver.trim()) else { return false };
    list.iter().any(|item| parse_ver(item.trim()).as_deref() == Some(target.as_slice()))
}

/// True when `target` is already installed (`cur >= target`), EXCEPT when `cur` is listed in `revoked`
/// and `target` is a different non-revoked replacement version (a signed revocation downgrade must be
/// presented as an available update, not "already updated").
pub fn is_target_already_installed(installed_ver: &str, target_ver: &str, revoked: &[String]) -> bool {
    let Some((cur, tgt)) = parse_ver(installed_ver.trim()).zip(parse_ver(target_ver.trim())) else {
        return false;
    };
    if version_in_list(installed_ver, revoked) && !version_in_list(target_ver, revoked) && cur != tgt {
        return false;
    }
    cur >= tgt
}

/// Shared Stable update offer predicate with revocation awareness.
/// Suppresses Stable in Developer mode, rejects any `candidate` listed in `revoked`, allows replacing a
/// revoked `installed_ver` with any different non-revoked `candidate` (including a downgrade), and
/// otherwise enforces `wait_baseline` and strictly-newer monotonicity (or equal-semver over dev builds).
pub fn stable_release_offered_with_revoked(
    candidate: &str,
    installed_ver: Option<&str>,
    wait_baseline: Option<&str>,
    has_dev_build: bool,
    channel: UpdateChannel,
    revoked: &[String],
) -> bool {
    if channel == UpdateChannel::Developer {
        return false;
    }
    let Some(lv) = parse_ver(candidate) else {
        return false;
    };
    if version_in_list(candidate, revoked) {
        return false;
    }
    if let Some(cur_s) = installed_ver
        && version_in_list(cur_s, revoked)
        && let Some(cv) = parse_ver(cur_s)
    {
        return lv != cv;
    }
    if let Some(b) = wait_baseline {
        if !should_offer_stable_after_wait(b, candidate) {
            return false;
        }
        if has_dev_build {
            return installed_ver.and_then(parse_ver).is_none_or(|cv| lv >= cv);
        }
    }
    match installed_ver.and_then(parse_ver) {
        Some(cv) => lv > cv,
        None => true,
    }
}

/// Shared Stable update offer predicate without an explicit revocation list.
pub fn stable_release_offered(
    candidate: &str,
    installed_ver: Option<&str>,
    wait_baseline: Option<&str>,
    has_dev_build: bool,
    channel: UpdateChannel,
) -> bool {
    stable_release_offered_with_revoked(candidate, installed_ver, wait_baseline, has_dev_build, channel, &[])
}

/// Pure variant of [`filter_stable_release`] with explicit `has_dev_build` and `revoked` list.
pub fn filter_stable_release_with_revoked(
    raw_latest: Option<String>,
    installed_ver: Option<&str>,
    wait_baseline: Option<&str>,
    has_dev_build: bool,
    channel: UpdateChannel,
    revoked: &[String],
) -> Option<String> {
    raw_latest.filter(|l| stable_release_offered_with_revoked(l, installed_ver, wait_baseline, has_dev_build, channel, revoked))
}

/// Pure variant of [`filter_stable_release`] with explicit `has_dev_build`.
pub fn filter_stable_release_for(
    raw_latest: Option<String>,
    installed_ver: Option<&str>,
    wait_baseline: Option<&str>,
    has_dev_build: bool,
    channel: UpdateChannel,
) -> Option<String> {
    filter_stable_release_with_revoked(raw_latest, installed_ver, wait_baseline, has_dev_build, channel, &[])
}

/// Shared Stable update availability filter for Settings, standalone Updater, and launcher checks.
/// Suppresses all Stable offers in Developer mode, enforces any active `dev_wait_baseline`, and consults
/// `%ProgramFiles%\WinRust\revoked.txt` so revoked installed versions can accept non-revoked replacements.
pub fn filter_stable_release(
    raw_latest: Option<String>,
    installed_ver: Option<&str>,
    wait_baseline: Option<&str>,
    channel: UpdateChannel,
) -> Option<String> {
    let has_dev = wait_baseline.is_some() && super::installed_dev_build().is_some();
    let revoked = super::read_revoked_versions();
    filter_stable_release_with_revoked(raw_latest, installed_ver, wait_baseline, has_dev, channel, &revoked)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateNotice {
    Stable(String),
    DevAvailable(String),
    DevRefreshPending(Option<String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DevNoticeAction {
    Check,
    Refresh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DevLaunchPlan {
    OpenDevRecovery,
    OpenDevCheck,
    OpenStableUpdates,
}

fn is_short_or_full_hex(s: &str) -> bool {
    (7..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Strictly parses a notification identifier emitted by `watch.rs` or passed via `--notify`.
/// Rejects malformed strings, whitespace, control characters, quotes, paths, and extra arguments.
pub fn parse_notify_id(raw: &str) -> Option<UpdateNotice> {
    if raw.is_empty() || raw != raw.trim() {
        return None;
    }
    if let Some(v) = parse_ver(raw) {
        let norm = if let Some(rest) = raw.strip_prefix(['v', 'V']) {
            format!("v{rest}")
        } else {
            format!("v{raw}")
        };
        let _ = v;
        return Some(UpdateNotice::Stable(norm));
    }
    if raw == "dev-refresh" {
        return Some(UpdateNotice::DevRefreshPending(None));
    }
    if let Some(mid) = raw.strip_prefix("dev-").and_then(|s| s.strip_suffix("-refresh")) {
        return is_short_or_full_hex(mid).then(|| UpdateNotice::DevRefreshPending(Some(mid.to_ascii_lowercase())));
    }
    if let Some(sha) = raw.strip_prefix("dev-") {
        return is_short_or_full_hex(sha).then(|| UpdateNotice::DevAvailable(sha.to_ascii_lowercase()));
    }
    None
}

/// Strictly parses developer notification protocol URIs (`winrust-update://dev/check` or `.../refresh`).
/// Never accepts `winrust-update://apply/...`, query strings, fragments, or extra tokens.
pub fn parse_dev_uri(uri: &str) -> Option<DevNoticeAction> {
    let raw = uri.trim().trim_matches('"');
    let (scheme, tail) = raw.split_once("://dev/")?;
    if !scheme.eq_ignore_ascii_case("winrust-update") {
        return None;
    }
    match tail.trim_end_matches('/') {
        "check" => Some(DevNoticeAction::Check),
        "refresh" => Some(DevNoticeAction::Refresh),
        _ => None,
    }
}

pub fn format_notice_uri(notice: &UpdateNotice) -> String {
    match notice {
        UpdateNotice::Stable(ver) => format!("winrust-update://apply/{ver}"),
        UpdateNotice::DevAvailable(_) => "winrust-update://dev/check".into(),
        UpdateNotice::DevRefreshPending(_) => "winrust-update://dev/refresh".into(),
    }
}

pub fn format_updater_args(notice: &UpdateNotice) -> Vec<String> {
    match notice {
        UpdateNotice::Stable(ver) => vec!["--updater".into(), "--apply".into(), ver.clone()],
        UpdateNotice::DevAvailable(_) => vec!["--updater".into(), "--dev-check".into()],
        UpdateNotice::DevRefreshPending(_) => vec!["--updater".into(), "--dev-refresh".into()],
    }
}

/// Resolves what clicking a developer notification should actually do based on live state, not stale notice text.
pub fn resolve_dev_action(channel: UpdateChannel, plugins_pending: bool) -> DevLaunchPlan {
    if plugins_pending {
        DevLaunchPlan::OpenDevRecovery
    } else if channel == UpdateChannel::Developer {
        DevLaunchPlan::OpenDevCheck
    } else {
        DevLaunchPlan::OpenStableUpdates
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::parse_apply_uri;

    #[test]
    fn parses_valid_stable_and_developer_notification_ids() {
        assert_eq!(parse_notify_id("v0.8.9"), Some(UpdateNotice::Stable("v0.8.9".into())));
        assert_eq!(parse_notify_id("0.8.9"), Some(UpdateNotice::Stable("v0.8.9".into())));
        assert_eq!(parse_notify_id("dev-D1CCF22"), Some(UpdateNotice::DevAvailable("d1ccf22".into())));
        assert_eq!(parse_notify_id("dev-d1ccf22-refresh"), Some(UpdateNotice::DevRefreshPending(Some("d1ccf22".into()))));
        assert_eq!(parse_notify_id("dev-refresh"), Some(UpdateNotice::DevRefreshPending(None)));
    }

    #[test]
    fn rejects_malformed_ids_and_keeps_dev_out_of_stable_apply_uri() {
        for bad in ["", "dev-", "dev-xyz1234", "dev-12345", "dev-d1ccf22 --lang=en", " dev-d1ccf22", "dev-d1ccf22-other", "dev-../../calc", "latest", "v0.8.9\n"] {
            assert_eq!(parse_notify_id(bad), None, "bad id: {bad:?}");
        }
        assert_eq!(parse_apply_uri("winrust-update://apply/dev-d1ccf22"), None);
        assert_eq!(parse_apply_uri("winrust-update://apply/dev-d1ccf22-refresh"), None);
        assert_eq!(parse_apply_uri("winrust-update://apply/dev-refresh"), None);
        assert_eq!(parse_apply_uri("winrust-update://dev/check"), None);
        assert_eq!(parse_apply_uri("winrust-update://dev/refresh"), None);
    }

    #[test]
    fn parses_only_strict_dev_uris_and_formats_safe_routes() {
        assert_eq!(parse_dev_uri("winrust-update://dev/check"), Some(DevNoticeAction::Check));
        assert_eq!(parse_dev_uri("\"WINRUST-UPDATE://dev/refresh/\""), Some(DevNoticeAction::Refresh));
        for bad in ["winrust-update://apply/v0.8.9", "winrust-update://dev/install", "winrust-update://dev/check?sha=abc", "winrust-update://dev/check --yes", "https://github.com/HuhDept/WinRust"] {
            assert_eq!(parse_dev_uri(bad), None, "bad uri: {bad:?}");
        }
        assert_eq!(format_notice_uri(&UpdateNotice::Stable("v0.8.9".into())), "winrust-update://apply/v0.8.9");
        assert_eq!(format_notice_uri(&UpdateNotice::DevAvailable("d1ccf22".into())), "winrust-update://dev/check");
        assert_eq!(format_notice_uri(&UpdateNotice::DevRefreshPending(Some("d1ccf22".into()))), "winrust-update://dev/refresh");
        assert_eq!(format_updater_args(&UpdateNotice::DevAvailable("d1ccf22".into())), vec!["--updater", "--dev-check"]);
        assert_eq!(format_updater_args(&UpdateNotice::DevRefreshPending(None)), vec!["--updater", "--dev-refresh"]);
    }

    #[test]
    fn stale_developer_notifications_follow_live_channel_and_pending_markers() {
        assert_eq!(resolve_dev_action(UpdateChannel::Developer, false), DevLaunchPlan::OpenDevCheck);
        assert_eq!(resolve_dev_action(UpdateChannel::Developer, true), DevLaunchPlan::OpenDevRecovery);
        assert_eq!(resolve_dev_action(UpdateChannel::Stable, true), DevLaunchPlan::OpenDevRecovery);
        assert_eq!(resolve_dev_action(UpdateChannel::Stable, false), DevLaunchPlan::OpenStableUpdates);
    }

    #[test]
    fn stable_filter_suppresses_dev_mode_and_respects_wait_baseline() {
        assert_eq!(filter_stable_release_for(Some("v0.9.0".into()), Some("v0.8.8"), None, false, UpdateChannel::Developer), None);
        assert_eq!(filter_stable_release_for(Some("v0.8.9".into()), Some("v0.8.8"), Some("v0.8.9"), false, UpdateChannel::Stable), None);
        assert_eq!(filter_stable_release_for(Some("v0.8.8".into()), Some("v0.8.7"), Some("v0.8.9"), false, UpdateChannel::Stable), None);
        assert_eq!(filter_stable_release_for(Some("v0.8.10".into()), Some("v0.8.8"), Some("v0.8.9"), false, UpdateChannel::Stable).as_deref(), Some("v0.8.10"));
        assert_eq!(filter_stable_release_for(Some("v0.8.9".into()), Some("v0.8.8"), None, false, UpdateChannel::Stable).as_deref(), Some("v0.8.9"));
        // Dev build carrying v0.9.0 waiting past v0.8.10 must accept Stable v0.9.0, suppress <= v0.8.10, and refuse v0.8.9.
        assert_eq!(filter_stable_release_for(Some("v0.9.0".into()), Some("v0.9.0"), Some("v0.8.10"), true, UpdateChannel::Stable).as_deref(), Some("v0.9.0"));
        assert_eq!(filter_stable_release_for(Some("v0.9.0".into()), Some("v0.9.0"), Some("v0.9.0"), true, UpdateChannel::Stable), None);
        assert_eq!(filter_stable_release_for(Some("v0.8.9".into()), Some("v0.9.0"), Some("v0.8.8"), true, UpdateChannel::Stable), None);
        assert_eq!(filter_stable_release_for(Some("v0.9.0".into()), Some("v0.9.0"), None, true, UpdateChannel::Stable), None);
        assert_eq!(filter_stable_release_for(Some("v0.9.0".into()), Some("v0.9.0"), Some("v0.8.10"), false, UpdateChannel::Stable), None);
    }

    #[test]
    fn revocation_allows_downgrade_and_blocks_reoffering_revoked_candidate() {
        let rev = vec!["v0.9.2".to_string()];
        // Installed v0.9.2 is revoked -> non-revoked v0.9.1 is offered even as a downgrade and not "already installed".
        assert_eq!(
            filter_stable_release_with_revoked(Some("v0.9.1".into()), Some("v0.9.2"), None, false, UpdateChannel::Stable, &rev).as_deref(),
            Some("v0.9.1")
        );
        assert!(!is_target_already_installed("v0.9.2", "v0.9.1", &rev));
        // Revoked candidate itself is never offered.
        assert_eq!(
            filter_stable_release_with_revoked(Some("v0.9.2".into()), Some("v0.9.1"), None, false, UpdateChannel::Stable, &rev),
            None
        );
        // Non-revoked v0.9.3 does not downgrade to v0.9.1 and considers v0.9.1 already installed.
        assert_eq!(
            filter_stable_release_with_revoked(Some("v0.9.1".into()), Some("v0.9.3"), None, false, UpdateChannel::Stable, &rev),
            None
        );
        assert!(is_target_already_installed("v0.9.3", "v0.9.1", &rev));
        assert!(is_target_already_installed("v0.9.2", "v0.9.2", &rev));
    }
}
