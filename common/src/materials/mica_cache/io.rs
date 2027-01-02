//! Atomic single-writer publication, best-effort GC, and read-only memory-mapped reader for
//! generational Mica cache files (`mica_v1.<gen>.bin`).

use super::{HEADER_BYTES, MicaCacheError, MicaCacheView, decode_mica_cache};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE, FILE_SHARE_READ, GetFileSizeEx,
    OPEN_EXISTING,
};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READONLY,
    UnmapViewOfFile,
};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, RegisterWindowMessageW, SendNotifyMessageW,
};

pub const MICA_WRITER_MUTEX: &str = r"Local\WinRust.MicaWriter";
pub const MICA_CHANGED_MSG: &str = "WinRust.MicaChanged";
pub const MICA_REG_KEY: &str = r"HKCU\Software\WinRust";
pub const MICA_GEN_VALUE: &str = "MicaGen";

/// Returns the generational cache filename `mica_v1.<generation>.bin`.
pub fn cache_file_name(generation: u64) -> String {
    format!("mica_v1.{generation}.bin")
}

struct NamedMutexGuard(HANDLE);

impl Drop for NamedMutexGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }
}

fn acquire_writer_mutex() -> Option<NamedMutexGuard> {
    let wide: Vec<u16> = MICA_WRITER_MUTEX.encode_utf16().chain([0]).collect();
    let h = unsafe { CreateMutexW(null(), 0, wide.as_ptr()) };
    if h.is_null() {
        return None;
    }
    let wait = unsafe { WaitForSingleObject(h, 5_000) };
    if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
        Some(NamedMutexGuard(h))
    } else {
        unsafe { CloseHandle(h) };
        None
    }
}

/// Best-effort GC removing generational files older than `current_gen.saturating_sub(1)`.
/// Silently ignores `ERROR_SHARING_VIOLATION` / `ERROR_USER_MAPPED_FILE` while readers stay mapped.
pub fn gc_old_generations(dir: &Path, current_gen: u64) {
    let keep_from = current_gen.saturating_sub(1);
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(s) = name.to_str() else { continue };
        let Some(num) = s.strip_prefix("mica_v1.").and_then(|r| r.strip_suffix(".bin")) else {
            continue;
        };
        if let Ok(file_gen) = num.parse::<u64>() && file_gen < keep_from {
            let _ = crate::user_fs::remove_file(entry.path());
        }
    }
}

/// Writes `mica_v1.<generation>.tmp`, flushes with `sync_all`, renames to `mica_v1.<generation>.bin`, and runs GC.
pub fn publish_mica_cache_in_dir(dir: &Path, generation: u64, encoded: &[u8]) -> std::io::Result<PathBuf> {
    let _guard = acquire_writer_mutex();
    crate::user_fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("mica_v1.{generation}.tmp"));
    let final_path = dir.join(cache_file_name(generation));
    crate::user_fs::run(|| {
        let mut f = File::create(&tmp)?;
        f.write_all(encoded)?;
        f.sync_all()
    })?;
    crate::user_fs::rename(&tmp, &final_path)?;
    gc_old_generations(dir, generation);
    Ok(final_path)
}

/// Publishes a new cache generation, persists `MicaGen` in `HKCU\Software\WinRust`, and broadcasts `WinRust.MicaChanged`.
pub fn publish_mica_cache(dir: &Path, generation: u64, encoded: &[u8]) -> std::io::Result<PathBuf> {
    let path = publish_mica_cache_in_dir(dir, generation, encoded)?;
    let _ = crate::reg::set_dword(MICA_REG_KEY, MICA_GEN_VALUE, generation as u32);
    let msg_wide: Vec<u16> = MICA_CHANGED_MSG.encode_utf16().chain([0]).collect();
    let msg = unsafe { RegisterWindowMessageW(msg_wide.as_ptr()) };
    if msg != 0 {
        unsafe {
            let _ = SendNotifyMessageW(HWND_BROADCAST, msg, generation as usize, 0);
        }
    }
    Ok(path)
}

