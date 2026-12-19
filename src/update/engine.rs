//! Release update orchestration separated from curl.exe and system paths behind `ReleaseTransport`.
//! Also a standalone test target (`[[test]] name = "update-engine"` in Cargo.toml).
use std::{
    fs,
    path::{Path, PathBuf},
};
use winrust_common::tf;

#[cfg(not(test))]
use super::{manifest, swap};
#[cfg(test)]
#[allow(dead_code)]
#[path = "manifest.rs"]
mod manifest;
#[cfg(test)]
#[allow(dead_code)]
#[path = "swap.rs"]
mod swap;

use manifest::{VersionAction, sha256_hex, ver, version_action, verify};
use swap::swap_all;

/// Downloads a release artifact from `url` into `dst`.
pub(crate) trait ReleaseTransport {
    fn fetch(&self, url: &str, dst: &Path) -> Result<(), String>;
}

/// Whether an installed target should be replaced, or (for newly bundled companions) installed alongside its host plugin.
pub(crate) fn needs_update(name: &str, t: &Path, sha: &str) -> bool {
    match fs::read(t) {
        Ok(b) => sha256_hex(&b) != sha,
        // a companion that a newer release added to an installed plugin (lives in the same folder as its host exe)
        Err(_) => !t.exists() && match name {
            "oxid-settings.exe" => t.parent().is_some_and(|d| d.join("topbar.exe").is_file()),
            "rs-wallpaper.exe" => t.parent().is_some_and(|d| d.join("rust-settings.exe").is_file()),
            _ => false,
        },
    }
}

/// Swaps existing targets atomically and copies any newly bundled companion target that is not yet on disk.
pub(crate) fn apply_targets(tmp: &Path, targets: &[PathBuf], place_missing: &impl Fn(&Path, &Path) -> Result<(), String>) -> Result<(), String> {
    let (existing, missing): (Vec<PathBuf>, Vec<PathBuf>) = targets.iter().cloned().partition(|t| t.exists());
    if !existing.is_empty() {
        swap_all(tmp, &existing)?;
    }
    for t in &missing {
        place_missing(tmp, t)?;
    }
    Ok(())
}

/// Fetches and verifies the latest signed manifest, returning its version string only when newer than `current_ver`.
pub(crate) fn latest_newer_version(base: &str, work: &Path, key: &str, current_ver: &str, transport: &impl ReleaseTransport) -> Option<String> {
    let (mt, ms) = (work.join("manifest.txt"), work.join("manifest.sig"));
    transport.fetch(&format!("{base}/latest/download/manifest.txt"), &mt).ok()?;
    transport.fetch(&format!("{base}/latest/download/manifest.sig"), &ms).ok()?;
    let m = verify(&fs::read(&mt).ok()?, &fs::read_to_string(&ms).ok()?, key).ok()?;
    (ver(&m.version)? > ver(current_ver)?).then_some(m.version)
}

