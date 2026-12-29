//! Shared by scene previews and shell media thumbnails. All I/O is on the thumbnail workers.
mod bitmap;
mod media;
mod budget;
mod labels;
mod options;
pub(crate) use media::{Media, is_media};
pub(crate) use options::{COMMAND, append, command};

use crate::zipx::crc32;
use sha2::{Digest, Sha256};
use std::{env, fs::{self, File}, io::{self, Read, Write}, path::{Path, PathBuf}, sync::atomic::{AtomicUsize, Ordering::Relaxed}};

pub(crate) struct Preview { pub w: u32, pub h: u32, pub pixels: Vec<u8> }

/// Keep existing thumbnails in their original folders, even when they share a budget.
#[derive(Clone, Copy)]
pub(crate) enum Store { Media, Blender, Models }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cache { Media, Models }

impl Cache {
    const ALL: [Self; 2] = [Self::Media, Self::Models];

    fn stores(self) -> &'static [Store] {
        match self { Self::Media => &[Store::Media], Self::Models => &[Store::Blender, Store::Models] }
    }

    fn directories(self) -> Option<Vec<PathBuf>> {
        self.stores().iter().map(|s| s.directory()).collect()
    }
}

impl Store {
    fn folder(self) -> &'static str {
        match self { Self::Media => "media-v1", Self::Blender => "blend-v1", Self::Models => "models-v1" }
    }

    pub(crate) fn directory(self) -> Option<PathBuf> {
        env::var_os("LOCALAPPDATA").map(PathBuf::from).filter(|p| p.is_absolute())
            .map(|p| p.join(r"rust-explorer\thumbnails").join(self.folder()))
    }
}

const DEFAULT_BUDGET: u64 = 128 << 20;
const HEADER: usize = 12; // width, height and CRC-32, then bottom-up PBGRA pixels
const COMPRESSED: u32 = 1 << 31; // high bit of width; older raw entries remain readable

pub(super) fn entry(dir: &Path, path: &Path, time: u64, size: u64) -> PathBuf {
    keyed_entry(dir, path, time, size, &[])
}

fn keyed_entry(dir: &Path, path: &Path, time: u64, size: u64, variant: &[u8]) -> PathBuf {
    let key = Sha256::new().chain_update(path.as_os_str().as_encoded_bytes())
        .chain_update(time.to_le_bytes()).chain_update(size.to_le_bytes()).chain_update(variant).finalize();
    dir.join(format!("{key:x}.thumb"))
}

pub(super) fn load(path: &Path) -> Option<Preview> {
    let mut file = File::open(path).ok()?;
    let mut head = [0; HEADER];
    file.read_exact(&mut head).ok()?;
    let width = u32::from_le_bytes(head[0..4].try_into().ok()?);
    let w = width & !COMPRESSED;
    let h = u32::from_le_bytes(head[4..8].try_into().ok()?);
    let size = Preview::storage_bytes(w, h)?;
    let mut pixels = Vec::with_capacity(size);
    file.take(size as u64 + 1).read_to_end(&mut pixels).ok()?;
    if width & COMPRESSED != 0 {
        if pixels.len() >= size { return None; }
        pixels = zstd::bulk::decompress(&pixels, size).ok()?;
    }
    if pixels.len() != size { return None; }
    if crc32(crc32(0, &head[..8]), &pixels).to_le_bytes() != head[8..12] { return None; }
    Some(Preview { w, h, pixels })
}

