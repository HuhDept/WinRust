//! The signed update manifest and optional signed release policy.
//! A release carries `manifest.txt`/`manifest.sig` (x64) and `manifest-arm64.txt`/`manifest-arm64.sig` (ARM64),
//! where each `.sig` is the hex ed25519 signature of the exact bytes made with the owner's private key by `winrust-sign`.
//! Optional rollout/revocation directives live in a separate signed `policy.txt`/`policy.sig` bound to `version` so
//! `manifest.txt` stays 100% compatible with pre-policy clients. Also a test target (no crate:: imports here).
//!
//!   winrust-manifest 1
//!   version v0.5.4
//!   <sha256 hex> <file name>      one line per released exe
//!
//!   winrust-policy 1
//!   version v0.5.4
//!   [rollout 0..100]              optional: 0 = halted, 1..99 = gradual rollout %, default 100
//!   [revoke v0.5.3]               optional (repeatable): explicitly revoked release version
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};

pub(crate) struct Manifest {
    pub version: String,
    pub files: Vec<(String, String)>, // (sha256 hex lower-case, file name)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReleasePolicy {
    pub version: String,
    pub rollout: u8,
    pub revoked: Vec<String>,
}

impl ReleasePolicy {
    pub(crate) fn default_for(version: String) -> Self {
        Self { version, rollout: 100, revoked: Vec::new() }
    }
}

pub(crate) fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub(crate) fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// `v0.5.4` -> [0, 5, 4]; compared lexicographically. Rejects signs, whitespace, and non-digit parts.
pub(crate) fn ver(s: &str) -> Option<Vec<u64>> {
    let rest = s.strip_prefix('v')?;
    if rest.is_empty() {
        return None;
    }
    rest.split('.')
        .map(|p| (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).then(|| p.parse().ok()).flatten())
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum VersionAction {
    Rollback,
    UpToDate,
    Proceed,
}

/// Decides whether `new_v` is a rollback, already completely installed, or should be applied.
/// `recorded` is `version.txt` (written only after every file in a release succeeded);
/// `running_own` is the installed `WinRust.exe`'s own version when running from Program Files.
///
/// Rollbacks are checked against the highest known version so a fresh install or newer `WinRust.exe`
/// never downgrades (#429). Up-to-date skips trust `recorded` when present so a partial update that
/// replaced `WinRust.exe` before another file failed still retries the remaining files (#648).
pub(crate) fn version_action(new_v: &[u64], recorded: Option<&[u64]>, running_own: Option<&[u64]>) -> VersionAction {
    if recorded.max(running_own).is_some_and(|floor| new_v < floor) {
        return VersionAction::Rollback;
    }
    if recorded.or(running_own).is_some_and(|done| new_v == done) {
        return VersionAction::UpToDate;
    }
    VersionAction::Proceed
}

/// `version.txt` names an older release than the installer that has just put itself in place.
pub(crate) fn marker_outdated(recorded: &str, own: &str) -> bool {
    ver(recorded.trim()).zip(ver(own)).is_some_and(|(recorded, own)| own > recorded)
}

pub(crate) fn sha256_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

fn verify_sig(text: &[u8], sig_hex: &str, key_hex: &str) -> Result<(), String> {
    let key: [u8; 32] = unhex(key_hex.trim()).and_then(|k| k.try_into().ok()).ok_or("bad public key")?;
    let key = VerifyingKey::from_bytes(&key).map_err(|_| "bad public key")?;
    let sig: [u8; 64] = unhex(sig_hex.trim()).and_then(|s| s.try_into().ok()).ok_or("bad signature format")?;
    key.verify(text, &Signature::from_bytes(&sig)).map_err(|_| "signature does not match: the release was not signed by the owner".into())
}

/// Signature first, then the contents: nothing from an unsigned file is looked at.
pub(crate) fn verify(text: &[u8], sig_hex: &str, key_hex: &str) -> Result<Manifest, String> {
    verify_sig(text, sig_hex, key_hex)?;
    parse(std::str::from_utf8(text).map_err(|_| "manifest is not UTF-8")?)
}

/// Verifies the Ed25519 signature of `policy.txt`, parses its directives, and enforces that its `version`
/// matches `expected_version` (preventing mix-and-match/replay of another release's policy).
pub(crate) fn verify_policy(text: &[u8], sig_hex: &str, key_hex: &str, expected_version: &str) -> Result<ReleasePolicy, String> {
    verify_sig(text, sig_hex, key_hex)?;
    parse_policy(std::str::from_utf8(text).map_err(|_| "policy is not UTF-8")?, expected_version)
}

/// A name ends up in a path and a URL: plain file names only.
fn safe_name(n: &str) -> bool {
    n.to_ascii_lowercase().ends_with(".exe") && !n.contains("..") && !n.starts_with(' ') && n.chars().all(|c| c.is_ascii_alphanumeric() || " ._-".contains(c))
}

/// Strict `0..=100` integer without signs, whitespace, or leading zeroes (except `"0"`).
fn parse_rollout(raw: &str) -> Option<u8> {
    if raw == "0" {
        return Some(0);
    }
    if raw.is_empty() || raw.starts_with('0') || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u8>().ok().filter(|&n| n <= 100)
}

fn parse(text: &str) -> Result<Manifest, String> {
    let mut lines = text.lines().map(str::trim_end).filter(|l| !l.is_empty());
    if lines.next() != Some("winrust-manifest 1") {
        return Err("not a WinRust manifest".into());
    }
    let version = lines.next().and_then(|l| l.strip_prefix("version ")).filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))).ok_or("manifest has no version")?;
    let mut files = vec![];
    for l in lines {
        let (sha, name) = l.split_once(' ').ok_or_else(|| format!("bad manifest line: {l}"))?;
        if sha.len() != 64 || unhex(sha).is_none() || !safe_name(name) {
            return Err(format!("bad manifest line: {l}"));
        }
        files.push((sha.to_ascii_lowercase(), name.to_string()));
    }
    Ok(Manifest { version: version.to_string(), files })
}

