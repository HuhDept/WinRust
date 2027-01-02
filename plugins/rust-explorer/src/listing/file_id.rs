//! Off-UI-thread directory `FileId` (NTFS FRN) collector for HDD batch ordering.
//! Uses `GetFileInformationByHandleEx(FileIdBothDirectoryInfo)` with a 64 KiB aligned buffer
//! and an RAII directory handle. Fails cleanly to an empty map on FAT32/exFAT/SMB/ZIP/portables
//! and replaces/clears the cached map whenever the listing era changes (bounded memory).

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const BUF_BYTES: usize = 64 * 1024;
const MAX_ENTRIES: usize = 100_000;
/// Offset of `FileName` inside `FILE_ID_BOTH_DIR_INFO` (fixed 104-byte header on Win32/Win64).
const NAME_OFFSET: usize = std::mem::offset_of!(windows_sys::Win32::Storage::FileSystem::FILE_ID_BOTH_DIR_INFO, FileName);
const NEXT_OFF: usize = std::mem::offset_of!(windows_sys::Win32::Storage::FileSystem::FILE_ID_BOTH_DIR_INFO, NextEntryOffset);
const NAME_LEN_OFF: usize = std::mem::offset_of!(windows_sys::Win32::Storage::FileSystem::FILE_ID_BOTH_DIR_INFO, FileNameLength);
const FILE_ID_OFF: usize = std::mem::offset_of!(windows_sys::Win32::Storage::FileSystem::FILE_ID_BOTH_DIR_INFO, FileId);

struct DirHandle(windows_sys::Win32::Foundation::HANDLE);
impl Drop for DirHandle {
    fn drop(&mut self) {
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0); }
    }
}

struct DirFileIds {
    era: u32,
    dir: PathBuf,
    map: HashMap<String, u64>,
}

static STORE: Mutex<Option<DirFileIds>> = Mutex::new(None);

/// Parses a `FILE_ID_BOTH_DIR_INFO` buffer with strict bounds checks.
/// Non-positive `FileId` values map to `0` (deterministic row fallback); `.` and `..` are skipped.
pub(crate) fn parse_file_id_entries(bytes: &[u8], out: &mut HashMap<String, u64>, max_entries: usize) {
    let mut offset = 0usize;
    while offset + NAME_OFFSET <= bytes.len() && out.len() < max_entries {
        let next = u32::from_ne_bytes(bytes[offset + NEXT_OFF..offset + NEXT_OFF + 4].try_into().unwrap()) as usize;
        let name_len = u32::from_ne_bytes(bytes[offset + NAME_LEN_OFF..offset + NAME_LEN_OFF + 4].try_into().unwrap()) as usize;
        let raw_id = i64::from_ne_bytes(bytes[offset + FILE_ID_OFF..offset + FILE_ID_OFF + 8].try_into().unwrap());
        let Some(name_start) = offset.checked_add(NAME_OFFSET) else { break };
        let Some(name_end) = name_start.checked_add(name_len) else { break };
        if !name_len.is_multiple_of(2) || name_end > bytes.len() { break; }
        if name_len > 0 {
            let units: Vec<u16> = bytes[name_start..name_end]
                .chunks_exact(2)
                .map(|c| u16::from_ne_bytes([c[0], c[1]]))
                .collect();
            let name = crate::exact::show_name(&OsString::from_wide(&units));
            if name != "." && name != ".." {
                let fid = if raw_id > 0 { raw_id as u64 } else { 0 };
                if fid != 0 { out.insert(name, fid); }
            }
        }
        if next == 0 { break; }
        if next < NAME_OFFSET { break; }
        let Some(next_off) = offset.checked_add(next) else { break };
        if next_off > bytes.len() { break; }
        offset = next_off;
    }
}

/// Collects `name -> FileId` for a local HDD directory. Must only be called off the UI thread.
/// Returns `None` on SSD/NVMe, non-local paths, archives, or if the FS does not support FileId queries.
pub(crate) fn collect_for_hdd_dir(dir: &Path) -> Option<HashMap<String, u64>> {
    use windows_sys::Win32::{Foundation::INVALID_HANDLE_VALUE, Storage::FileSystem::*};
    if !crate::jobs::seek_penalty(dir) { return None; }
    let wide = crate::jobs::long_path(dir);
    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE { return None; }
    let handle = DirHandle(h);
    let mut aligned = vec![0u64; BUF_BYTES / 8];
    let mut map = HashMap::new();
    loop {
        if map.len() >= MAX_ENTRIES { break; }
        let ok = unsafe {
            GetFileInformationByHandleEx(
                handle.0,
                FileIdBothDirectoryInfo,
                aligned.as_mut_ptr().cast(),
                BUF_BYTES as u32,
            ) != 0
        };
        if !ok { break; }
        let bytes = unsafe { std::slice::from_raw_parts(aligned.as_ptr().cast::<u8>(), BUF_BYTES) };
        parse_file_id_entries(bytes, &mut map, MAX_ENTRIES);
    }
    (!map.is_empty()).then_some(map)
}

