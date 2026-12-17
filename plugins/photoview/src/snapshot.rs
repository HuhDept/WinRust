//! Bound speculative reads to small, ordinary local files. Always validate the handle we read.
use super::decode::{self, Picture, Purpose};
use std::{
    fs::{File, OpenOptions},
    io::Read,
    os::windows::{fs::{MetadataExt, OpenOptionsExt}, io::AsRawHandle},
    path::{Component, Path, PathBuf, Prefix},
};
use windows_sys::Win32::Storage::FileSystem::*;

const PREFETCH_LIMIT: u64 = 8 * 1024 * 1024;
const SNAPSHOT_LIMIT: u64 = 16 * 1024 * 1024;
const EXCLUDE: u32 = FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

#[derive(PartialEq)]
struct Stamp { volume: u32, id: u64, length: u64, modified: u64 }

fn stamp(file: &File) -> Option<Stamp> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.dwFileAttributes & (EXCLUDE | FILE_ATTRIBUTE_DIRECTORY) != 0 { return None; }
    let pair = |hi: u32, lo: u32| (u64::from(hi) << 32) | u64::from(lo);
    let length = pair(info.nFileSizeHigh, info.nFileSizeLow);
    (length <= PREFETCH_LIMIT).then(|| Stamp {
        volume: info.dwVolumeSerialNumber, id: pair(info.nFileIndexHigh, info.nFileIndexLow), length,
        modified: pair(info.ftLastWriteTime.dwHighDateTime, info.ftLastWriteTime.dwLowDateTime),
    })
}

fn local_file(path: &Path) -> Option<File> {
    let ext = path.extension()?;
    if !["jpg", "jpeg", "png"].iter().any(|x| ext.eq_ignore_ascii_case(x)) { return None; }
    let path = std::path::absolute(path).ok()?;
    let Component::Prefix(prefix) = path.components().next()? else { return None };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else { return None };
    let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
    const DRIVE_FIXED: u32 = 3;
    if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED { return None; }
    // Inspect from the root down before touching a child of a junction or mount.
    let parts: Vec<_> = path.ancestors().collect();
    for entry in parts.into_iter().rev() {
        if entry.symlink_metadata().ok()?.file_attributes() & EXCLUDE != 0 { return None; }
    }
    OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL).open(path).ok()
}

fn bytes(file: &mut File, size: u64) -> Option<Vec<u8>> {
    if size > SNAPSHOT_LIMIT { return None; }
    let mut data = vec![0; size as usize];
    file.read_exact(&mut data).ok()?;
    Some(data)
}

pub struct Preview {
    path: PathBuf,
    fit: (i32, i32),
    stamp: Stamp,
    picture: Picture,
}

impl Preview {
    pub fn prepare(path: PathBuf, fit: (i32, i32), bg: [u8; 3]) -> Option<Self> {
        let mut file = local_file(&path)?;
        let before = stamp(&file)?;
        let data = bytes(&mut file, before.length)?;
        if stamp(&file)? != before { return None; }
        let picture = decode::with_snapshot(data, fit, bg, Purpose::Prefetch).ok()?;
        Some(Self { path, fit, stamp: before, picture })
    }
}

pub fn open(path: &Path, fit: (i32, i32), cached: Option<Preview>, bg: [u8; 3]) -> windows::core::Result<Picture> {
    // The user explicitly opened this file. Validate the identity on the same
    // handle we will read on a miss. Only speculative work needs a directory walk.
    let file = File::open(path).ok();
    if let Some(hit) = cached.filter(|p| p.path == path && p.fit == fit && file.as_ref().and_then(stamp).as_ref() == Some(&p.stamp)) {
        return Ok(hit.picture);
    }
    let data = file.and_then(|mut file| {
        let len = file.metadata().ok()?.len();
        bytes(&mut file, len)
    });
    match data {
        Some(data) => decode::with_snapshot(data, fit, bg, Purpose::Display),
        None => decode::from_file(path, bg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_prefetch_network_paths_or_unrelated_extensions() {
        for path in [r"\\server\share\test.jpg", r"\\?\UNC\server\share\test.png", "document.txt"] {
            assert!(local_file(Path::new(path)).is_none());
        }
    }

    #[test]
    fn replacing_a_file_invalidates_its_cached_identity() {
        let path = std::env::temp_dir().join(format!("pv-id-{}.jpg", std::process::id()));
        let new_file = || OpenOptions::new().write(true).create_new(true).open(&path).unwrap();
        let first = new_file();
        let before = stamp(&first).unwrap();
        std::fs::remove_file(&path).unwrap();
        drop(first);
        let after = stamp(&new_file()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(before != after);
    }
}
