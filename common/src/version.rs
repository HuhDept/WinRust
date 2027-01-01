//! Windows OS version and Update Build Revision (UBR) detection.
//!
//! Queries `(major, minor, build)` from `ntdll!RtlGetVersion` (unaffected by application manifest version shims)
//! and `UBR` from `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\UBR` (`REG_DWORD`, falling back to `0`).
use std::{mem::size_of, sync::OnceLock};

const CURRENT_VERSION_KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";

/// Parses a `CurrentBuildNumber` registry string without panicking on whitespace or malformed values.
fn parse_build(text: Option<&str>) -> Option<u32> {
    text.and_then(|s| s.trim().parse().ok())
}

/// Composes `(major, minor, build, ubr)` from `RtlGetVersion` output, registry fallback values, and `UBR`.
///
/// Pure helper so fallback and boundary behavior are unit-tested without Win32 calls.
const fn compose(
    rtl: Option<(u32, u32, u32)>,
    reg_major: Option<u32>,
    reg_minor: Option<u32>,
    reg_build: Option<u32>,
    ubr: Option<u32>,
) -> (u32, u32, u32, u32) {
    let (major, minor, build) = match rtl {
        Some((maj, min, bld)) if bld > 0 => (maj, min, bld),
        _ => (
            match reg_major { Some(v) => v, None => 0 },
            match reg_minor { Some(v) => v, None => 0 },
            match reg_build { Some(v) => v, None => 0 },
        ),
    };
    let ubr = match ubr { Some(v) => v, None => 0 };
    (major, minor, build, ubr)
}

/// Normalizes enablement-package builds to their shared servicing base:
/// Windows 10 20H2–22H2 (`19042..=19045` -> `19041`), Windows 11 23H2 (`22631` -> `22621`),
/// and Windows 11 25H2 (`26200` -> `26100`).
const fn servicing_base(build: u32) -> u32 {
    match build {
        19042..=19045 => 19041,
        22631 => 22621,
        26200 => 26100,
        _ => build,
    }
}

/// True when `version` `(major, minor, build, ubr)` is at least `(min_build, min_ubr)` on its servicing line.
///
/// Enablement-package builds that share a servicing line (`19042..=19045`/`19041`, `22631`/`22621`, `26200`/`26100`)
/// are normalized to their base build before comparison so UBR thresholds apply accurately across the line.
/// Because `min_build` is normalized too, a threshold naming an enablement build (e.g. `22631` or `26200`) also
/// matches its base build at the same UBR; callers gating on the enablement release itself must check feature/registry state.
pub const fn build_ubr_at_least(version: (u32, u32, u32, u32), min_build: u32, min_ubr: u32) -> bool {
    let (_, _, build, ubr) = version;
    let base = servicing_base(build);
    let min_base = servicing_base(min_build);
    base > min_base || (base == min_base && ubr >= min_ubr)
}

fn rtl_get_version() -> Option<(u32, u32, u32)> {
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(lpVersionInformation: *mut OSVERSIONINFOW) -> i32;
    }

    let mut info: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    info.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
    let status = unsafe { RtlGetVersion(&mut info) };
    (status >= 0 && info.dwBuildNumber > 0).then_some((info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber))
}

fn query_windows_version() -> (u32, u32, u32, u32) {
    let rtl = rtl_get_version();
    let (reg_major, reg_minor, reg_build) = if rtl.is_some() {
        (None, None, None)
    } else {
        (
            crate::reg::get_dword(CURRENT_VERSION_KEY, "CurrentMajorVersionNumber"),
            crate::reg::get_dword(CURRENT_VERSION_KEY, "CurrentMinorVersionNumber"),
            parse_build(crate::reg::get_text(CURRENT_VERSION_KEY, "CurrentBuildNumber").as_deref()),
        )
    };
    let ubr = crate::reg::get_dword(CURRENT_VERSION_KEY, "UBR");
    compose(rtl, reg_major, reg_minor, reg_build, ubr)
}

/// The Windows version as `(major, minor, build, ubr)`, cached once per process.
///
/// A cumulative update installed without rebooting/restarting the process is not reflected until restart,
/// which is acceptable because UBR consolidates on reboot. `ubr` falls back to `0` if missing.
pub fn windows_version() -> (u32, u32, u32, u32) {
    static VERSION: OnceLock<(u32, u32, u32, u32)> = OnceLock::new();
    *VERSION.get_or_init(query_windows_version)
}

/// The Windows build number (19045 = Windows 10 22H2, 22000 and up = Windows 11), read once. 0 if unavailable.
pub fn windows_build() -> u32 {
    windows_version().2
}

/// Windows 11 or later: the taskbar moved its buttons to the middle there.
pub fn win11() -> bool {
    windows_build() >= 22000
}