/// Read-only memory-mapped view of an immutable `mica_v1.<gen>.bin` cache file.
pub struct MappedMicaCache {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    len: usize,
    mapping: HANDLE,
    file: HANDLE,
}

impl MappedMicaCache {
    /// Opens, maps read-only, and validates `mica_v1.<gen>.bin` before exposing its view.
    pub fn open(path: &Path) -> Result<Self, MicaCacheError> {
        let wide: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
        let file = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_DELETE,
                null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };
        if file == INVALID_HANDLE_VALUE || file.is_null() {
            return Err(MicaCacheError::Truncated);
        }
        let mut size: i64 = 0;
        if unsafe { GetFileSizeEx(file, &mut size) } == 0 || size < HEADER_BYTES as i64 {
            unsafe { CloseHandle(file) };
            return Err(MicaCacheError::Truncated);
        }
        let mapping = unsafe { CreateFileMappingW(file, null(), PAGE_READONLY, 0, 0, null()) };
        if mapping.is_null() {
            unsafe { CloseHandle(file) };
            return Err(MicaCacheError::Truncated);
        }
        let view = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0) };
        if view.Value.is_null() {
            unsafe {
                CloseHandle(mapping);
                CloseHandle(file);
            }
            return Err(MicaCacheError::Truncated);
        }
        let mapped = Self { view, len: size as usize, mapping, file };
        let _ = mapped.view()?;
        Ok(mapped)
    }

    /// Returns a validated zero-copy view of the mapped cache bytes.
    pub fn view(&self) -> Result<MicaCacheView<'_>, MicaCacheError> {
        let slice = unsafe { std::slice::from_raw_parts(self.view.Value.cast::<u8>(), self.len) };
        decode_mica_cache(slice)
    }
}

impl Drop for MappedMicaCache {
    fn drop(&mut self) {
        unsafe {
            if !self.view.Value.is_null() {
                UnmapViewOfFile(self.view);
            }
            if !self.mapping.is_null() {
                CloseHandle(self.mapping);
            }
            if !self.file.is_null() && self.file != INVALID_HANDLE_VALUE {
                CloseHandle(self.file);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::mica_cache::{MicaMonitorEntry, encode_mica_cache};
    use crate::ui_metrics::{PhysPoint, PhysRect};

    #[test]
    fn publish_and_map_generational_cache_cleans_old_generations() {
        let dir = std::env::temp_dir().join(format!("winrust-mica-cache-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let px = [12u8, 34, 56, 255].repeat(4);
        let enc1 = encode_mica_cache(
            1,
            11,
            &[MicaMonitorEntry {
                device_name_hash: 1,
                rect: PhysRect { left: 0, top: 0, right: 100, bottom: 100 },
                width: 2,
                height: 2,
                bgra_opaque: &px,
            }],
        )
        .unwrap();
        let enc3 = encode_mica_cache(
            3,
            33,
            &[MicaMonitorEntry {
                device_name_hash: 1,
                rect: PhysRect { left: 0, top: 0, right: 100, bottom: 100 },
                width: 2,
                height: 2,
                bgra_opaque: &px,
            }],
        )
        .unwrap();

        let p1 = publish_mica_cache_in_dir(&dir, 1, &enc1).unwrap();
        let p3 = publish_mica_cache_in_dir(&dir, 3, &enc3).unwrap();
        assert!(!p1.exists(), "generation 1 should be GC'd when generation 3 is published");
        assert_eq!(p3.file_name().and_then(|n| n.to_str()), Some("mica_v1.3.bin"));

        let mapped = MappedMicaCache::open(&p3).unwrap();
        let view = mapped.view().unwrap();
        assert_eq!(view.generation, 3);
        assert_eq!(view.sample_bgra_at(PhysPoint { x: 50, y: 50 }), Some([12, 34, 56, 255]));
        drop(mapped);
        let _ = fs::remove_dir_all(&dir);
    }
}
