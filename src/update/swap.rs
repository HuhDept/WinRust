//! Replaces installed exes with a downloaded one, all targets or none. A running exe cannot be overwritten but can be
//! renamed: the old one becomes `<name>.old` (deleted by the next run). The new file is staged as `<name>.new` first and
//! moved in with one rename, so a power cut never leaves a half-written exe. Also a test target (std only).
use std::{
    fs,
    path::{Path, PathBuf},
};

fn with_ext(p: &Path, ext: &str) -> PathBuf {
    PathBuf::from(format!("{}.{ext}", p.display()))
}

/// A free name for the old file: a previous `.old` may still belong to a running program.
fn aside(dst: &Path) -> PathBuf {
    let old = with_ext(dst, "old");
    let _ = fs::remove_file(&old);
    if !old.exists() {
        return old;
    }
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    with_ext(dst, &format!("old{t}"))
}

pub(crate) fn swap_all(new: &Path, targets: &[PathBuf]) -> Result<(), String> {
    let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    for t in targets {
        let stage = with_ext(t, "new");
        if let Err(e) = fs::copy(new, &stage) {
            targets
                .iter()
                .for_each(|t| drop(fs::remove_file(with_ext(t, "new"))));
            return Err(err(t, e));
        }
    }
    let mut done: Vec<(&PathBuf, PathBuf)> = vec![];
    for t in targets {
        let old = aside(t);
        let moved = fs::rename(t, &old).map_err(|e| err(t, e)).and_then(|_| {
            fs::rename(with_ext(t, "new"), t).map_err(|e| {
                let _ = fs::rename(&old, t);
                err(t, e)
            })
        });
        match moved {
            Ok(()) => done.push((t, old)),
            Err(e) => {
                for (d, o) in done.iter().rev() {
                    let _ = fs::rename(o, d);
                }
                targets
                    .iter()
                    .for_each(|t| drop(fs::remove_file(with_ext(t, "new"))));
                return Err(e);
            }
        }
    }
    Ok(())
}

/// SHA-256 of a staged file; the updater refuses to swap a payload whose digest drifted.
#[cfg_attr(test, allow(dead_code))] // unused inside the [[test]] mirrors of this module
pub(crate) fn sha256_file(p: &std::path::Path) -> Result<[u8; 32], String> {
    let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    std::io::copy(&mut f, &mut h).map_err(|e| e.to_string())?;
    Ok(h.finalize().into())
}

/// The health probe for a live swap: the freshly swapped shell must answer a Ping within 3 s.
#[cfg_attr(test, allow(dead_code))] // the [[test]] mirrors never probe a live shell
fn health_ping() -> Result<(), String> {
    winrust_common::reshell_ipc::ping(std::time::Duration::from_secs(3)).map_err(|e| e.to_string())
}

/// TransactionalSwap: verify SHA-256, rename the old builds aside, place the staged ones, then
/// healthcheck the shell; a failed probe rolls every target back to its `.old` binary.
/// Every `.old`/`.old<ts>` backup of a target, oldest first.
#[cfg_attr(test, allow(dead_code))] // the [[test]] mirrors never roll back
fn backups(t: &Path) -> Vec<PathBuf> {
    let stem = t
        .file_name()
        .map_or_else(String::new, |s| format!("{}.", s.to_string_lossy()));
    let mut out: Vec<PathBuf> = fs::read_dir(t.parent().unwrap_or(Path::new(".")))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let n = p
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let s = n.get(stem.len()..).unwrap_or("");
            n.starts_with(&stem) && (s == "old" || s.starts_with("old"))
        })
        .collect();
    out.sort();
    out
}

/// Put the newest backup back in place.
#[cfg_attr(test, allow(dead_code))] // the [[test]] mirrors never roll back
fn rollback_target(t: &Path) -> Result<(), std::io::Error> {
    match backups(t).pop() {
        Some(old) => fs::rename(old, t),
        None => Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no backup to roll back to",
        )),
    }
}

#[cfg_attr(test, allow(dead_code))]
/// Decode a manifest sha256 hex line into the 32-byte digest. // unused inside the [[test]] mirrors of this module
pub(crate) fn unhex32(s: &str) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

#[cfg_attr(test, allow(dead_code))] // the [[test]] mirrors exercise swap_verified_with directly
pub(crate) fn swap_verified(
    new: &std::path::Path,
    expected_sha: &[u8; 32],
    targets: &[std::path::PathBuf],
) -> Result<(), String> {
    swap_verified_with(new, expected_sha, targets, &health_ping)
}

pub(crate) fn swap_verified_with(
    new: &std::path::Path,
    expected_sha: &[u8; 32],
    targets: &[std::path::PathBuf],
    health: &dyn Fn() -> Result<(), String>,
) -> Result<(), String> {
    let got = sha256_file(new)?;
    if got != *expected_sha {
        return Err("staged binary hash mismatch: refusing to swap".into());
    }
    swap_all(new, targets)?;
    if let Err(e) = health() {
        // the new build does not come up: put the previous binaries back
        let mut bad = Vec::new();
        for t in targets {
            if let Err(r) = rollback_target(t) {
                bad.push(format!("{}: {r}", t.display()));
            }
        }
        return Err(if bad.is_empty() {
            format!("healthcheck failed ({e}); rolled back all targets")
        } else {
            format!(
                "healthcheck failed ({e}); rollback errors: {}",
                bad.join("; ")
            )
        });
    }
    for t in targets {
        for b in backups(t) {
            let _ = std::fs::remove_file(b); // success: no need to keep the backup
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winrust-swap-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn all_targets_get_the_new_file_and_keep_the_old_one_aside() {
        let d = dir("ok");
        let (a, b, n) = (d.join("a.exe"), d.join("b.exe"), d.join("n"));
        fs::write(&a, "old").unwrap();
        fs::write(&b, "old").unwrap();
        fs::write(&n, "new").unwrap();
        swap_all(&n, &[a.clone(), b.clone()]).unwrap();
        assert_eq!(
            (
                fs::read_to_string(&a).unwrap(),
                fs::read_to_string(&b).unwrap()
            ),
            ("new".into(), "new".into())
        );
        assert_eq!(fs::read_to_string(d.join("a.exe.old")).unwrap(), "old");
        assert!(!d.join("a.exe.new").exists());
    }

    #[test]
    fn a_failure_on_the_second_target_restores_the_first() {
        let d = dir("fail");
        let (a, b, n) = (d.join("a.exe"), d.join("b.exe"), d.join("n")); // b.exe does not exist: its rename fails
        fs::write(&a, "old").unwrap();
        fs::write(&n, "new").unwrap();
        assert!(swap_all(&n, &[a.clone(), b]).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), "old");
        assert!(!d.join("a.exe.new").exists() && !d.join("b.exe.new").exists());
    }

    #[test]
    fn a_failed_copy_touches_nothing() {
        let d = dir("copy");
        let (a, n) = (d.join("a.exe"), d.join("n"));
        fs::write(&a, "old").unwrap();
        fs::write(&n, "new").unwrap();
        assert!(swap_all(&n, &[a.clone(), d.join("no-such-dir").join("b.exe")]).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), "old");
        assert!(!d.join("a.exe.new").exists());
    }
}