pub(super) fn save(path: &Path, pic: &Preview) -> io::Result<()> {
    static WRITES: AtomicUsize = AtomicUsize::new(0);
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    // A rendered tile has large areas of flat color. Keep thousands of them within the budget.
    let packed = if pic.pixels.len() >= 256 * 256 * 4 {
        zstd::bulk::compress(&pic.pixels, 1).ok().filter(|v| v.len() < pic.pixels.len())
    } else { None };
    let data = packed.as_deref().unwrap_or(&pic.pixels);
    let mut bytes = Vec::with_capacity(HEADER + data.len());
    let width = if packed.is_some() { pic.w | COMPRESSED } else { pic.w };
    bytes.extend(width.to_le_bytes());
    bytes.extend(pic.h.to_le_bytes());
    bytes.extend(crc32(crc32(0, &bytes), &pic.pixels).to_le_bytes());
    bytes.extend(data);

    // A concurrent hover, second window or interrupted write must never expose a partial entry.
    let n = WRITES.fetch_add(1, Relaxed);
    let tmp = path.with_extension(format!("{}-{n}.tmp", std::process::id()));
    let mut file = File::create_new(&tmp)?;
    let written = file.write_all(&bytes);
    drop(file);
    if let Err(e) = written.and_then(|_| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(tmp);
        return Err(e);
    }
    // Each cache needs its own cleanup cadence even in a mixed folder. Never scan on hits.
    let name = dir.file_name().and_then(|s| s.to_str());
    if let Some(cache) = Cache::ALL.into_iter().find(|c| c.stores().iter().any(|s| Some(s.folder()) == name)) {
        budget::written(cache, bytes.len() as u64);
    }
    Ok(())
}

/// Measure only the files cleanup owns. A usage query doesn't have to build or sort a list of paths.
fn measure(dirs: &[PathBuf], mut visit: impl FnMut(fs::DirEntry, fs::Metadata)) -> io::Result<u64> {
    let mut total = 0u64;
    for dir in dirs {
        total = total.saturating_add(measure_dir(dir, &mut visit)?);
    }
    Ok(total)
}

fn measure_dir(dir: &Path, mut visit: impl FnMut(fs::DirEntry, fs::Metadata)) -> io::Result<u64> {
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        result => result?,
    };
    let mut total = 0u64;
    for entry in entries {
        let e = entry?;
        let name = e.file_name();
        let Some(key) = name.to_str().and_then(|s| s.strip_suffix(".thumb")) else { continue };
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) { continue; }
        let meta = match e.metadata() {
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue, // another window evicted it
            result => result?,
        };
        if !meta.is_file() { continue; }
        total = total.saturating_add(meta.len());
        visit(e, meta);
    }
    Ok(total)
}

fn trim(dirs: &[PathBuf], budget: u64) -> io::Result<u64> {
    let mut files = Vec::new();
    let mut total = measure(dirs, |e, m| files.push((m.modified().ok(), m.len(), e.path())))?;
    if total <= budget { return Ok(total); }
    files.sort_unstable_by_key(|f| f.0);
    for (_, size, path) in files {
        match fs::remove_file(path) {
            Ok(()) => total -= size,
            Err(e) if e.kind() == io::ErrorKind::NotFound => total -= size,
            Err(_) => continue,
        }
        if total <= budget { break; }
    }
    Ok(total)
}

#[cfg(test)]
#[test]
fn trimming_reclaims_old_previews_only() {
    let dir = std::env::temp_dir().join(format!("rx-trim-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let (old, new, unrelated) = (entry(&dir, &dir, 1, 1), entry(&dir, &dir, 2, 1), dir.join("other.thumb"));
    for p in [&old, &new, &unrelated] { fs::write(p, b"test").unwrap(); }
    File::options().write(true).open(&old).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
    let dirs = std::slice::from_ref(&dir);
    assert_eq!(measure(dirs, |_, _| {}).unwrap(), 8);
    assert_eq!(trim(dirs, 4).unwrap(), 4);
    assert_eq!(measure(dirs, |_, _| {}).unwrap(), 4);
    assert!(!old.exists() && new.exists() && unrelated.exists());
    fs::remove_file(new).unwrap();
    fs::remove_file(unrelated).unwrap();
    fs::remove_dir(&dir).unwrap();
    assert_eq!(measure(dirs, |_, _| {}).unwrap(), 0);
}
