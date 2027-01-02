//! Borrowing the session user's token for starting programs (see mod.rs).
//!
//! A program started from the desktop runs with the token of sihost.exe (or Explorer when it is missing): a non-elevated
//! one whenever the session has one, so an elevated bar or installer does not hand admin rights to the apps it opens.
//! When every session donor is elevated — UAC turned off (`EnableLUA = 0`), or an administrator account that is never
//! filtered (the built-in Administrator with Admin Approval Mode off) — the desktop runs programs elevated too, so then
//! a program gets the elevated token, as from Explorer.

use super::SessionWaitOutcome;
use std::path::Path;
use windows_sys::Win32::Foundation::CloseHandle;

mod donor;
mod linked;
pub(super) use donor::{donor_elevations, elevated_donor_allowed};
use donor::{donor_token_choice, DonorToken};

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

/// True when this process is elevated and every session donor is elevated, so the desktop itself runs programs elevated:
/// UAC off (`EnableLUA = 0`), or an administrator account that is never filtered (the built-in Administrator with Admin
/// Approval Mode off). Unknown donors, an empty donor list, or an unelevated caller return false.
pub fn all_session_donors_elevated() -> bool {
    elevated_donor_allowed(super::elevated(), &donor_elevations(&session_donors()))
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

/// Starts a program under a session donor. Inside a closed job, parent-process spawning runs first so the child escapes
/// the job; outside a closed job, direct token spawning runs first and falls back to parent-process spawning only when
/// launch fails (`NotLaunched`), avoiding duplicate launches on timeout and `runas /trustlevel:0x20000` (#3907).
fn spawn_for_donor(
    leave: bool,
    mut via_parent: impl FnMut() -> SessionWaitOutcome,
    mut via_token: impl FnMut() -> SessionWaitOutcome,
) -> SessionWaitOutcome {
    let first = if leave { via_parent() } else { via_token() };
    if first != SessionWaitOutcome::NotLaunched {
        return first;
    }
    if leave { via_token() } else { via_parent() }
}

/// Starts cmdline with the token of the session's own shell host (sihost.exe, or Explorer when it is missing): the
/// token a program started from the desktop gets. A non-elevated donor is used whenever the session has one; an
/// elevated caller uses an elevated donor only when every session donor is elevated — UAC off (`EnableLUA = 0`), or
/// the built-in Administrator with Admin Approval Mode off (#3662) — also outside a closed job, where the bar is after
/// `leave_job`: `runas /trustlevel` would take the admin rights away, and nothing could ask for them back (#3492).
/// Needs an elevated caller. Prefers the local CreateProcessAsUserW call over CreateProcessWithTokenW
/// (which makes a Secondary Logon service RPC that adds hundreds of milliseconds on a loaded machine), falls back to
/// parent-process spawning under the donor when token spawning fails (#3907), and passes the target user's own
/// environment block. False when nothing was started.
pub(super) fn as_session_user(cmdline: &str, cwd: Option<&Path>) -> bool {
    as_session_user_wait_outcome(cmdline, cwd, None) != SessionWaitOutcome::NotLaunched
}

/// Starts `cmdline` as the session user and, when `wait_ms` is `Some(ms)`, waits up to `ms` milliseconds
/// for the launched child to exit, distinguishing `Exited`, `TimedOut`, and `NotLaunched`.
pub(super) fn as_session_user_wait_outcome(cmdline: &str, cwd: Option<&Path>, wait_ms: Option<u32>) -> SessionWaitOutcome {
    static PRIVS: std::sync::Once = std::sync::Once::new();
    PRIVS.call_once(|| {
        enable_privilege("SeAssignPrimaryTokenPrivilege");
        enable_privilege("SeIncreaseQuotaPrivilege");
        enable_privilege("SeImpersonatePrivilege");
    });
    let caller_elevated = super::elevated();
    let leave = super::job::closed();
    let donor_pids = session_donors();
    let elevations = donor_elevations(&donor_pids);
    let choice = donor_token_choice(&elevations, caller_elevated);
    let explicit_dir = cwd_wide(cwd);
    unsafe {
        if choice != DonorToken::None {
            let primary = try_wait_donors(donor_pids.iter().zip(&elevations), |(&pid, &elevation)| {
                if choice == DonorToken::Elevated {
                    if elevation == Some(true) {
                        super::job::start_outside_wait(pid, cmdline, true, cwd, true, wait_ms)
                    } else {
                        SessionWaitOutcome::NotLaunched
                    }
                } else if elevation == Some(false) {
                    try_unelevated_donor(pid, cmdline, cwd, explicit_dir.as_deref(), leave, wait_ms, None)
                } else {
                    SessionWaitOutcome::NotLaunched
                }
            });
            if primary != SessionWaitOutcome::NotLaunched {
                return primary;
            }
        }
        if linked::linked_token_fallback_allowed(caller_elevated, choice)
            && let Some((auth_id, fallback_pids)) = linked::linked_session_donors()
        {
            return try_wait_donors(fallback_pids, |pid| {
                try_unelevated_donor(pid, cmdline, cwd, explicit_dir.as_deref(), leave, wait_ms, Some(auth_id))
            });
        }
        SessionWaitOutcome::NotLaunched
    }
}

unsafe fn try_unelevated_donor(
    pid: u32,
    cmdline: &str,
    cwd: Option<&Path>,
    explicit_dir: Option<&[u16]>,
    leave: bool,
    wait_ms: Option<u32>,
    expected_auth_id: Option<(u32, i32)>,
) -> SessionWaitOutcome {
    use windows_sys::Win32::{
        Foundation::HANDLE,
        Security::{DuplicateTokenEx, SecurityImpersonation, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_QUERY, TokenPrimary},
        Storage::FileSystem::READ_CONTROL,
        System::Threading::{OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, WaitForSingleObject},
    };
    const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
    unsafe {
        let mut p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | READ_CONTROL, 0, pid);
        if p.is_null() {
            p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        }
        if p.is_null() {
            return SessionWaitOutcome::NotLaunched;
        }
        let mut tok: HANDLE = std::ptr::null_mut();
        let got = OpenProcessToken(p, TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY, &mut tok) != 0;
        if !got {
            if let Some(auth_id) = expected_auth_id {
                let mut qtok: HANDLE = std::ptr::null_mut();
                let clean = OpenProcessToken(p, TOKEN_QUERY, &mut qtok) != 0 && {
                    let ok = linked::is_clean_medium_session_token(qtok, auth_id);
                    CloseHandle(qtok);
                    ok
                };
                if !clean {
                    CloseHandle(p);
                    return SessionWaitOutcome::NotLaunched;
                }
            }
            // Fall back to parent-process spawn, which only needs TOKEN_QUERY on the donor.
            let outcome = super::job::start_under_parent_wait(pid, cmdline, true, cwd, false, leave, wait_ms);
            CloseHandle(p);
            return outcome;
        }
        let valid = match expected_auth_id {
            Some(auth_id) => linked::is_clean_medium_session_token(tok, auth_id),
            None => token_elevation(tok) == Some(false),
        };
        if !valid {
            CloseHandle(tok);
            CloseHandle(p);
            return SessionWaitOutcome::NotLaunched;
        }
        let outcome = spawn_for_donor(
            leave,
            || super::job::start_under_parent_wait(pid, cmdline, true, cwd, false, leave, wait_ms),
            || {
                let mut prim: HANDLE = std::ptr::null_mut();
                if DuplicateTokenEx(tok, MAXIMUM_ALLOWED, std::ptr::null(), SecurityImpersonation, TokenPrimary, &mut prim) == 0 {
                    return SessionWaitOutcome::NotLaunched;
                }
                let started = spawn_with_token(p, prim, cmdline, explicit_dir);
                CloseHandle(prim);
                if let Some(pi) = started {
                    let outcome = wait_ms.map_or(SessionWaitOutcome::Exited, |ms| decode_wait_outcome(WaitForSingleObject(pi.hProcess, ms)));
                    CloseHandle(pi.hProcess);
                    CloseHandle(pi.hThread);
                    outcome
                } else {
                    SessionWaitOutcome::NotLaunched
                }
            },
        );
        CloseHandle(tok);
        CloseHandle(p);
        outcome
    }
}

