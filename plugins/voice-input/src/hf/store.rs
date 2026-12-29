use super::{archive::{self, Member}, source::{hex, Artifact}, Error, Result};
use crate::catalog;
use serde::{Deserialize, Serialize};
use std::{fs, path::{Path, PathBuf}, sync::atomic::AtomicBool, time::{SystemTime, UNIX_EPOCH}};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub artifact: Artifact,
    pub members: Vec<Member>,
}

fn imports() -> Result<PathBuf> {
    let root = catalog::root().map_err(Error::Io)?;
    fs::create_dir_all(&root)?;
    if catalog::is_reparse(&fs::symlink_metadata(&root)?) { return Err(Error::Integrity); }
    let dir = root.join("imports");
    if !dir.exists() { fs::create_dir(&dir)?; }
    let meta = fs::symlink_metadata(&dir)?;
    if !meta.is_dir() || catalog::is_reparse(&meta) { return Err(Error::Integrity); }
    Ok(dir)
}

fn read_manifest(dir: &Path) -> Result<Manifest> {
    let meta = fs::symlink_metadata(dir)?;
    if !meta.is_dir() || catalog::is_reparse(&meta) { return Err(Error::Integrity); }
    let path = dir.join("manifest.json");
    let meta = fs::symlink_metadata(&path)?;
    if !meta.is_file() || catalog::is_reparse(&meta) || meta.len() > 2 * 1024 * 1024 {
        return Err(Error::Integrity);
    }
    let manifest: Manifest = serde_json::from_slice(&fs::read(path)?).map_err(|_| Error::Integrity)?;
    if !manifest.artifact.valid() { return Err(Error::Integrity); }
    Ok(manifest)
}

pub fn install(artifact: &Artifact, cancel: &AtomicBool, progress: impl FnMut(u64, u64)) -> Result<Manifest> {
    if !artifact.valid() { return Err(Error::Metadata); }
    if !catalog::installed(catalog::RUNTIME).map_err(Error::Io)? { return Err(Error::Format); }
    let parent = imports()?;
    let dest = parent.join(&artifact.sha256);
    if fs::symlink_metadata(&dest).is_ok() {
        let existing = read_manifest(&dest)?;
        if existing.artifact.sha256 != artifact.sha256 || existing.artifact.license != artifact.license {
            return Err(Error::Integrity);
        }
        archive::verify(&dest.join("model"), &existing.members)?;
        artifact.engine.adapter().validate(&dest.join("model"), cancel)?;
        return Ok(existing);
    }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_| Error::Integrity)?.as_nanos();
    let stage = parent.join(format!(".stage-{}-{stamp}", std::process::id()));
    fs::create_dir(&stage)?;
    let result = (|| {
        let zip = stage.join("download.zip");
        artifact.download(&zip, cancel, progress)?;
        if archive::digest(&zip)? != (artifact.bytes, artifact.sha256.clone()) { return Err(Error::Integrity); }
        let members = archive::extract(&zip, &stage.join("model"), cancel, &artifact.file)?;
        let manifest = Manifest { artifact: artifact.clone(), members };
        archive::verify(&stage.join("model"), &manifest.members)?;
        artifact.engine.adapter().validate(&stage.join("model"), cancel)?;
        let json = serde_json::to_vec(&manifest).map_err(|_| Error::Integrity)?;
        fs::write(stage.join("manifest.json"), json)?;
        fs::remove_file(zip)?;
        fs::rename(&stage, &dest)?;
        Ok(manifest)
    })();
    if stage.exists() { let _ = fs::remove_dir_all(stage); }
    result
}

pub fn active() -> Option<Manifest> {
    let root = catalog::root().ok()?;
    let text = fs::read_to_string(root.join("active.txt")).ok()?;
    let id = text.trim().strip_prefix("hf:")?;
    if !hex(id, 64) { return None; }
    let manifest = read_manifest(&imports().ok()?.join(id)).ok()?;
    (manifest.artifact.sha256 == id).then_some(manifest)
}

pub fn model_path(manifest: &Manifest) -> Result<PathBuf> {
    if !manifest.artifact.valid() { return Err(Error::Integrity); }
    let dir = imports()?.join(&manifest.artifact.sha256);
    let stored = read_manifest(&dir)?;
    if stored.artifact.sha256 != manifest.artifact.sha256 { return Err(Error::Integrity); }
    let path = dir.join("model");
    archive::verify(&path, &stored.members)?;
    Ok(path)
}

pub fn activate(manifest: &Manifest, cancel: &AtomicBool) -> Result<()> {
    if !catalog::installed(catalog::RUNTIME).map_err(Error::Io)? { return Err(Error::Format); }
    let path = model_path(manifest)?;
    manifest.artifact.engine.adapter().validate(&path, cancel)?;
    if cancel.load(std::sync::atomic::Ordering::Relaxed) { return Err(Error::Cancelled); }
    let root = catalog::root().map_err(Error::Io)?;
    catalog::write_selection(&root, &format!("hf:{}\n", manifest.artifact.sha256))?;
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a local Vosk archive and an isolated LOCALAPPDATA with the catalog runtime"]
    fn smoke_local_archive() {
        let archive_path = PathBuf::from(std::env::var_os("VOICE_INPUT_HF_TEST_ARCHIVE").expect("set VOICE_INPUT_HF_TEST_ARCHIVE"));
        let name = archive_path.file_name().unwrap().to_str().unwrap();
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("voice-hf-local-{}-{stamp}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let result = (|| {
            let model = dir.join("model");
            let members = archive::extract(&archive_path, &model, &AtomicBool::new(false), name)?;
            archive::verify(&model, &members)?;
            assert!(crate::vosk::validate_child(&model));
            Ok::<_, Error>(())
        })();
        fs::remove_dir_all(dir).unwrap();
        result.unwrap();
    }

    #[test]
    #[ignore = "requires network and an isolated LOCALAPPDATA with the catalog Vosk runtime"]
    fn smoke_hf_archive() {
        let input = std::env::var("VOICE_INPUT_HF_TEST_REPO").expect("set VOICE_INPUT_HF_TEST_REPO");
        let artifact = super::super::inspect(&input, &AtomicBool::new(false)).unwrap();
        let dir = std::env::temp_dir().join(format!("voice-hf-smoke-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let result = (|| {
            let cancel = AtomicBool::new(false);
            let archive_path = dir.join("archive");
            artifact.download(&archive_path, &cancel, |_, _| {})?;
            assert_eq!(archive::digest(&archive_path)?, (artifact.bytes, artifact.sha256.clone()));
            let model = dir.join("model");
            let members = archive::extract(&archive_path, &model, &cancel, &artifact.file)?;
            archive::verify(&model, &members)?;
            assert!(crate::vosk::validate_child(&model));
            Ok::<_, Error>(())
        })();
        fs::remove_dir_all(dir).unwrap();
        result.unwrap();
    }
}
