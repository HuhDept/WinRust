use super::{source::{hex, safe_path}, Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, io::{Read, Write}, path::Path,
    sync::atomic::{AtomicBool, Ordering}};

const MAX_FILES: usize = 2048;
const MAX_UNPACKED: u64 = 4 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Member {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

fn model_file(path: &str) -> bool {
    if !safe_path(path) { return false; }
    if matches!(path, "README" | "README.md" | "LICENSE" | "COPYING") { return true; }
    let Some((dir, _)) = path.split_once('/') else { return false };
    if !matches!(dir, "am" | "conf" | "graph" | "ivector" | "rescore" | "rnnlm") { return false; }
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(), "mdl" | "conf" | "fst" | "int" | "dubm" | "ie" | "mat"
        | "stats" | "carpa" | "raw" | "word_embedding" | "embedding" | "txt" | "vec" | "bin")
}

fn structure<'a>(paths: impl Iterator<Item = &'a str>) -> bool {
    let paths: HashSet<_> = paths.collect();
    paths.contains("am/final.mdl") && paths.contains("conf/mfcc.conf")
        && paths.contains("conf/model.conf")
        && (paths.contains("graph/HCLG.fst")
            || (paths.contains("graph/HCLr.fst") && paths.contains("graph/Gr.fst")))
}

pub fn digest(path: &Path) -> Result<(u64, String)> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || crate::catalog::is_reparse(&meta) { return Err(Error::Integrity); }
    let mut hash = Sha256::new();
    std::io::copy(&mut fs::File::open(path)?, &mut hash)?;
    Ok((meta.len(), format!("{:x}", hash.finalize())))
}

fn write_member(input: &mut impl Read, output: &Path, path: String, size: u64,
    cancel: &AtomicBool) -> Result<Member> {
    let target = output.join(&path);
    fs::create_dir_all(target.parent().ok_or(Error::Format)?)?;
    let mut dest = fs::OpenOptions::new().write(true).create_new(true).open(&target)?;
    let mut hash = Sha256::new();
    let mut count = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) { return Err(Error::Cancelled); }
        let n = input.read(&mut buf)?;
        if n == 0 { break; }
        count = count.checked_add(n as u64).filter(|n| *n <= size).ok_or(Error::Integrity)?;
        hash.update(&buf[..n]);
        dest.write_all(&buf[..n])?;
    }
    if count != size { return Err(Error::Integrity); }
    Ok(Member { path, bytes: size, sha256: format!("{:x}", hash.finalize()) })
}

fn extract_zip(archive: &Path, output: &Path, cancel: &AtomicBool) -> Result<Vec<Member>> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?).map_err(|_| Error::Format)?;
    if zip.len() > MAX_FILES { return Err(Error::Format); }
    let mut prefix = None;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|_| Error::Format)?;
        let name = entry.name().map_err(|_| Error::Format)?;
        if name == "am/final.mdl" { prefix = Some(String::new()); break; }
        if let Some(p) = name.strip_suffix("/am/final.mdl") && safe_path(p) && !p.contains('/') {
            if prefix.is_some() { return Err(Error::Format); }
            prefix = Some(format!("{p}/"));
        }
    }
    let prefix = prefix.ok_or(Error::Format)?;
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|_| Error::Format)?;
        let name = entry.name().map_err(|_| Error::Format)?;
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) { return Err(Error::Format); }
        if entry.is_dir() {
            if !safe_path(name.trim_end_matches('/')) { return Err(Error::Format); }
            continue;
        }
        let relative = name.strip_prefix(&prefix).ok_or(Error::Format)?;
        if !model_file(relative) || !seen.insert(relative.to_ascii_lowercase()) { return Err(Error::Format); }
        total = total.checked_add(entry.size()).filter(|n| *n <= MAX_UNPACKED).ok_or(Error::Format)?;
        files.push((i, relative.to_owned(), entry.size()));
    }
    if !structure(files.iter().map(|(_, p, _)| p.as_str())) { return Err(Error::Format); }
    fs::create_dir(output)?;
    let mut members = Vec::new();
    for (index, path, size) in files {
        let mut entry = zip.by_index(index).map_err(|_| Error::Format)?;
        members.push(write_member(&mut entry, output, path, size, cancel)?);
    }
    Ok(members)
}