/// Starts `cmdline` suspended with `prim`, copies `donor`'s process/thread/token access rules (#3373, #3966),
/// and resumes the primary thread.
pub(super) unsafe fn spawn_with_token(
    donor: windows_sys::Win32::Foundation::HANDLE,
    prim: windows_sys::Win32::Foundation::HANDLE,
    cmdline: &str,
    explicit_dir: Option<&[u16]>,
) -> Option<windows_sys::Win32::System::Threading::PROCESS_INFORMATION> {
    use windows_sys::Win32::System::Threading::{
        CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW, CreateProcessWithTokenW, PROCESS_INFORMATION, ResumeThread, STARTUPINFOW,
    };
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let mut env: *mut core::ffi::c_void = std::ptr::null_mut();
        let has_env = CreateEnvironmentBlock(&mut env, prim, 0) != 0;
        let env_ptr = if has_env { env } else { std::ptr::null_mut() };
        let profile_dir = explicit_dir.is_none().then(|| token_profile_dir(prim)).flatten();
        let dir_ptr = explicit_dir.or(profile_dir.as_deref()).map_or(std::ptr::null(), |d| d.as_ptr());
        let flags = CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED;
        let mut cmd = wide(cmdline);
        let mut ok = CreateProcessAsUserW(prim, std::ptr::null(), cmd.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, flags, env_ptr, dir_ptr, &si, &mut pi) != 0;
        if !ok {
            cmd = wide(cmdline);
            ok = CreateProcessWithTokenW(prim, 0, std::ptr::null(), cmd.as_mut_ptr(), flags, env_ptr, dir_ptr, &si, &mut pi) != 0;
        }
        if has_env {
            DestroyEnvironmentBlock(env);
        }
        if ok {
            super::job::share_access(donor, &pi);
            ResumeThread(pi.hThread);
        }
        ok.then_some(pi)
    }
}

