//! The signed update manifest. A release carries `manifest.txt`/`manifest.sig` (x64) and `manifest-arm64.txt`/`manifest-arm64.sig` (ARM64),
//! where each `.sig` is the hex ed25519 signature of the exact manifest bytes made with the owner's private key by `winrust-sign`. The installer holds only the public key, so a
//! swapped release asset fails the signature and nothing is installed. Also a test target (no crate:: imports here).
//!
//!   winrust-manifest 1
//!   version v0.5.4
//!   [rollout 0..100]              optional: 0 = halted, 1..99 = gradual rollout %, default 100
//!   [revoke v0.5.3]               optional (repeatable): explicitly revoked release version
//!   <sha256 hex> <file name>      one line per released exe
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};

pub(crate) struct Manifest {
    pub version: String,
    pub rollout: u8,
    pub revoked: Vec<String>,
    pub files: Vec<(String, String)>, // (sha256 hex lower-case, file name)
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

/// `v0.5.4` -> [0, 5, 4]; compared lexicographically.
pub(crate) fn ver(s: &str) -> Option<Vec<u64>> {
    s.strip_prefix('v')?.split('.').map(|p| p.parse().ok()).collect()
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

/// Signature first, then the contents: nothing from an unsigned file is looked at.
pub(crate) fn verify(text: &[u8], sig_hex: &str, key_hex: &str) -> Result<Manifest, String> {
    let key: [u8; 32] = unhex(key_hex.trim()).and_then(|k| k.try_into().ok()).ok_or("bad public key")?;
    let key = VerifyingKey::from_bytes(&key).map_err(|_| "bad public key")?;
    let sig: [u8; 64] = unhex(sig_hex.trim()).and_then(|s| s.try_into().ok()).ok_or("bad signature format")?;
    key.verify(text, &Signature::from_bytes(&sig)).map_err(|_| "signature does not match: the release was not signed by the owner")?;
    parse(std::str::from_utf8(text).map_err(|_| "manifest is not UTF-8")?)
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
    let mut rollout: Option<u8> = None;
    let mut revoked: Vec<String> = vec![];
    let mut files = vec![];
    for l in lines {
        if files.is_empty() {
            if let Some(raw) = l.strip_prefix("rollout ") {
                if rollout.is_some() {
                    return Err("duplicate rollout line".into());
                }
                rollout = Some(parse_rollout(raw).ok_or_else(|| format!("bad rollout line: {l}"))?);
                continue;
            }
            if let Some(raw) = l.strip_prefix("revoke ") {
                if raw != raw.trim() || ver(raw).is_none() {
                    return Err(format!("bad revoke line: {l}"));
                }
                if !revoked.iter().any(|r| r == raw) {
                    revoked.push(raw.to_string());
                }
                continue;
            }
        }
        let (sha, name) = l.split_once(' ').ok_or_else(|| format!("bad manifest line: {l}"))?;
        if sha.len() != 64 || unhex(sha).is_none() || !safe_name(name) {
            return Err(format!("bad manifest line: {l}"));
        }
        files.push((sha.to_ascii_lowercase(), name.to_string()));
    }
    Ok(Manifest { version: version.to_string(), rollout: rollout.unwrap_or(100), revoked, files })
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
    fn optional_rollout_and_revoke_directives_verify_and_reject_malformed_lines() {
        // Legacy manifests without directives default to rollout 100 and empty revoked list.
        let (t, s, k) = signed(GOOD);
        let m = verify(&t, &s, &k).unwrap();
        assert_eq!(m.rollout, 100);
        assert!(m.revoked.is_empty());

        let staged = format!(
            "winrust-manifest 1\nversion v0.9.2\nrollout 25\nrevoke v0.9.1\nrevoke v0.9.0\nrevoke v0.9.1\n{} WinRust.exe\n",
            "a".repeat(64)
        );
        let (t, s, k) = signed(&staged);
        let m = verify(&t, &s, &k).unwrap();
        assert_eq!(m.rollout, 25);
        assert_eq!(m.revoked, vec!["v0.9.1", "v0.9.0"]);

        let halted = format!("winrust-manifest 1\nversion v0.9.2\nrollout 0\n{} WinRust.exe\n", "a".repeat(64));
        let (t, s, k) = signed(&halted);
        assert_eq!(verify(&t, &s, &k).unwrap().rollout, 0);

        let self_rev = format!("winrust-manifest 1\nversion v0.9.2\nrevoke v0.9.2\n{} WinRust.exe\n", "a".repeat(64));
        let (t, s, k) = signed(&self_rev);
        assert_eq!(verify(&t, &s, &k).unwrap().revoked, vec!["v0.9.2"]);

        // Malformed directives, duplicates, or directives placed after file lines must fail even if signed.
        let bad_cases = [
            format!("winrust-manifest 1\nversion v0.9.2\nrollout 101\n{} WinRust.exe\n", "a".repeat(64)),
            format!("winrust-manifest 1\nversion v0.9.2\nrollout 01\n{} WinRust.exe\n", "a".repeat(64)),
            format!("winrust-manifest 1\nversion v0.9.2\nrollout +10\n{} WinRust.exe\n", "a".repeat(64)),
            format!("winrust-manifest 1\nversion v0.9.2\nrollout 10\nrollout 20\n{} WinRust.exe\n", "a".repeat(64)),
            format!("winrust-manifest 1\nversion v0.9.2\nrevoke 0.9.1\n{} WinRust.exe\n", "a".repeat(64)),
            format!("winrust-manifest 1\nversion v0.9.2\nrevoke v0.9.1 extra\n{} WinRust.exe\n", "a".repeat(64)),
            format!("winrust-manifest 1\nversion v0.9.2\n{} WinRust.exe\nrollout 10\n", "a".repeat(64)),
            format!("winrust-manifest 1\nversion v0.9.2\n{} WinRust.exe\nrevoke v0.9.1\n", "a".repeat(64)),
        ];
        for body in bad_cases {
            let (t, s, k) = signed(&body);
            assert!(verify(&t, &s, &k).is_err(), "expected error for:\n{body}");
        }
    }
}
