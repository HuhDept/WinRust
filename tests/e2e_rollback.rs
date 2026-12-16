//! E2E: a broken shell build must be rolled back to the previous binary in under 3 seconds.
//! The registry is not touched: everything lives in a temp directory.
#[path = "../src/update/swap.rs"]
mod swap;

use std::time::{Duration, Instant};
use swap::{sha256_file, swap_verified_with};

fn stage(name: &str, bytes: &[u8]) -> (std::path::PathBuf, std::path::PathBuf, [u8; 32]) {
    let dir = std::env::temp_dir().join(format!("winrust-e2e-rollback-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("shell.exe");
    let staged = dir.join("shell-new.exe");
    std::fs::write(&target, b"the previous good binary").unwrap();
    std::fs::write(&staged, bytes).unwrap();
    let sha = sha256_file(&staged).unwrap();
    (target, staged, sha)
}

fn cleanup(target: &std::path::Path) {
    let _ = std::fs::remove_dir_all(target.parent().unwrap());
}

#[test]
fn rollback_restores_the_old_binary_in_under_three_seconds() {
    let (target, staged, sha) = stage("broken", b"the new, broken binary");
    let started = Instant::now();
    let res = swap_verified_with(&staged, &sha, std::slice::from_ref(&target), &|| {
        Err("simulated crash".into())
    });
    assert!(res.is_err());
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "rollback took {:?}",
        started.elapsed()
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"the previous good binary");
    assert!(!target.with_extension("old").exists());
    cleanup(&target);
}

#[test]
fn healthy_swap_keeps_the_new_binary() {
    let (target, staged, sha) = stage("healthy", b"the new, healthy binary");
    let res = swap_verified_with(&staged, &sha, std::slice::from_ref(&target), &|| Ok(()));
    assert!(res.is_ok(), "{res:?}");
    assert_eq!(std::fs::read(&target).unwrap(), b"the new, healthy binary");
    assert!(!target.with_extension("old").exists());
    cleanup(&target);
}

#[test]
fn drifted_sha_refuses_to_swap() {
    let (target, staged, _sha) = stage("drift", b"tampered between download and swap");
    let wrong = [7u8; 32];
    let res = swap_verified_with(&staged, &wrong, std::slice::from_ref(&target), &|| Ok(()));
    assert!(res.is_err());
    // nothing was touched
    assert_eq!(std::fs::read(&target).unwrap(), b"the previous good binary");
    cleanup(&target);
}
