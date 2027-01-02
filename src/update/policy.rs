//! Pure gradual rollout bucketing and signed release gate logic (`[[test]]` target, no `crate::` imports).
use sha2::{Digest, Sha256};
use std::{fs, path::Path};
use winrust_common::install::{parse_ver, write_atomic};

/// Deterministic per-machine, per-release bucket in `0..100`.
/// Hashing `machine_seed` with `version` reshuffles cohorts per release so the same machines are not permanently
/// in the earliest canary slice, while keeping rollout expansion (`10 -> 25 -> 50 -> 100`) strictly monotonic.
pub(crate) fn rollout_bucket(machine_seed: &str, version: &str) -> u8 {
    let mut h = Sha256::new();
    h.update(b"winrust-rollout-v1:");
    h.update(machine_seed.trim().to_ascii_lowercase().as_bytes());
    h.update(b":");
    h.update(version.trim().to_ascii_lowercase().as_bytes());
    let digest = h.finalize();
    let n = u64::from_le_bytes(digest[..8].try_into().expect("sha256 has 32 bytes"));
    (n % 100) as u8
}

/// Resolves a stable admin-owned rollout seed: prefers HKLM `MachineGuid` when provided, otherwise persists
/// a generated seed under `home_dir/rollout-seed.txt`.
pub(crate) fn machine_seed_in(home_dir: &Path, machine_guid: Option<&str>) -> String {
    if let Some(g) = machine_guid.map(str::trim).filter(|s| !s.is_empty()) {
        return g.to_ascii_lowercase();
    }
    let path = home_dir.join("rollout-seed.txt");
    if let Ok(raw) = fs::read_to_string(&path) {
        let s = raw.trim();
        if !s.is_empty() {
            return s.to_ascii_lowercase();
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let host = std::env::var("COMPUTERNAME").unwrap_or_default();
    let mut h = Sha256::new();
    h.update(nanos.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    h.update(host.as_bytes());
    let seed: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let _ = write_atomic(&path, &format!("{seed}\n"));
    seed
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReleaseGate {
    /// Proceed with normal version monotonicity checks.
    Allow,
    /// The signed manifest explicitly revokes the currently installed version; downgrade to `candidate` is authorized.
    AllowRevokedDowngrade,
    /// Candidate release has `rollout == 0` or explicitly revokes its own version.
    Halted,
    /// Candidate release was already recorded in local verified `revoked.txt`.
    AlreadyRevokedLocally,
    /// Background update skipped because this release previously failed health verification or was rolled back locally.
    BlockedAfterFailure,
    /// Background update deferred until the signed rollout percentage reaches this machine's bucket.
    DeferredRollout { bucket: u8, rollout: u8 },
}

pub(crate) struct GateInput<'a> {
    pub candidate: &'a str,
    pub rollout: u8,
    pub manifest_revoked: &'a [String],
    pub local_revoked: &'a [String],
    pub installed: Option<&'a str>,
    pub blocked_version: Option<&'a str>,
    pub manual: bool,
    pub machine_seed: &'a str,
}

fn same_ver(a: &str, b: &str) -> bool {
    parse_ver(a.trim()).zip(parse_ver(b.trim())).is_some_and(|(x, y)| x == y)
}

fn listed(versions: &[String], target: &str) -> bool {
    versions.iter().any(|v| same_ver(v, target))
}

/// Evaluates gradual rollout, signed stop/revocation, and post-rollback blocking before downloading any payload.
pub(crate) fn evaluate_release_gate(input: &GateInput<'_>) -> ReleaseGate {
    if input.rollout == 0 || listed(input.manifest_revoked, input.candidate) {
        return ReleaseGate::Halted;
    }
    if listed(input.local_revoked, input.candidate) {
        return ReleaseGate::AlreadyRevokedLocally;
    }
    if !input.manual && input.blocked_version.is_some_and(|b| same_ver(b, input.candidate)) {
        return ReleaseGate::BlockedAfterFailure;
    }
    if !input.manual && input.rollout < 100 {
        let bucket = rollout_bucket(input.machine_seed, input.candidate);
        if bucket >= input.rollout {
            return ReleaseGate::DeferredRollout { bucket, rollout: input.rollout };
        }
    }
    if let Some(cur) = input.installed
        && listed(input.manifest_revoked, cur)
        && parse_ver(input.candidate).zip(parse_ver(cur)).is_some_and(|(cand, inst)| cand < inst)
    {
        return ReleaseGate::AllowRevokedDowngrade;
    }
    ReleaseGate::Allow
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate<'a>(candidate: &'a str, rollout: u8) -> GateInput<'a> {
        GateInput {
            candidate,
            rollout,
            manifest_revoked: &[],
            local_revoked: &[],
            installed: Some("v0.9.1"),
            blocked_version: None,
            manual: false,
            machine_seed: "machine-alpha",
        }
    }

    #[test]
    fn rollout_bucket_is_deterministic_uniform_and_monotonic() {
        let b1 = rollout_bucket("seed-a", "v0.9.2");
        let b2 = rollout_bucket("SEED-A ", "V0.9.2");
        assert_eq!(b1, b2);
        assert!(b1 < 100);
        // Across 1000 distinct machines, ~10% fall below 10 (generous statistical bounds to avoid flakiness).
        let below10 = (0..1000).filter(|i| rollout_bucket(&format!("pc-{i}"), "v0.9.2") < 10).count();
        assert!((50..=170).contains(&below10), "unexpected rollout distribution: {below10}/1000");
        // Cohort reshuffles across versions (not identical for every machine).
        let changed = (0..50).filter(|i| rollout_bucket(&format!("pc-{i}"), "v0.9.2") != rollout_bucket(&format!("pc-{i}"), "v0.9.3")).count();
        assert!(changed > 40, "expected per-version reshuffle: {changed}/50");
        // Monotonicity: once bucket < rollout, increasing rollout keeps it allowed.
        for pct in (b1 + 1)..=100 {
            let mut g = gate("v0.9.2", pct);
            g.machine_seed = "seed-a";
            assert_eq!(evaluate_release_gate(&g), ReleaseGate::Allow);
        }
    }

    #[test]
    fn halted_and_locally_revoked_releases_are_blocked_even_on_manual_checks() {
        let mut g = gate("v0.9.2", 0);
        g.manual = true;
        assert_eq!(evaluate_release_gate(&g), ReleaseGate::Halted);

        let rev = vec!["v0.9.2".to_string()];
        let mut g = gate("v0.9.2", 100);
        g.manifest_revoked = &rev;
        g.manual = true;
        assert_eq!(evaluate_release_gate(&g), ReleaseGate::Halted);

        let mut g = gate("v0.9.2", 100);
        g.local_revoked = &rev;
        g.manual = true;
        assert_eq!(evaluate_release_gate(&g), ReleaseGate::AlreadyRevokedLocally);
    }

    #[test]
    fn background_rollout_and_blocked_version_gate_unattended_checks_while_manual_can_override() {
        let seed = "machine-beta";
        let bucket = rollout_bucket(seed, "v0.9.2");
        if bucket > 0 {
            let mut g = gate("v0.9.2", bucket);
            g.machine_seed = seed;
            assert_eq!(evaluate_release_gate(&g), ReleaseGate::DeferredRollout { bucket, rollout: bucket });
            g.manual = true;
            assert_eq!(evaluate_release_gate(&g), ReleaseGate::Allow);
        }

        let mut blocked = gate("v0.9.2", 100);
        blocked.blocked_version = Some("v0.9.2");
        assert_eq!(evaluate_release_gate(&blocked), ReleaseGate::BlockedAfterFailure);
        // Newer version is not blocked.
        blocked.candidate = "v0.9.3";
        assert_eq!(evaluate_release_gate(&blocked), ReleaseGate::Allow);
        // Manual retry of blocked version is allowed when not halted/revoked.
        blocked.candidate = "v0.9.2";
        blocked.manual = true;
        assert_eq!(evaluate_release_gate(&blocked), ReleaseGate::Allow);
    }

    #[test]
    fn signed_revocation_authorizes_downgrade_only_from_the_revoked_installed_version() {
        let rev = vec!["v0.9.2".to_string()];
        let mut g = gate("v0.9.1", 100);
        g.manifest_revoked = &rev;
        g.installed = Some("v0.9.2");
        assert_eq!(evaluate_release_gate(&g), ReleaseGate::AllowRevokedDowngrade);

        // Replaying the same v0.9.1 manifest against v0.9.3 must NOT authorize downgrade.
        g.installed = Some("v0.9.3");
        assert_eq!(evaluate_release_gate(&g), ReleaseGate::Allow);
    }

    #[test]
    fn machine_seed_prefers_guid_and_otherwise_persists_seed_file() {
        let d = std::env::temp_dir().join(format!("winrust-seed-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        assert_eq!(machine_seed_in(&d, Some("ABC-123")), "abc-123");
        assert!(!d.join("rollout-seed.txt").exists());
        let first = machine_seed_in(&d, None);
        let second = machine_seed_in(&d, Some("  "));
        assert_eq!(first, second);
        assert_eq!(first.len(), 64);
        let _ = fs::remove_dir_all(&d);
    }
}
