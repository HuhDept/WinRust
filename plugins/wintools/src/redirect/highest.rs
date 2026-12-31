//! Programs that ask for `highestAvailable` (mmc.exe, regedit.exe). The shell raises them for an administrator; started
//! with CreateProcessW, Disk Management opened without rights and could not reach the disks (#4707).
use std::{path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Security::{GetTokenInformation, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TokenElevationType, TokenElevationTypeLimited},
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

/// Whether the shell would have asked UAC before starting `exe` from this process.
pub(super) fn wants_elevation(exe: &str) -> bool {
    let compat = std::env::var("__COMPAT_LAYER").unwrap_or_default();
    decide(elevation_type(), &compat, || winrust_common::launch::highest_available_exe(Path::new(exe)))
}

/// Only an administrator's limited token is raised: a standard user keeps the program as it is, and an elevated one has
/// nothing to ask for.
fn decide(kind: Option<TOKEN_ELEVATION_TYPE>, compat: &str, highest: impl FnOnce() -> bool) -> bool {
    kind == Some(TokenElevationTypeLimited)
        && !compat.split_whitespace().any(|l| l.eq_ignore_ascii_case("RunAsInvoker"))
        && highest()
}

fn elevation_type() -> Option<TOKEN_ELEVATION_TYPE> {
    let (mut token, mut kind, mut n): (_, TOKEN_ELEVATION_TYPE, u32) = (null_mut(), 0, 0);
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let ok = GetTokenInformation(token, TokenElevationType, (&mut kind as *mut TOKEN_ELEVATION_TYPE).cast(), size_of::<TOKEN_ELEVATION_TYPE>() as u32, &mut n);
        CloseHandle(token);
        (ok != 0).then_some(kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Security::{TokenElevationTypeDefault, TokenElevationTypeFull};

    #[test]
    fn only_a_limited_administrator_is_asked_to_elevate() {
        assert!(decide(Some(TokenElevationTypeLimited), "", || true));
        assert!(!decide(Some(TokenElevationTypeLimited), "", || false), "notepad.exe stays as it is");
        assert!(!decide(Some(TokenElevationTypeLimited), "~ RunAsInvoker", || true));
        assert!(!decide(Some(TokenElevationTypeDefault), "", || true), "a standard user");
        assert!(!decide(Some(TokenElevationTypeFull), "", || true), "already elevated: no second prompt");
        assert!(!decide(None, "", || true));
        assert!(elevation_type().is_some());
    }
}
