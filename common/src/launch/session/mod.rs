//! Borrowing the session user's token for starting programs (see mod.rs).
//!
//! A program started from the desktop runs with the token of sihost.exe (or Explorer when it is missing): a non-elevated
//! one whenever the session has one, so an elevated bar or installer does not hand admin rights to the apps it opens.
//! When the desktop itself runs unsplit elevated — UAC turned off (`EnableLUA = 0`), or the built-in Administrator with
//! Admin Approval Mode off (`FilterAdministratorToken` absent or `0`) — programs get the desktop's elevated token instead
//! of falling back to `runas /trustlevel:0x20000`.

use super::SessionWaitOutcome;
use std::path::Path;
use windows_sys::Win32::Foundation::CloseHandle;

mod donor;
mod identity;
mod linked;
mod spawn;

pub(super) use donor::{donor_elevations, is_uac_disabled_value, unsplit_elevated_allowed, DonorToken};
#[cfg(test)]
pub(super) use donor::{CallerTokenKind, SessionPolicy};
pub(super) use identity::{current_session_policy, enable_lua};
pub(super) use linked::{is_clean_medium_session_token, linked_session_donors};
pub(super) use spawn::{as_session_user_result, as_session_user_wait_outcome};
#[cfg(test)]
pub(super) use spawn::spawn_with_token;
use donor::donor_token_choice;

/// Processes in this session whose token a program started from the desktop gets: sihost.exe first, Explorer after it.
pub(super) fn session_donors() -> Vec<u32> {
    use windows_sys::Win32::System::{
        Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
        RemoteDesktop::ProcessIdToSessionId,
    };
    unsafe {
        let mut mine = 0u32;
        ProcessIdToSessionId(std::process::id(), &mut mine);
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return vec![];
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut donors: Vec<(u8, u32)> = vec![];
        let mut more = Process32FirstW(snap, &mut pe) != 0;
        while more {
            let name = String::from_utf16_lossy(&pe.szExeFile[..pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(0)]).to_lowercase();
            let rank = match name.as_str() {
                "sihost.exe" => Some(0),
                "explorer.exe" => Some(1),
                _ => None,
            };
            let mut s = u32::MAX;
            if let Some(r) = rank
                && ProcessIdToSessionId(pe.th32ProcessID, &mut s) != 0
                && s == mine
            {
                donors.push((r, pe.th32ProcessID));
            }
            more = Process32NextW(snap, &mut pe) != 0;
        }
        CloseHandle(snap);
        donors.sort();
        donors.into_iter().map(|(_, pid)| pid).collect()
    }
}

/// Whether the token is elevated (an administrator's full token, as every process has with UAC turned off); None when
/// Windows would not say.
pub(super) fn token_elevation(tok: windows_sys::Win32::Foundation::HANDLE) -> Option<bool> {
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TokenElevation};
    let mut elev = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut len = 0u32;
    let ok = unsafe { GetTokenInformation(tok, TokenElevation, &mut elev as *mut _ as *mut _, size_of::<TOKEN_ELEVATION>() as u32, &mut len) };
    (ok != 0).then_some(elev.TokenIsElevated != 0)
}

/// True when this session has a non-elevated token to borrow (sihost.exe, Explorer, or another clean
/// medium-integrity process in the elevated caller's linked non-elevated logon session). With UAC
/// turned off every process of an administrator is elevated, these included, so there is none to borrow.
pub fn has_session_user_token() -> bool {
    use windows_sys::Win32::{
        Security::TOKEN_QUERY,
        System::Threading::{OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    let primary = session_donors().into_iter().any(|pid| unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return false;
        }
        let mut tok = std::ptr::null_mut();
        let got = OpenProcessToken(p, TOKEN_QUERY, &mut tok) != 0;
        CloseHandle(p);
        if !got {
            return false;
        }
        let elevation = token_elevation(tok);
        CloseHandle(tok);
        elevation == Some(false)
    });
    primary || (super::elevated() && linked::has_linked_session_donor())
}

/// True when this process is an unsplit elevated administrator in an elevated desktop session:
/// UAC off (`EnableLUA = 0`), or the built-in Administrator with Admin Approval Mode off
/// (`FilterAdministratorToken` absent or `0`), where stock Explorer itself runs programs elevated.
/// Fail-closed for split-token UAC administrators, service accounts, standard-user desktops, and unreadable states.
pub fn unsplit_elevated_desktop() -> bool {
    let elevations = donor_elevations(&session_donors());
    unsplit_elevated_for(super::elevated(), &elevations)
}

pub(super) fn unsplit_elevated_for(caller_elevated: bool, elevations: &[Option<bool>]) -> bool {
    unsplit_elevated_allowed(&current_session_policy(caller_elevated, elevations))
}

/// Kept for compatibility with existing callers; equivalent to [`unsplit_elevated_desktop`].
pub fn all_session_donors_elevated() -> bool {
    unsplit_elevated_desktop()
}

#[link(name = "userenv")]
unsafe extern "system" {
    fn CreateEnvironmentBlock(env: *mut *mut core::ffi::c_void, token: windows_sys::Win32::Foundation::HANDLE, inherit: i32) -> i32;
    fn DestroyEnvironmentBlock(env: *mut core::ffi::c_void) -> i32;
    fn GetUserProfileDirectoryW(token: windows_sys::Win32::Foundation::HANDLE, dir: *mut u16, len: *mut u32) -> i32;
}