fn tar_entries(archive: &Path, cancel: &AtomicBool,
    mut visit: impl FnMut(&str, u64, bool, &mut dyn Read) -> Result<()>) -> Result<()> {
    let decoder = flate2::read::GzDecoder::new(fs::File::open(archive)?);
    let mut tar = tar::Archive::new(decoder);
    let mut total = 0u64;
    let mut count = 0usize;
    for entry in tar.entries()? {
        if cancel.load(Ordering::Relaxed) { return Err(Error::Cancelled); }
        let mut entry = entry?;
        count += 1;
        if count > MAX_FILES { return Err(Error::Format); }
        let kind = entry.header().entry_type();
        if !kind.is_file() && !kind.is_dir() { return Err(Error::Format); }
        let raw = entry.path_bytes().into_owned();
        let name = std::str::from_utf8(&raw).map_err(|_| Error::Format)?;
        let name = name.strip_prefix("./").unwrap_or(name).trim_end_matches('/');
        if kind.is_dir() && (name.is_empty() || name == ".") { continue; }
        if !safe_path(name) { return Err(Error::Format); }
        let size = entry.size();
        total = total.checked_add(size).filter(|n| *n <= MAX_UNPACKED).ok_or(Error::Format)?;
        if kind.is_dir() && size != 0 { return Err(Error::Format); }
        visit(name, size, kind.is_dir(), &mut entry)?;
    }
    Ok(())
}

fn extract_tar(archive: &Path, output: &Path, cancel: &AtomicBool) -> Result<Vec<Member>> {
    let mut names = Vec::new();
    tar_entries(archive, cancel, |name, size, dir, _| {
        if !dir { names.push((name.to_owned(), size)); }
        Ok(())
    })?;
    let prefix = names.iter().find_map(|(name, _)| {
        if name == "am/final.mdl" { Some(String::new()) }
        else { name.strip_suffix("/am/final.mdl")
            .filter(|p| !p.contains('/')).map(|p| format!("{p}/")) }
    }).ok_or(Error::Format)?;
    let mut seen = HashSet::new();
    let mut sizes = std::collections::HashMap::new();
    for (name, size) in names {
        let rel = name.strip_prefix(&prefix).ok_or(Error::Format)?;
        if !model_file(rel) || !seen.insert(rel.to_ascii_lowercase()) { return Err(Error::Format); }
        sizes.insert(rel.to_owned(), size);
    }
    if !structure(sizes.keys().map(String::as_str)) { return Err(Error::Format); }
    fs::create_dir(output)?;
    let mut members = Vec::new();
    tar_entries(archive, cancel, |name, size, dir, input| {
        if dir { return Ok(()); }
        let rel = name.strip_prefix(&prefix).ok_or(Error::Format)?;
        if sizes.remove(rel) != Some(size) { return Err(Error::Integrity); }
        members.push(write_member(&mut input.take(size), output, rel.to_owned(), size, cancel)?);
        Ok(())
    })?;
    if !sizes.is_empty() { return Err(Error::Integrity); }
    Ok(members)
}

pub fn extract(archive: &Path, output: &Path, cancel: &AtomicBool, name: &str) -> Result<Vec<Member>> {
    if cancel.load(Ordering::Relaxed) { return Err(Error::Cancelled); }
    if name.to_ascii_lowercase().ends_with(".zip") { extract_zip(archive, output, cancel) }
    else { extract_tar(archive, output, cancel) }
}