/// True when the running Windows is at least `(min_build, min_ubr)` (e.g. `(26100, 2605)` or `(26100, 4770)`).
pub fn windows_build_at_least(min_build: u32, min_ubr: u32) -> bool {
    build_ubr_at_least(windows_version(), min_build, min_ubr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_ubr_boundaries_26100_2605_and_4770() {
        // 26100.2605 threshold
        assert!(!build_ubr_at_least((10, 0, 26100, 2604), 26100, 2605));
        assert!(build_ubr_at_least((10, 0, 26100, 2605), 26100, 2605));
        assert!(build_ubr_at_least((10, 0, 26100, 2606), 26100, 2605));

        // 26100.4770 threshold
        assert!(!build_ubr_at_least((10, 0, 26100, 4769), 26100, 4770));
        assert!(build_ubr_at_least((10, 0, 26100, 4770), 26100, 4770));
        assert!(build_ubr_at_least((10, 0, 26100, 4771), 26100, 4770));

        // Shared servicing lines (19042..=19045/19041, 22631/22621, 26200/26100) compare UBR on the same base
        assert!(!build_ubr_at_least((10, 0, 19045, 0), 19041, 6000));
        assert!(!build_ubr_at_least((10, 0, 19045, 0), 19044, 6000));
        assert!(build_ubr_at_least((10, 0, 19045, 6000), 19041, 6000));
        assert!(build_ubr_at_least((10, 0, 19042, 6000), 19045, 6000));
        assert!(!build_ubr_at_least((10, 0, 22631, 4169), 22621, 6000));
        assert!(build_ubr_at_least((10, 0, 22631, 6000), 22621, 6000));
        assert!(!build_ubr_at_least((10, 0, 26200, 5200), 26100, 6000));
        assert!(build_ubr_at_least((10, 0, 26200, 6000), 26100, 6000));
        assert!(build_ubr_at_least((10, 0, 26200, 4770), 26100, 4770));
        assert!(!build_ubr_at_least((10, 0, 26200, 0), 26100, 4770));

        // Truly newer build line still passes older build thresholds regardless of UBR
        assert!(build_ubr_at_least((10, 0, 27000, 0), 26100, 4770));

        // Older build with very high UBR never satisfies newer build threshold
        assert!(!build_ubr_at_least((10, 0, 22631, 9999), 26100, 2605));
        assert!(!build_ubr_at_least((10, 0, 19045, u32::MAX), 22000, 0));

        // Zero/unavailable version never falsely passes non-zero threshold
        assert!(!build_ubr_at_least((0, 0, 0, 0), 26100, 0));
        assert!(!build_ubr_at_least((0, 0, 0, 0), 0, 1));
        assert!(build_ubr_at_least((0, 0, 0, 0), 0, 0));
    }

    #[test]
    fn compose_prefers_rtl_and_falls_back_safely() {
        // Normal path: RtlGetVersion + UBR
        assert_eq!(compose(Some((10, 0, 26100)), Some(9), Some(9), Some(19045), Some(2605)), (10, 0, 26100, 2605));

        // Missing UBR falls back to 0 without panic
        assert_eq!(compose(Some((10, 0, 26100)), None, None, None, None), (10, 0, 26100, 0));

        // RtlGetVersion failure falls back to registry values
        assert_eq!(compose(None, Some(10), Some(0), Some(22631), Some(4169)), (10, 0, 22631, 4169));
        assert_eq!(compose(None, None, None, Some(19045), None), (0, 0, 19045, 0));

        // Zero build from RtlGetVersion treated as invalid and falls back to registry
        assert_eq!(compose(Some((10, 0, 0)), Some(10), Some(0), Some(19045), Some(500)), (10, 0, 19045, 500));

        // Total failure returns (0, 0, 0, 0) without panic
        assert_eq!(compose(None, None, None, None, None), (0, 0, 0, 0));
    }

    #[test]
    fn parse_build_handles_whitespace_and_invalid_strings() {
        assert_eq!(parse_build(Some("26100")), Some(26100));
        assert_eq!(parse_build(Some("  19045\r\n")), Some(19045));
        assert_eq!(parse_build(Some("")), None);
        assert_eq!(parse_build(Some("not-a-build")), None);
        assert_eq!(parse_build(None), None);
    }

    #[test]
    fn live_windows_version_is_consistent() {
        let (major, _minor, build, ubr) = windows_version();
        assert!(major > 0, "expected non-zero major version, got {major}");
        // Any Windows these programs run on is 10 or later; 0 would mean RtlGetVersion and the registry fallback both broke.
        assert!(build >= 10240, "expected Windows 10+ build, got {build}");
        if build >= 19045 {
            assert!(ubr > 0, "expected non-zero UBR on build {build}, got {ubr}");
        }
        assert_eq!(windows_build(), build);
        assert_eq!(win11(), build >= 22000);
        assert!(windows_build_at_least(build, ubr));
        assert!(!windows_build_at_least(build.saturating_add(1000), 0));
    }
}