#[cfg(test)]
mod tests {
    use super::{SessionWaitOutcome, cwd_wide, spawn_for_donor, token_profile_dir};
    use std::cell::RefCell;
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

    #[test]
    fn spawn_for_donor_orders_parent_and_token_paths_by_job_state() {
        let order = RefCell::new(Vec::new());
        let record = |name: &'static str, out: SessionWaitOutcome| {
            order.borrow_mut().push(name);
            out
        };

        assert_eq!(
            spawn_for_donor(true, || record("parent", SessionWaitOutcome::Exited), || record("token", SessionWaitOutcome::Exited)),
            SessionWaitOutcome::Exited
        );
        assert_eq!(*order.borrow(), ["parent"]);

        order.borrow_mut().clear();
        assert_eq!(
            spawn_for_donor(true, || record("parent", SessionWaitOutcome::NotLaunched), || record("token", SessionWaitOutcome::Exited)),
            SessionWaitOutcome::Exited
        );
        assert_eq!(*order.borrow(), ["parent", "token"]);

        order.borrow_mut().clear();
        assert_eq!(
            spawn_for_donor(true, || record("parent", SessionWaitOutcome::NotLaunched), || record("token", SessionWaitOutcome::NotLaunched)),
            SessionWaitOutcome::NotLaunched
        );
        assert_eq!(*order.borrow(), ["parent", "token"]);

        order.borrow_mut().clear();
        assert_eq!(
            spawn_for_donor(false, || record("parent", SessionWaitOutcome::Exited), || record("token", SessionWaitOutcome::Exited)),
            SessionWaitOutcome::Exited
        );
        assert_eq!(*order.borrow(), ["token"]);

        order.borrow_mut().clear();
        assert_eq!(
            spawn_for_donor(false, || record("parent", SessionWaitOutcome::Exited), || record("token", SessionWaitOutcome::NotLaunched)),
            SessionWaitOutcome::Exited
        );
        assert_eq!(*order.borrow(), ["token", "parent"]);

        order.borrow_mut().clear();
        assert_eq!(
            spawn_for_donor(false, || record("parent", SessionWaitOutcome::NotLaunched), || record("token", SessionWaitOutcome::NotLaunched)),
            SessionWaitOutcome::NotLaunched
        );
        assert_eq!(*order.borrow(), ["token", "parent"]);
    }

    #[test]
    fn timeout_stops_donor_and_branch_retries_without_duplicate_launch() {
        assert_eq!(super::decode_wait_outcome(0), SessionWaitOutcome::Exited);
        assert_eq!(super::decode_wait_outcome(0x102), SessionWaitOutcome::TimedOut);
        assert_eq!(super::decode_wait_outcome(u32::MAX), SessionWaitOutcome::TimedOut);

        let calls = RefCell::new(Vec::new());
        let out = spawn_for_donor(
            false,
            || { calls.borrow_mut().push("parent"); SessionWaitOutcome::Exited },
            || { calls.borrow_mut().push("token"); SessionWaitOutcome::TimedOut },
        );
        assert_eq!(out, SessionWaitOutcome::TimedOut);
        assert_eq!(*calls.borrow(), ["token"]);

        let donors = RefCell::new(Vec::new());
        let res = super::try_wait_donors([1u32, 2, 3], |pid| {
            donors.borrow_mut().push(pid);
            match pid {
                1 => SessionWaitOutcome::NotLaunched,
                2 => SessionWaitOutcome::TimedOut,
                _ => SessionWaitOutcome::Exited,
            }
        });
        assert_eq!(res, SessionWaitOutcome::TimedOut);
        assert_eq!(*donors.borrow(), [1, 2]);

        let donors_ok = RefCell::new(Vec::new());
        let res_ok = super::try_wait_donors([10u32, 20], |pid| {
            donors_ok.borrow_mut().push(pid);
            if pid == 10 { SessionWaitOutcome::NotLaunched } else { SessionWaitOutcome::Exited }
        });
        assert_eq!(res_ok, SessionWaitOutcome::Exited);
        assert_eq!(*donors_ok.borrow(), [10, 20]);
    }
}