pub fn verify(root: &Path, members: &[Member]) -> Result<()> {
    if members.len() > MAX_FILES || !structure(members.iter().map(|m| m.path.as_str())) { return Err(Error::Integrity); }
    let mut expected = HashSet::new();
    let mut total = 0u64;
    for m in members {
        if !model_file(&m.path) || !hex(&m.sha256, 64) || !expected.insert(m.path.to_ascii_lowercase()) {
            return Err(Error::Integrity);
        }
        total = total.checked_add(m.bytes).filter(|n| *n <= MAX_UNPACKED).ok_or(Error::Integrity)?;
    }
    fn visit(root: &Path, dir: &Path, expected: &mut HashSet<String>, members: &[Member]) -> Result<()> {
        let meta = fs::symlink_metadata(dir)?;
        if !meta.is_dir() || crate::catalog::is_reparse(&meta) { return Err(Error::Integrity); }
        for item in fs::read_dir(dir)? {
            let path = item?.path();
            let meta = fs::symlink_metadata(&path)?;
            if crate::catalog::is_reparse(&meta) { return Err(Error::Integrity); }
            if meta.is_dir() { visit(root, &path, expected, members)?; continue; }
            let rel = path.strip_prefix(root).map_err(|_| Error::Integrity)?.to_str()
                .ok_or(Error::Integrity)?.replace('\\', "/");
            let member = members.iter().find(|m| m.path == rel).ok_or(Error::Integrity)?;
            if !expected.remove(&rel.to_ascii_lowercase()) || digest(&path)? != (member.bytes, member.sha256.clone()) {
                return Err(Error::Integrity);
            }
        }
        Ok(())
    }
    visit(root, root, &mut expected, members)?;
    if expected.is_empty() { Ok(()) } else { Err(Error::Integrity) }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FILES: &[&str] = &["am/final.mdl", "conf/mfcc.conf", "conf/model.conf", "graph/HCLr.fst", "graph/Gr.fst"];
    struct Temp(std::path::PathBuf);
    impl Temp {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            loop {
                let id = NEXT.fetch_add(1, Ordering::Relaxed);
                let p = std::env::temp_dir().join(format!("voice-hf-test-{}-{id}", std::process::id()));
                match fs::create_dir(&p) {
                    Ok(()) => return Self(p),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => panic!("create test directory: {e}"),
                }
            }
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }
    fn zip(path: &Path, names: &[&str]) {
        let mut writer = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for name in names {
            writer.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            writer.write_all(b"test").unwrap();
        }
        writer.finish().unwrap();
    }
    fn tar(path: &Path, names: &[&str]) {
        let gz = flate2::write::GzEncoder::new(fs::File::create(path).unwrap(), flate2::Compression::fast());
        let mut writer = tar::Builder::new(gz);
        for name in names {
            let mut header = tar::Header::new_gnu();
            header.set_size(4);
            header.set_mode(0o644);
            header.set_cksum();
            writer.append_data(&mut header, *name, &b"test"[..]).unwrap();
        }
        writer.into_inner().unwrap().finish().unwrap();
    }
    #[test]
    fn only_vosk_data_paths_are_allowed() {
        assert!(model_file("graph/HCLr.fst"));
        for path in ["../am/final.mdl", "am/evil.dll", "conf/evil.exe", "graph/a:stream", "graph/CON.fst"] {
            assert!(!model_file(path), "{path}");
        }
        assert!(!structure(["am/final.mdl", "conf/model.conf"].into_iter()));
    }
    #[test]
    fn archives_are_verified_and_tampering_is_rejected() {
        for ext in ["zip", "tar.gz"] {
            let temp = Temp::new();
            let path = temp.0.join(format!("model.{ext}"));
            let names: Vec<_> = FILES.iter().map(|p| format!("model/{p}")).collect();
            let refs: Vec<_> = names.iter().map(String::as_str).collect();
            if ext == "zip" { zip(&path, &refs); } else { tar(&path, &refs); }
            let out = temp.0.join("out");
            let cancel = AtomicBool::new(false);
            let members = extract(&path, &out, &cancel, &format!("model.{ext}")).unwrap();
            verify(&out, &members).unwrap();
            fs::write(out.join("am/final.mdl"), b"evil").unwrap();
            assert!(matches!(verify(&out, &members), Err(Error::Integrity)));
            fs::write(out.join("am/final.mdl"), b"test").unwrap();
            fs::write(out.join("extra.exe"), b"x").unwrap();
            assert!(matches!(verify(&out, &members), Err(Error::Integrity)));
        }
    }
    #[test]
    fn archives_reject_unexpected_files_and_cancellation() {
        for ext in ["zip", "tar.gz"] {
            let temp = Temp::new();
            let path = temp.0.join(format!("model.{ext}"));
            let mut names: Vec<_> = FILES.iter().map(|p| format!("model/{p}")).collect();
            names.push("model/graph/evil.dll".into());
            let refs: Vec<_> = names.iter().map(String::as_str).collect();
            if ext == "zip" { zip(&path, &refs); } else { tar(&path, &refs); }
            let name = format!("model.{ext}");
            assert!(extract(&path, &temp.0.join("out"), &AtomicBool::new(false), &name).is_err());
            assert!(matches!(extract(&path, &temp.0.join("out"), &AtomicBool::new(true), &name), Err(Error::Cancelled)));
        }
    }
}
