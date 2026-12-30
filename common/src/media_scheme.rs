//! Layer 2 opt-in reversible media scheme: baseline capture, MSIX guard, and the settings broadcast.
//! Std + Win32 only (kernel32/user32 via windows-sys), no external crates.
use crate::chrome::cur_validate::{is_safe_relative_name, MediaValidationError};

/// Result of capturing the pre-WinRust cursor/sound baseline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaBaselineBackup {
    pub winrust_scheme_active: bool,
    pub cursors: Vec<(String, String)>,
    pub sounds: Vec<(String, String)>,
}

/// Captures the baseline once. If a WinRust scheme is already active, preserves the original backup
/// intact: rotating packs never overwrites the user's original baseline.
pub fn capture_baseline_if_inactive(
    existing: Option<&MediaBaselineBackup>,
    current_cursors: Vec<(String, String)>,
    current_sounds: Vec<(String, String)>,
) -> MediaBaselineBackup {
    if let Some(prev) = existing {
        if prev.winrust_scheme_active {
            return prev.clone();
        }
    }
    MediaBaselineBackup {
        winrust_scheme_active: false,
        cursors: current_cursors,
        sounds: current_sounds,
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// True when running inside an MSIX package (Layer 2 is disabled there). Reads
/// `GetCurrentPackageFullName` from kernel32.dll, loaded from System32 only; a missing export
/// or an error other than success means "not packaged".
pub fn is_packaged_msix() -> bool {
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    let handle = unsafe { LoadLibraryExW(wide("kernel32.dll").as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if handle.is_null() {
        return false;
    }
    let symbol = b"GetCurrentPackageFullName\0";
    let proc = unsafe { GetProcAddress(handle, symbol.as_ptr()) };
    if proc.is_none() {
        unsafe { FreeLibrary(handle) };
        return false;
    }
    let r = unsafe {
        let f: unsafe extern "system" fn(*mut u16, *mut u32) -> i32 = std::mem::transmute(proc.unwrap());
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        f(buf.as_mut_ptr(), &mut len) == 0 // 0 = a package name was written: we are inside MSIX
    };
    unsafe { FreeLibrary(handle) };
    r
}

/// Broadcasts `WM_SETTINGCHANGE` to all top-level windows without blocking on a hung one.
/// Returns the raw LRESULT; never sends `SPIF_SENDCHANGE` (blocking).
pub fn broadcast_media_change() -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};
    let mut result: usize = 0;
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, 0, SMTO_ABORTIFHUNG, 200, &mut result);
    }
    result as isize
}

/// Rejects media names that could escape a per-user folder or a registry value name.
pub fn validate_media_name(name: &str) -> Result<(), MediaValidationError> {
    if !is_safe_relative_name(name) {
        return Err(MediaValidationError::UnsafePath);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_preserves_original_when_active() {
        let orig = MediaBaselineBackup {
            winrust_scheme_active: true,
            cursors: vec![("arrow".into(), "winrust-arrow.cur".into())],
            sounds: vec![("click".into(), "winrust-click.wav".into())],
        };
        let switched = capture_baseline_if_inactive(
            Some(&orig),
            vec![("arrow".into(), "pack-b-arrow.cur".into())],
            vec![("click".into(), "pack-b-click.wav".into())],
        );
        assert_eq!(switched, orig, "an active baseline must never rotate away");
    }

    #[test]
    fn baseline_captures_when_inactive() {
        let switched = capture_baseline_if_inactive(
            None,
            vec![("arrow".into(), "a.cur".into())],
            vec![("click".into(), "c.wav".into())],
        );
        assert!(!switched.winrust_scheme_active);
        assert_eq!(switched.cursors, vec![("arrow".into(), "a.cur".into())]);
        assert_eq!(switched.sounds, vec![("click".into(), "c.wav".into())]);
    }

    #[test]
    fn unsafe_names_rejected() {
        assert!(validate_media_name("arrow.cur").is_ok());
        assert_eq!(validate_media_name("../evil.cur"), Err(MediaValidationError::UnsafePath));
        assert_eq!(validate_media_name("a:b"), Err(MediaValidationError::UnsafePath));
    }

    #[test]
    fn unsafe_path_variants() {
        for bad in [r"a\b", "a/b", "a\0b", "..", "."] {
            assert_eq!(validate_media_name(bad), Err(MediaValidationError::UnsafePath), "{bad}");
        }
    }
}
