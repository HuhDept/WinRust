//! Programs that ask for `highestAvailable` (mmc.exe, regedit.exe). The shell raises them for an administrator; started
//! with CreateProcessW, Disk Management opened without rights and could not reach the disks (#4707).
use crate::elevate::{can_elevate, elevation_type};
use std::path::Path;
use windows_sys::Win32::Security::TOKEN_ELEVATION_TYPE;

/// Whether the shell would have asked UAC before starting `exe` from this process.
pub(super) fn wants_elevation(exe: &str) -> bool {
    let compat = std::env::var("__COMPAT_LAYER").unwrap_or_default();
    decide(elevation_type(), &compat, || winrust_common::launch::highest_available_exe(Path::new(exe)))
}

/// Only an administrator's limited token is raised: a standard user keeps the program as it is, and an elevated one has
/// nothing to ask for.
fn decide(kind: Option<TOKEN_ELEVATION_TYPE>, compat: &str, highest: impl FnOnce() -> bool) -> bool {
    can_elevate(kind, compat) && highest()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Security::{TokenElevationTypeDefault, TokenElevationTypeFull, TokenElevationTypeLimited};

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