fn parse_policy(text: &str, expected_version: &str) -> Result<ReleasePolicy, String> {
    let expected_v = ver(expected_version).ok_or("manifest version is not valid")?;
    let mut lines = text.lines().map(str::trim_end).filter(|l| !l.is_empty());
    if lines.next() != Some("winrust-policy 1") {
        return Err("not a WinRust release policy".into());
    }
    let version = lines.next().and_then(|l| l.strip_prefix("version ")).ok_or("policy has no version")?;
    if version != version.trim() || ver(version).as_deref() != Some(expected_v.as_slice()) {
        return Err(format!("policy version {version} does not match manifest version {expected_version}"));
    }
    let mut rollout: Option<u8> = None;
    let mut revoked = Vec::new();
    for l in lines {
        if let Some(raw) = l.strip_prefix("rollout ") {
            if rollout.is_some() {
                return Err("duplicate rollout line".into());
            }
            rollout = Some(parse_rollout(raw).ok_or_else(|| format!("bad rollout line: {l}"))?);
        } else if let Some(raw) = l.strip_prefix("revoke ") {
            if raw != raw.trim() || ver(raw).is_none() {
                return Err(format!("bad revoke line: {l}"));
            }
            if !revoked.iter().any(|r| r == raw) {
                revoked.push(raw.to_string());
            }
        } else {
            return Err(format!("bad policy line: {l}"));
        }
    }
    Ok(ReleasePolicy { version: version.to_string(), rollout: rollout.unwrap_or(100), revoked })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn signed(text: &str) -> (Vec<u8>, String, String) {
        let k = SigningKey::from_bytes(&[7; 32]);
        (text.as_bytes().to_vec(), hex(&k.sign(text.as_bytes()).to_bytes()), hex(k.verifying_key().as_bytes()))
    }

    const GOOD: &str = "winrust-manifest 1\nversion v0.5.4\n\
        e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 topbar.exe\n\
        e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 Task manager.exe\n";

    #[test]
    fn signed_manifest_is_read() {
        let (t, s, k) = signed(GOOD);
        let m = verify(&t, &s, &k).unwrap();
        assert_eq!(m.version, "v0.5.4");
        assert_eq!(m.files.len(), 2);
        assert_eq!(m.files[1].1, "Task manager.exe");
        assert_eq!(sha256_hex(b""), m.files[0].0);
    }

    #[test]
    fn changed_byte_or_other_key_is_refused() {
        let (mut t, s, k) = signed(GOOD);
        t[30] ^= 1;
        assert!(verify(&t, &s, &k).is_err());
        let (t, s, _) = signed(GOOD);
        let other = hex(SigningKey::from_bytes(&[8; 32]).verifying_key().as_bytes());
        assert!(verify(&t, &s, &other).is_err());
    }

    #[test]
    fn unsafe_names_are_refused_even_when_signed() {
        for bad in [r"..\x.exe", "a/b.exe", "evil.dll", r"C:\x.exe"] {
            let (t, s, k) = signed(&format!("winrust-manifest 1\nversion v1\n{} {bad}\n", "0".repeat(64)));
            assert!(verify(&t, &s, &k).is_err(), "{bad}");
        }
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(ver("v0.10.0") > ver("v0.9.9"));
        assert!(ver("v0.5.4") == ver("v0.5.4"));
        assert_eq!(ver("0.5.4"), None);
        assert_eq!(ver("v1.x"), None);
        assert_eq!(ver("v+0.9.1"), None);
        assert_eq!(ver("v0.+9.1"), None);
        assert_eq!(ver("v"), None);
    }

    #[test]
    fn a_hand_run_newer_installer_outdates_the_marker() {
        assert!(marker_outdated("v0.8.4\n", "v0.8.5"));
        assert!(!marker_outdated("v0.8.5", "v0.8.5"));
        assert!(!marker_outdated("v0.8.6", "v0.8.5"));
        assert!(!marker_outdated("", "v0.8.5"));
    }

    #[test]
    fn hex_roundtrip() {
        assert_eq!(unhex(&hex(&[0, 255, 16])), Some(vec![0, 255, 16]));
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
    }

    #[test]
    fn partial_update_retries_when_exe_is_newer_than_version_file() {
        let v3 = ver("v0.8.3").unwrap();
        let v4 = ver("v0.8.4").unwrap();
        let v5 = ver("v0.8.5").unwrap();
        // WinRust.exe updated to v0.8.4, another plugin failed so version.txt stayed at v0.8.3 (#648)
        assert_eq!(version_action(&v4, Some(&v3), Some(&v4)), VersionAction::Proceed);
        // Rollback below the already-updated WinRust.exe is still refused (#429)
        assert_eq!(version_action(&v3, Some(&v3), Some(&v4)), VersionAction::Rollback);
        // A still-newer release also proceeds
        assert_eq!(version_action(&v5, Some(&v3), Some(&v4)), VersionAction::Proceed);
    }

    #[test]
    fn fresh_and_complete_installs_keep_existing_version_guards() {
        let v3 = ver("v0.8.3").unwrap();
        let v4 = ver("v0.8.4").unwrap();
        let v5 = ver("v0.8.5").unwrap();
        // Fresh install before version.txt exists (#429)
        assert_eq!(version_action(&v3, None, Some(&v4)), VersionAction::Rollback);
        assert_eq!(version_action(&v4, None, Some(&v4)), VersionAction::UpToDate);
        assert_eq!(version_action(&v5, None, Some(&v4)), VersionAction::Proceed);
        // Complete install with matching version.txt
        assert_eq!(version_action(&v3, Some(&v4), Some(&v4)), VersionAction::Rollback);
        assert_eq!(version_action(&v4, Some(&v4), Some(&v4)), VersionAction::UpToDate);
        assert_eq!(version_action(&v5, Some(&v4), Some(&v4)), VersionAction::Proceed);
        // Running from outside Program Files (running_own is None)
        assert_eq!(version_action(&v4, Some(&v4), None), VersionAction::UpToDate);
        assert_eq!(version_action(&v4, None, None), VersionAction::Proceed);
    }

    #[test]
    fn signed_policy_verifies_version_binding_and_rejects_tamper_or_malformed_lines() {
        assert_eq!(
            ReleasePolicy::default_for("v0.9.2".into()),
            ReleasePolicy { version: "v0.9.2".into(), rollout: 100, revoked: vec![] }
        );
        let (t, s, k) = signed("winrust-policy 1\nversion v0.9.2\nrollout 25\nrevoke v0.9.1\nrevoke v0.9.0\nrevoke v0.9.1\n");
        let p = verify_policy(&t, &s, &k, "v0.9.2").unwrap();
        assert_eq!(p, ReleasePolicy { version: "v0.9.2".into(), rollout: 25, revoked: vec!["v0.9.1".into(), "v0.9.0".into()] });
        // Version mismatch fails closed (prevents replaying another release's policy.txt).
        assert!(verify_policy(&t, &s, &k, "v0.9.3").is_err());
        // Tampered policy fails signature check.
        let mut bad_t = t.clone();
        bad_t[20] ^= 1;
        assert!(verify_policy(&bad_t, &s, &k, "v0.9.2").is_err());

        let (t, s, k) = signed("winrust-policy 1\nversion v0.9.2\nrollout 0\n");
        assert_eq!(verify_policy(&t, &s, &k, "v0.9.2").unwrap().rollout, 0);

        let (t, s, k) = signed("winrust-policy 1\nversion v0.9.2\nrevoke v0.9.2\n");
        assert_eq!(verify_policy(&t, &s, &k, "v0.9.2").unwrap().revoked, vec!["v0.9.2"]);

        // Malformed directives, duplicates, or unknown lines must fail closed even when signed.
        let bad_cases = [
            "winrust-manifest 1\nversion v0.9.2\n",
            "winrust-policy 1\nversion v0.9.2\nrollout 101\n",
            "winrust-policy 1\nversion v0.9.2\nrollout 01\n",
            "winrust-policy 1\nversion v0.9.2\nrollout +10\n",
            "winrust-policy 1\nversion v0.9.2\nrollout 10\nrollout 20\n",
            "winrust-policy 1\nversion v0.9.2\nrevoke 0.9.1\n",
            "winrust-policy 1\nversion v0.9.2\nrevoke v+0.9.1\n",
            "winrust-policy 1\nversion v0.9.2\nrevoke v0.9.1 extra\n",
            "winrust-policy 1\nversion v0.9.2\nunknown directive\n",
        ];
        for body in bad_cases {
            let (t, s, k) = signed(body);
            assert!(verify_policy(&t, &s, &k, "v0.9.2").is_err(), "expected error for:\n{body}");
        }
        // manifest.txt itself stays strictly free of inline directives for legacy client compatibility.
        let inline = format!("winrust-manifest 1\nversion v0.9.2\nrollout 25\n{} WinRust.exe\n", "a".repeat(64));
        let (t, s, k) = signed(&inline);
        assert!(verify(&t, &s, &k).is_err());
    }
}
