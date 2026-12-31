//! Shared UAC elevation policy for wintools: `app.manifest` stays `asInvoker` so accessories and pass-throughs
//! never force prompts, while admin tools (mirroring Windows' `highestAvailable`) elevate on launch when appropriate.
use crate::gui::w;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Security::{GetTokenInformation, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TokenElevationType, TokenElevationTypeLimited},
    System::Threading::{GetCurrentProcess, OpenProcessToken},
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOW},
};

/// Sentinel passed to the re-launched process so a failed/partial elevation never loops.
pub const NO_ELEVATE_FLAG: &str = "--no-elevate";

/// Sub-tools that mirror Windows' `highestAvailable` behavior by prompting a limited administrator on launch.
/// Other tools (`disks`, `devices`, `events`) can be added here when desired without changing `app.manifest`.
const AUTO_ELEVATE_TOOLS: &[&str] = &["regedit"];

/// Whether `tool` should auto-elevate on startup given the current process token, compat layer, and arguments.
fn should_auto_elevate(tool: &str, args: &[String], kind: Option<TOKEN_ELEVATION_TYPE>, compat: &str) -> bool {
    AUTO_ELEVATE_TOOLS.contains(&tool)
        && !args.iter().any(|a| a == NO_ELEVATE_FLAG)
        && can_elevate(kind, compat)
}

/// Only an administrator's limited token is raised: a standard user keeps the program as it is, and an elevated one has
/// nothing to ask for. Respects `__COMPAT_LAYER=RunAsInvoker`.
pub(crate) fn can_elevate(kind: Option<TOKEN_ELEVATION_TYPE>, compat: &str) -> bool {
    kind == Some(TokenElevationTypeLimited)
        && !compat.split_whitespace().any(|l| l.eq_ignore_ascii_case("RunAsInvoker"))
}

pub(crate) fn elevation_type() -> Option<TOKEN_ELEVATION_TYPE> {
    let (mut token, mut kind, mut n): (_, TOKEN_ELEVATION_TYPE, u32) = (null_mut(), 0, 0);
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let ok = GetTokenInformation(
            token,
            TokenElevationType,
            (&mut kind as *mut TOKEN_ELEVATION_TYPE).cast(),
            size_of::<TOKEN_ELEVATION_TYPE>() as u32,
            &mut n,
        );
        CloseHandle(token);
        (ok != 0).then_some(kind)
    }
}

/// Re-launches this executable elevated for `tool` when needed. Returns `true` when the elevated instance started
/// and this unelevated process should exit; returns `false` on cancel/failure so the caller opens unelevated.
pub fn maybe_elevate(tool: &str, args: &[String]) -> bool {
    let compat = std::env::var("__COMPAT_LAYER").unwrap_or_default();
    if !should_auto_elevate(tool, args, elevation_type(), &compat) {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let (verb, exe, params) = (w("runas"), w(&exe.display().to_string()), w(&format!("{tool} {NO_ELEVATE_FLAG}")));
    let code = unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), exe.as_ptr(), params.as_ptr(), null(), SW_SHOW) };
    code as isize > 32
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Security::{TokenElevationTypeDefault, TokenElevationTypeFull};

    #[test]
    fn only_listed_tools_elevate_for_a_limited_administrator() {
        assert!(should_auto_elevate("regedit", &[], Some(TokenElevationTypeLimited), ""));
        assert!(!should_auto_elevate("regedit", &[NO_ELEVATE_FLAG.to_string()], Some(TokenElevationTypeLimited), ""));
        assert!(!should_auto_elevate("regedit", &[], Some(TokenElevationTypeLimited), "~ RunAsInvoker"));
        assert!(!should_auto_elevate("regedit", &[], Some(TokenElevationTypeDefault), ""), "standard user");
        assert!(!should_auto_elevate("regedit", &[], Some(TokenElevationTypeFull), ""), "already elevated");
        assert!(!should_auto_elevate("regedit", &[], None, ""));
        for tool in ["notepad", "calc", "player", "notify", "events", "devices", "disks"] {
            assert!(!should_auto_elevate(tool, &[], Some(TokenElevationTypeLimited), ""), "{tool} should stay unelevated");
        }
        assert!(elevation_type().is_some());
    }
}