/// Runs one signed-manifest release check and applies any outdated or companion targets.
pub(crate) fn check_release(
    base: &str,
    work: &Path,
    home: &Path,
    running_own: Option<&[u64]>,
    key: &str,
    transport: &impl ReleaseTransport,
    resolve_targets: &impl Fn(&str) -> Vec<PathBuf>,
    place_missing: &impl Fn(&Path, &Path) -> Result<(), String>,
) -> Result<String, String> {
    let (mt, ms) = (work.join("manifest.txt"), work.join("manifest.sig"));
    transport.fetch(&format!("{base}/latest/download/manifest.txt"), &mt)?;
    transport.fetch(&format!("{base}/latest/download/manifest.sig"), &ms)?;
    let text = fs::read(&mt).map_err(|e| e.to_string())?;
    let sig = fs::read_to_string(&ms).map_err(|e| e.to_string())?;
    let m = verify(&text, &sig, key)?;
    // Only a newer release replaces anything: an older signed manifest is a rollback attack, an equal one would
    // overwrite a local build of the same version.
    let new_v = ver(&m.version).ok_or("manifest version is not like v1.2.3")?;
    let vfile = home.join("version.txt");
    let recorded = fs::read_to_string(&vfile).ok().and_then(|s| ver(s.trim()));
    match version_action(&new_v, recorded.as_deref(), running_own) {
        VersionAction::Rollback => {
            return Err(tf!("{}: релиз старше установленного, отказ", "{}: older than the installed release, refused", ja: "{}: インストール済みのリリースより古いため拒否しました", pt: "{}: mais antiga que a versão instalada, recusada", zh: "{}：比已安装的版本旧，已拒绝", es: "{}: es anterior a la versión instalada, rechazada", de: "{}: Version älter als die installierte, abgelehnt", fr: "{} : version antérieure à celle installée, mise à jour refusée", tr: "{}: kurulu sürümden eski; reddedildi", tw: "{}：版本舊於目前已安裝的發行版本，已拒絕", m.version));
        }
        VersionAction::UpToDate => {
            return Ok(tf!("{}: всё актуально", "{}: up to date", ja: "{}: 最新です", pt: "{}: atualizado", zh: "{}：已是最新", es: "{}: al día", de: "{}: auf dem neuesten Stand", fr: "{} : à jour", tr: "{}: güncel", tw: "{}：已是最新版本", m.version));
        }
        VersionAction::Proceed => {}
    }
    let (mut done, mut errs) = (vec![], vec![]);
    for (sha, name) in &m.files {
        let stale: Vec<PathBuf> = resolve_targets(name).into_iter().filter(|t| needs_update(name, t, sha)).collect();
        if stale.is_empty() {
            continue; // not installed, or already this version
        }
        let tmp = work.join(name);
        // GitHub turns spaces in asset names into dots
        let got = transport.fetch(&format!("{base}/download/{}/{}", m.version, name.replace(' ', ".")), &tmp).and_then(|_| {
            let b = fs::read(&tmp).map_err(|e| e.to_string())?;
            if sha256_hex(&b) == *sha { Ok(()) } else { Err(tf!("{name}: хеш не совпадает с манифестом", "{name}: hash does not match the manifest", ja: "{name}: ハッシュがマニフェストと一致しません", pt: "{name}: o hash não corresponde ao manifesto", zh: "{name}：哈希与清单不匹配", es: "{name}: el hash no coincide con el manifiesto", de: "{name}: Hash stimmt nicht mit dem Manifest überein", fr: "{name} : le hachage ne correspond pas au manifeste", tr: "{name}: hash değeri manifestoyla uyuşmuyor", tw: "{name}：雜湊值與資訊清單不符")) }
        });
        match got.and_then(|_| apply_targets(&tmp, &stale, place_missing)) {
            Ok(()) => done.push(name.as_str()),
            Err(e) => errs.push(e),
        }
    }
    let msg = if done.is_empty() { tf!("{}: всё актуально", "{}: up to date", ja: "{}: 最新です", pt: "{}: atualizado", zh: "{}：已是最新", es: "{}: al día", de: "{}: auf dem neuesten Stand", fr: "{} : à jour", tr: "{}: güncel", tw: "{}：已是最新版本", m.version) } else { tf!("{}: обновлено {}", "{}: updated {}", ja: "{}: {} を更新しました", pt: "{}: atualizado {}", zh: "{}：已更新 {}", es: "{}: actualizado {}", de: "{}: {} aktualisiert", fr: "{} : {} mis à jour", tr: "{}: {} güncellendi", tw: "{}：已更新 {}", m.version, done.join(", ")) };
    if errs.is_empty() {
        let _ = fs::write(&vfile, &m.version); // failed files are retried: the version is recorded only when all went through
        Ok(msg)
    } else {
        Err(format!("{msg}; {}", errs.join("; ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use std::collections::HashMap;

    struct FakeTransport {
        files: HashMap<String, Vec<u8>>,
    }

    impl ReleaseTransport for FakeTransport {
        fn fetch(&self, url: &str, dst: &Path) -> Result<(), String> {
            let bytes = self.files.get(url).ok_or_else(|| format!("missing mock url: {url}"))?;
            fs::write(dst, bytes).map_err(|e| e.to_string())
        }
    }

    fn temp_root(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("winrust-engine-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn build_release(base: &str, version: &str, assets: &[(&str, &[u8])]) -> (FakeTransport, String) {
        let key = SigningKey::from_bytes(&[11; 32]);
        let mut manifest_text = format!("winrust-manifest 1\nversion {version}\n");
        let mut files = HashMap::new();
        for &(name, body) in assets {
            manifest_text.push_str(&format!("{} {name}\n", sha256_hex(body)));
            files.insert(format!("{base}/download/{version}/{}", name.replace(' ', ".")), body.to_vec());
        }
        let sig = manifest::hex(&key.sign(manifest_text.as_bytes()).to_bytes());
        files.insert(format!("{base}/latest/download/manifest.txt"), manifest_text.into_bytes());
        files.insert(format!("{base}/latest/download/manifest.sig"), sig.into_bytes());
        (FakeTransport { files }, manifest::hex(key.verifying_key().as_bytes()))
    }

    fn copy_place(src: &Path, dst: &Path) -> Result<(), String> {
        fs::copy(src, dst).map(|_| ()).map_err(|e| e.to_string())
    }

    #[test]
    fn swaps_outdated_exe_installs_companion_and_records_version() {
        let root = temp_root("ok");
        let (work, home, bar) = (root.join("work"), root.join("home"), root.join("topbar"));
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bar).unwrap();
        fs::write(home.join("version.txt"), "v0.8.6").unwrap();
        fs::write(bar.join("topbar.exe"), b"old-topbar").unwrap();

        let base = "https://example.test/releases";
        let (transport, pubkey) = build_release(base, "v0.8.7", &[
            ("topbar.exe", b"new-topbar"),
            ("oxid-settings.exe", b"new-oxid"),
            ("purge.exe", b"not-installed"),
        ]);
        let resolve = |name: &str| match name {
            "topbar.exe" | "oxid-settings.exe" => vec![bar.join(name)],
            "purge.exe" => vec![root.join("purge").join(name)],
            _ => vec![],
        };

        let msg = check_release(base, &work, &home, None, &pubkey, &transport, &resolve, &copy_place).unwrap();
        assert!(msg.contains("topbar.exe") && msg.contains("oxid-settings.exe"));
        assert!(!msg.contains("purge.exe"));
        assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"new-topbar");
        assert_eq!(fs::read(bar.join("oxid-settings.exe")).unwrap(), b"new-oxid");
        assert!(!root.join("purge").join("purge.exe").exists());
        assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.8.7");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn refuses_rollback_and_hash_mismatch_without_advancing_version_marker() {
        let root = temp_root("guards");
        let (work, home, bar) = (root.join("work"), root.join("home"), root.join("topbar"));
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bar).unwrap();
        fs::write(home.join("version.txt"), "v0.8.7").unwrap();
        fs::write(bar.join("topbar.exe"), b"current").unwrap();

        let base = "https://example.test/releases";
        let (old_transport, pubkey) = build_release(base, "v0.8.6", &[("topbar.exe", b"downgrade")]);
        let resolve = |name: &str| if name == "topbar.exe" { vec![bar.join(name)] } else { vec![] };
        assert!(check_release(base, &work, &home, None, &pubkey, &old_transport, &resolve, &copy_place).is_err());
        assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"current");

        // Tampered asset fails SHA-256 check and must not advance version.txt
        let (mut bad_transport, pubkey) = build_release(base, "v0.8.8", &[("topbar.exe", b"good")]);
        bad_transport.files.insert(format!("{base}/download/v0.8.8/topbar.exe"), b"tampered".to_vec());
        assert!(check_release(base, &work, &home, None, &pubkey, &bad_transport, &resolve, &copy_place).is_err());
        assert_eq!(fs::read(bar.join("topbar.exe")).unwrap(), b"current");
        assert_eq!(fs::read_to_string(home.join("version.txt")).unwrap(), "v0.8.7");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn latest_newer_version_only_reports_strictly_newer_releases() {
        let root = temp_root("vercheck");
        let base = "https://example.test/releases";
        let (transport, pubkey) = build_release(base, "v0.8.8", &[]);
        assert_eq!(latest_newer_version(base, &root, &pubkey, "v0.8.7", &transport).as_deref(), Some("v0.8.8"));
        assert_eq!(latest_newer_version(base, &root, &pubkey, "v0.8.8", &transport), None);
        assert_eq!(latest_newer_version(base, &root, &pubkey, "v0.8.9", &transport), None);
        let _ = fs::remove_dir_all(&root);
    }
}