/// Encodes a non-empty working directory as NUL-terminated UTF-16, or `None` so callers pass `NULL` (never `""`).
pub(super) fn cwd_wide(cwd: Option<&Path>) -> Option<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let dir = cwd.filter(|p| !p.as_os_str().is_empty())?;
    let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
    if wide.is_empty() || wide[0] == 0 {
        return None;
    }
    wide.push(0);
    Some(wide)
}

/// Profile folder of the user identified by `tok` as NUL-terminated UTF-16, or `None` if unavailable.
pub(super) fn token_profile_dir(tok: windows_sys::Win32::Foundation::HANDLE) -> Option<Vec<u16>> {
    if tok.is_null() {
        return None;
    }
    let mut len = 0u32;
    unsafe {
        GetUserProfileDirectoryW(tok, std::ptr::null_mut(), &mut len);
        if len <= 1 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        if GetUserProfileDirectoryW(tok, buf.as_mut_ptr(), &mut len) == 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        if end == 0 {
            return None;
        }
        buf.truncate(end);
        buf.push(0);
        Some(buf)
    }
}

fn enable_privilege(name: &str) {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, LUID},
        Security::{AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    unsafe {
        let mut tok = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut tok) == 0 {
            return;
        }
        let mut luid = LUID { LowPart: 0, HighPart: 0 };
        let name_w: Vec<u16> = name.encode_utf16().chain([0]).collect();
        if LookupPrivilegeValueW(std::ptr::null(), name_w.as_ptr(), &mut luid) != 0 {
            let tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }] };
            AdjustTokenPrivileges(tok, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut());
        }
        CloseHandle(tok);
    }
}

/// Maps a `WaitForSingleObject` return value after spawn: only `WAIT_OBJECT_0` (0) confirms exit;
/// `WAIT_TIMEOUT` and `WAIT_FAILED` return `TimedOut` so callers never launch a duplicate copy.
pub(super) fn decode_wait_outcome(wait_status: u32) -> SessionWaitOutcome {
    if wait_status == 0 {
        SessionWaitOutcome::Exited
    } else {
        SessionWaitOutcome::TimedOut
    }
}

/// Tries each donor in order, stopping immediately on `Exited` OR `TimedOut` so a timed-out child
/// never triggers a duplicate launch on a later donor.
fn try_wait_donors<I: IntoIterator>(items: I, mut attempt: impl FnMut(I::Item) -> SessionWaitOutcome) -> SessionWaitOutcome {
    for item in items {
        match attempt(item) {
            SessionWaitOutcome::NotLaunched => {}
            done => return done,
        }
    }
    SessionWaitOutcome::NotLaunched
}

/// Result of attempting to launch a program under the session user's token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SessionLaunchOutcome {
    /// Child process was launched.
    Started,
    /// Launch failed on an unsplit elevated desktop (`EnableLUA = 0` or unfiltered built-in Administrator):
    /// callers MUST NOT fall back to `runas /trustlevel:0x20000`, which fabricates a crippled Basic User token
    /// (`Administrators = DENY_ONLY`) that cannot re-elevate when UAC is disabled (#4010, #3515, #4472).
    FailedNoFallback,
    /// Launch failed in a split-token / UAC-enabled session: callers that permit `runas /trustlevel` may fall back,
    /// while callers like `session_user_args` fail closed.
    FailedTryBasic,
}

/// Starts `cmdline` with the session's own token (non-elevated whenever a non-elevated donor exists; elevated
/// desktop token on `EnableLUA = 0` or unfiltered built-in Administrator, never `runas /trustlevel:0x20000`).
pub(super) fn as_session_user(cmdline: &str, cwd: Option<&Path>) -> bool {
    as_session_user_wait_outcome(cmdline, cwd, None) != SessionWaitOutcome::NotLaunched
}

#[cfg(test)]
mod tests {
    use super::{cwd_wide, token_profile_dir};
    use std::path::Path;
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        Security::TOKEN_QUERY,
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };

    #[test]
    fn cwd_wide_returns_none_for_missing_or_empty_path() {
        assert_eq!(cwd_wide(None), None);
        assert_eq!(cwd_wide(Some(Path::new(""))), None);
        let w = cwd_wide(Some(Path::new(r"C:\Windows"))).expect("non-empty cwd");
        assert_eq!(w.last(), Some(&0));
        assert_eq!(String::from_utf16_lossy(&w[..w.len() - 1]), r"C:\Windows");
    }

    #[test]
    fn token_profile_dir_resolves_current_process_token_and_rejects_null() {
        assert_eq!(token_profile_dir(std::ptr::null_mut()), None);
        unsafe {
            let mut tok = std::ptr::null_mut();
            assert_ne!(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok), 0);
            let dir = token_profile_dir(tok).expect("current token has a profile directory");
            CloseHandle(tok);
            assert_eq!(dir.last(), Some(&0));
            let path = String::from_utf16_lossy(&dir[..dir.len() - 1]);
            assert!(!path.is_empty());
            assert!(Path::new(&path).is_dir(), "profile directory does not exist: {path}");
        }
    }
}