/// Replaces the cached map with the active folder's `FileId`s for `era` (discards any prior folder).
pub(crate) fn publish(era: u32, dir: &Path, map: Option<HashMap<String, u64>>) {
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    *g = map.filter(|m| !m.is_empty()).map(|map| DirFileIds { era, dir: dir.to_path_buf(), map });
}

/// Discards the cached map when the listing era advances.
pub(crate) fn clear_if_stale(era: u32) {
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_ref().is_some_and(|s| s.era != era) { *g = None; }
}

/// O(1) lookup of a row's cached `FileId` in `dir`; returns `0` when unavailable.
pub(crate) fn lookup(dir: &Path, name: &str) -> u64 {
    let g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().filter(|s| s.dir == dir).and_then(|s| s.map.get(name).copied()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_entry(buf: &mut Vec<u8>, name: &str, file_id: i64, has_next: bool) {
        let start = buf.len();
        let wide: Vec<u16> = name.encode_utf16().collect();
        let name_bytes = wide.len() * 2;
        let raw_len = NAME_OFFSET + name_bytes;
        let aligned_len = (raw_len + 7) & !7;
        buf.resize(start + aligned_len, 0);
        if has_next {
            buf[start + NEXT_OFF..start + NEXT_OFF + 4].copy_from_slice(&(aligned_len as u32).to_ne_bytes());
        }
        buf[start + NAME_LEN_OFF..start + NAME_LEN_OFF + 4].copy_from_slice(&(name_bytes as u32).to_ne_bytes());
        buf[start + FILE_ID_OFF..start + FILE_ID_OFF + 8].copy_from_slice(&file_id.to_ne_bytes());
        for (i, u) in wide.iter().enumerate() {
            let at = start + NAME_OFFSET + i * 2;
            buf[at..at + 2].copy_from_slice(&u.to_ne_bytes());
        }
    }

    #[test]
    fn parses_valid_entries_skips_dots_and_maps_nonpositive_ids_to_zero() {
        let mut buf = Vec::new();
        push_entry(&mut buf, ".", 10, true);
        push_entry(&mut buf, "..", 11, true);
        push_entry(&mut buf, "a.jpg", 42, true);
        push_entry(&mut buf, "neg.jpg", -5, true);
        push_entry(&mut buf, "zero.jpg", 0, true);
        push_entry(&mut buf, "b.png", 99, false);

        let mut map = HashMap::new();
        parse_file_id_entries(&buf, &mut map, 100);
        assert_eq!(map.get("a.jpg"), Some(&42));
        assert_eq!(map.get("b.png"), Some(&99));
        assert_eq!(map.get("neg.jpg"), None);
        assert_eq!(map.get("zero.jpg"), None);
        assert_eq!(map.get("."), None);
        assert_eq!(map.get(".."), None);
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn handles_truncated_or_malformed_entries_without_panicking() {
        let mut map = HashMap::new();
        parse_file_id_entries(&[0u8; 12], &mut map, 100);
        assert!(map.is_empty());

        // Odd FileNameLength
        let mut odd = vec![0u8; NAME_OFFSET + 8];
        odd[NAME_LEN_OFF..NAME_LEN_OFF + 4].copy_from_slice(&3u32.to_ne_bytes());
        odd[FILE_ID_OFF..FILE_ID_OFF + 8].copy_from_slice(&7i64.to_ne_bytes());
        parse_file_id_entries(&odd, &mut map, 100);
        assert!(map.is_empty());

        // Out-of-bounds FileNameLength
        let mut oob = vec![0u8; NAME_OFFSET + 4];
        oob[NAME_LEN_OFF..NAME_LEN_OFF + 4].copy_from_slice(&40u32.to_ne_bytes());
        parse_file_id_entries(&oob, &mut map, 100);
        assert!(map.is_empty());

        // Invalid NextEntryOffset (< NAME_OFFSET) must stop after first valid entry without looping
        let mut bad_next = Vec::new();
        push_entry(&mut bad_next, "ok.png", 123, false);
        bad_next[NEXT_OFF..NEXT_OFF + 4].copy_from_slice(&8u32.to_ne_bytes());
        parse_file_id_entries(&bad_next, &mut map, 100);
        assert_eq!(map.get("ok.png"), Some(&123));
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn publish_and_clear_if_stale_replace_previous_folder_map() {
        let d1 = Path::new(r"C:\FolderA");
        let d2 = Path::new(r"C:\FolderB");
        publish(10, d1, Some(HashMap::from([("x.jpg".into(), 77)])));
        assert_eq!(lookup(d1, "x.jpg"), 77);
        assert_eq!(lookup(d2, "x.jpg"), 0);

        publish(11, d2, Some(HashMap::from([("y.jpg".into(), 88)])));
        assert_eq!(lookup(d1, "x.jpg"), 0, "prior folder map must be discarded");
        assert_eq!(lookup(d2, "y.jpg"), 88);

        clear_if_stale(12);
        assert_eq!(lookup(d2, "y.jpg"), 0, "stale era must clear map");
    }
}
