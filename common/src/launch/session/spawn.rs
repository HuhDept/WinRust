//! Process creation under a session donor token, donor parent, or confirmed unsplit-elevated token.
use super::{
    CreateEnvironmentBlock, DestroyEnvironmentBlock, DonorToken, SessionLaunchOutcome, SessionWaitOutcome, cwd_wide,
    decode_wait_outcome, donor_elevations, donor_token_choice, enable_privilege, identity::current_session_policy,
    linked, session_donors, token_elevation, token_profile_dir, try_wait_donors,
};
use std::path::Path;
use windows_sys::Win32::Foundation::CloseHandle;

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

pub(super) fn launch_outcome(wait: SessionWaitOutcome, choice: DonorToken) -> SessionLaunchOutcome {
    if wait != SessionWaitOutcome::NotLaunched {
        SessionLaunchOutcome::Started
    } else if choice == DonorToken::Elevated {
        SessionLaunchOutcome::FailedNoFallback
    } else {
        SessionLaunchOutcome::FailedTryBasic
    }
}

/// Pure launch-path dispatch enforcing both security invariants and no-duplicate-on-timeout semantics:
/// - `Elevated`: tries elevated donors, falling back to direct current-user launch only on `NotLaunched`;
///   NEVER calls linked-session fallback and NEVER requests `runas /trustlevel:0x20000` (`FailedNoFallback`).
/// - `Unelevated`: tries non-elevated donors, falling back to linked-session donors only on `NotLaunched`;
///   NEVER touches elevated/current-user paths.
/// - `None`: tries linked-session donors only; NEVER touches elevated/current-user paths.
fn dispatch_session_wait(
    choice: DonorToken,
    via_elevated_donor: impl FnOnce() -> SessionWaitOutcome,
    via_current_user: impl FnOnce() -> SessionWaitOutcome,
    via_unelevated_donor: impl FnOnce() -> SessionWaitOutcome,
    via_linked: impl FnOnce() -> SessionWaitOutcome,
) -> SessionWaitOutcome {
    fn or_then(first: SessionWaitOutcome, next: impl FnOnce() -> SessionWaitOutcome) -> SessionWaitOutcome {
        if first != SessionWaitOutcome::NotLaunched { first } else { next() }
    }
    match choice {
        DonorToken::Elevated => or_then(via_elevated_donor(), via_current_user),
        DonorToken::Unelevated => or_then(via_unelevated_donor(), via_linked),
        DonorToken::None => via_linked(),
    }
}

fn run_session_launch(cmdline: &str, cwd: Option<&Path>, wait_ms: Option<u32>) -> (SessionWaitOutcome, DonorToken) {
    static PRIVS: std::sync::Once = std::sync::Once::new();
    PRIVS.call_once(|| {
        enable_privilege("SeAssignPrimaryTokenPrivilege");
        enable_privilege("SeIncreaseQuotaPrivilege");
        enable_privilege("SeImpersonatePrivilege");
    });
    let caller_elevated = crate::launch::elevated();
    let leave = crate::launch::job::closed();
    let donor_pids = session_donors();
    let elevations = donor_elevations(&donor_pids);
    let choice = donor_token_choice(&current_session_policy(caller_elevated, &elevations));
    let explicit_dir = cwd_wide(cwd);
    let wait = dispatch_session_wait(
        choice,
        || try_wait_donors(donor_pids.iter().zip(&elevations), |(&pid, &elevation)| {
            if elevation == Some(true) {
                unsafe { try_donor(pid, cmdline, cwd, explicit_dir.as_deref(), leave, wait_ms, true, None) }
            } else {
                SessionWaitOutcome::NotLaunched
            }
        }),
        || unsafe { spawn_current_user(cmdline, explicit_dir.as_deref(), wait_ms) },
        || try_wait_donors(donor_pids.iter().zip(&elevations), |(&pid, &elevation)| {
            if elevation == Some(false) {
                unsafe { try_donor(pid, cmdline, cwd, explicit_dir.as_deref(), leave, wait_ms, false, None) }
            } else {
                SessionWaitOutcome::NotLaunched
            }
        }),
        || unsafe { try_linked_donors(caller_elevated, choice, cmdline, cwd, explicit_dir.as_deref(), leave, wait_ms) },
    );
    (wait, choice)
}

/// Starts `cmdline` as the session user and, when `wait_ms` is `Some(ms)`, waits up to `ms` milliseconds
/// for the launched child to exit, distinguishing `Exited`, `TimedOut`, and `NotLaunched`.
pub(in crate::launch) fn as_session_user_wait_outcome(cmdline: &str, cwd: Option<&Path>, wait_ms: Option<u32>) -> SessionWaitOutcome {
    run_session_launch(cmdline, cwd, wait_ms).0
}

/// Starts `cmdline` with the session's token, returning a [`SessionLaunchOutcome`] so callers know whether
/// `runas /trustlevel:0x20000` fallback is permitted (split UAC) or forbidden (unsplit elevated desktop).
pub(in crate::launch) fn as_session_user_result(cmdline: &str, cwd: Option<&Path>, wait_ms: Option<u32>) -> SessionLaunchOutcome {
    let (wait, choice) = run_session_launch(cmdline, cwd, wait_ms);
    launch_outcome(wait, choice)
}

unsafe fn try_linked_donors(
    caller_elevated: bool,
    choice: DonorToken,
    cmdline: &str,
    cwd: Option<&Path>,
    explicit_dir: Option<&[u16]>,
    leave: bool,
    wait_ms: Option<u32>,
) -> SessionWaitOutcome {
    if !linked::linked_token_fallback_allowed(caller_elevated, choice) {
        return SessionWaitOutcome::NotLaunched;
    }
    let Some((auth_id, fallback_pids)) = linked::linked_session_donors() else {
        return SessionWaitOutcome::NotLaunched;
    };
    try_wait_donors(fallback_pids, |pid| unsafe {
        try_donor(pid, cmdline, cwd, explicit_dir, leave, wait_ms, false, Some(auth_id))
    })
}

#[allow(clippy::too_many_arguments)]
unsafe fn try_donor(
    pid: u32,
    cmdline: &str,
    cwd: Option<&Path>,
    explicit_dir: Option<&[u16]>,
    leave: bool,
    wait_ms: Option<u32>,
    want_elevated: bool,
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
                let clean = !want_elevated && OpenProcessToken(p, TOKEN_QUERY, &mut qtok) != 0 && {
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
            let outcome = crate::launch::job::start_under_parent_wait(pid, cmdline, true, cwd, want_elevated, leave, wait_ms);
            CloseHandle(p);
            return outcome;
        }
        let valid = match expected_auth_id {
            Some(auth_id) => !want_elevated && linked::is_clean_medium_session_token(tok, auth_id),
            None => token_elevation(tok) == Some(want_elevated),
        };
        if !valid {
            CloseHandle(tok);
            CloseHandle(p);
            return SessionWaitOutcome::NotLaunched;
        }
        let outcome = spawn_for_donor(
            leave,
            || crate::launch::job::start_under_parent_wait(pid, cmdline, true, cwd, want_elevated, leave, wait_ms),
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

/// Spawns `cmdline` directly with the caller's own unsplit elevated token and a fresh user environment block.
/// Only called after [`donor_token_choice`] has confirmed [`DonorToken::Elevated`] (`EnableLUA = 0` or
/// unfiltered built-in Administrator) and donor-based launches were unavailable or failed.
unsafe fn spawn_current_user(cmdline: &str, explicit_dir: Option<&[u16]>, wait_ms: Option<u32>) -> SessionWaitOutcome {
    use windows_sys::Win32::{
        Foundation::HANDLE,
        Security::{TOKEN_DUPLICATE, TOKEN_QUERY},
        System::Threading::{
            CREATE_NEW_CONSOLE, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, GetCurrentProcess, OpenProcessToken,
            PROCESS_INFORMATION, STARTUPINFOW, WaitForSingleObject,
        },
    };
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        let mut env: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut has_env = false;
        let mut profile_dir = None;
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut tok) != 0 && !tok.is_null() {
            has_env = CreateEnvironmentBlock(&mut env, tok, 0) != 0 && !env.is_null();
            if explicit_dir.is_none() {
                profile_dir = token_profile_dir(tok);
            }
            CloseHandle(tok);
        }
        let env_ptr = if has_env { env } else { std::ptr::null_mut() };
        let dir_ptr = explicit_dir.or(profile_dir.as_deref()).map_or(std::ptr::null(), |d| d.as_ptr());
        let flags = CREATE_NEW_CONSOLE | if has_env { CREATE_UNICODE_ENVIRONMENT } else { 0 };
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let mut cmd: Vec<u16> = cmdline.encode_utf16().chain([0]).collect();
        let ok = CreateProcessW(std::ptr::null(), cmd.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, flags, env_ptr, dir_ptr, &si, &mut pi) != 0;
        if has_env {
            DestroyEnvironmentBlock(env);
        }
        if ok {
            let outcome = wait_ms.map_or(SessionWaitOutcome::Exited, |ms| decode_wait_outcome(WaitForSingleObject(pi.hProcess, ms)));
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
            outcome
        } else {
            SessionWaitOutcome::NotLaunched
        }
    }
}

/// Starts `cmdline` suspended with `prim`, copies `donor`'s process/thread/token access rules (#3373, #3966),
/// and resumes the primary thread.
pub(in crate::launch) unsafe fn spawn_with_token(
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
        let has_env = CreateEnvironmentBlock(&mut env, prim, 0) != 0 && !env.is_null();
        let env_ptr = if has_env { env } else { std::ptr::null_mut() };
        let profile_dir = explicit_dir.is_none().then(|| token_profile_dir(prim)).flatten();
        let dir_ptr = explicit_dir.or(profile_dir.as_deref()).map_or(std::ptr::null(), |d| d.as_ptr());
        let flags = CREATE_SUSPENDED | if has_env { CREATE_UNICODE_ENVIRONMENT } else { 0 };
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
            crate::launch::job::share_access(donor, &pi);
            ResumeThread(pi.hThread);
        }
        ok.then_some(pi)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DonorToken, SessionLaunchOutcome, SessionWaitOutcome, decode_wait_outcome, dispatch_session_wait,
        launch_outcome, spawn_current_user, spawn_for_donor, try_wait_donors,
    };
    use std::cell::RefCell;

    #[test]
    fn spawn_for_donor_orders_parent_and_token_paths_by_job_state() {
        let order = RefCell::new(Vec::new());
        let record = |name: &'static str, out: SessionWaitOutcome| {
            order.borrow_mut().push(name);
            out
        };

        assert_eq!(
            spawn_for_donor(true, || record("parent", SessionWaitOutcome::Exited), || record("token", SessionWaitOutcome::Exited)),
            SessionWaitOutcome::Exited,
        );
        assert_eq!(*order.borrow(), ["parent"]);

        order.borrow_mut().clear();
        assert_eq!(
            spawn_for_donor(true, || record("parent", SessionWaitOutcome::NotLaunched), || record("token", SessionWaitOutcome::Exited)),
            SessionWaitOutcome::Exited,
        );
        assert_eq!(*order.borrow(), ["parent", "token"]);

        order.borrow_mut().clear();
        assert_eq!(
            spawn_for_donor(true, || record("parent", SessionWaitOutcome::NotLaunched), || record("token", SessionWaitOutcome::NotLaunched)),
            SessionWaitOutcome::NotLaunched,
        );
        assert_eq!(*order.borrow(), ["parent", "token"]);

        order.borrow_mut().clear();
        assert_eq!(
            spawn_for_donor(false, || record("parent", SessionWaitOutcome::Exited), || record("token", SessionWaitOutcome::Exited)),
            SessionWaitOutcome::Exited,
        );
        assert_eq!(*order.borrow(), ["token"]);

        order.borrow_mut().clear();
        assert_eq!(
            spawn_for_donor(false, || record("parent", SessionWaitOutcome::Exited), || record("token", SessionWaitOutcome::NotLaunched)),
            SessionWaitOutcome::Exited,
        );
        assert_eq!(*order.borrow(), ["token", "parent"]);

        order.borrow_mut().clear();
        assert_eq!(
            spawn_for_donor(false, || record("parent", SessionWaitOutcome::NotLaunched), || record("token", SessionWaitOutcome::NotLaunched)),
            SessionWaitOutcome::NotLaunched,
        );
        assert_eq!(*order.borrow(), ["token", "parent"]);
    }

    #[test]
    fn timeout_stops_donor_and_branch_retries_without_duplicate_launch() {
        assert_eq!(decode_wait_outcome(0), SessionWaitOutcome::Exited);
        assert_eq!(decode_wait_outcome(0x102), SessionWaitOutcome::TimedOut);
        assert_eq!(decode_wait_outcome(u32::MAX), SessionWaitOutcome::TimedOut);

        let calls = RefCell::new(Vec::new());
        let out = spawn_for_donor(
            false,
            || { calls.borrow_mut().push("parent"); SessionWaitOutcome::Exited },
            || { calls.borrow_mut().push("token"); SessionWaitOutcome::TimedOut },
        );
        assert_eq!(out, SessionWaitOutcome::TimedOut);
        assert_eq!(*calls.borrow(), ["token"]);

        let donors = RefCell::new(Vec::new());
        let res = try_wait_donors([1u32, 2, 3], |pid| {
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
        let res_ok = try_wait_donors([10u32, 20], |pid| {
            donors_ok.borrow_mut().push(pid);
            if pid == 10 { SessionWaitOutcome::NotLaunched } else { SessionWaitOutcome::Exited }
        });
        assert_eq!(res_ok, SessionWaitOutcome::Exited);
        assert_eq!(*donors_ok.borrow(), [10, 20]);
    }

    #[test]
    fn dispatch_enforces_unsplit_elevated_split_uac_and_timeout_invariants() {
        // Unsplit elevated desktop: tries elevated donors, then direct current-user launch; never calls
        // unelevated/linked paths, and returns FailedNoFallback if both fail (never runas /trustlevel).
        let trace = RefCell::new(Vec::new());
        let mark = |tag: &'static str, out: SessionWaitOutcome| {
            trace.borrow_mut().push(tag);
            out
        };
        let wait = dispatch_session_wait(
            DonorToken::Elevated,
            || mark("elev_donor", SessionWaitOutcome::NotLaunched),
            || mark("current_user", SessionWaitOutcome::Exited),
            || panic!("unelevated donor must not run in Elevated mode"),
            || panic!("linked fallback must not run in Elevated mode"),
        );
        assert_eq!(wait, SessionWaitOutcome::Exited);
        assert_eq!(launch_outcome(wait, DonorToken::Elevated), SessionLaunchOutcome::Started);
        assert_eq!(*trace.borrow(), ["elev_donor", "current_user"]);

        // Timeout on an elevated donor MUST stop without launching a duplicate via current_user.
        trace.borrow_mut().clear();
        let wait = dispatch_session_wait(
            DonorToken::Elevated,
            || mark("elev_donor", SessionWaitOutcome::TimedOut),
            || panic!("current_user must not launch a duplicate after donor timeout"),
            || panic!("unelevated donor must not run in Elevated mode"),
            || panic!("linked fallback must not run in Elevated mode"),
        );
        assert_eq!(wait, SessionWaitOutcome::TimedOut);
        assert_eq!(launch_outcome(wait, DonorToken::Elevated), SessionLaunchOutcome::Started);
        assert_eq!(*trace.borrow(), ["elev_donor"]);

        trace.borrow_mut().clear();
        let wait = dispatch_session_wait(
            DonorToken::Elevated,
            || mark("elev_donor", SessionWaitOutcome::NotLaunched),
            || mark("current_user", SessionWaitOutcome::NotLaunched),
            || panic!("unelevated donor must not run in Elevated mode"),
            || panic!("linked fallback must not run in Elevated mode"),
        );
        assert_eq!(wait, SessionWaitOutcome::NotLaunched);
        assert_eq!(launch_outcome(wait, DonorToken::Elevated), SessionLaunchOutcome::FailedNoFallback);
        assert_eq!(*trace.borrow(), ["elev_donor", "current_user"]);

        // Split UAC (Unelevated): tries primary unelevated donors, then linked fallback; NEVER touches elevated paths.
        trace.borrow_mut().clear();
        let wait = dispatch_session_wait(
            DonorToken::Unelevated,
            || panic!("elevated donor must never run in Unelevated mode"),
            || panic!("current-user launch must never run in Unelevated mode"),
            || mark("unelev_donor", SessionWaitOutcome::NotLaunched),
            || mark("linked", SessionWaitOutcome::Exited),
        );
        assert_eq!(wait, SessionWaitOutcome::Exited);
        assert_eq!(launch_outcome(wait, DonorToken::Unelevated), SessionLaunchOutcome::Started);
        assert_eq!(*trace.borrow(), ["unelev_donor", "linked"]);

        // Timeout on an unelevated donor MUST stop without launching a duplicate via linked fallback.
        trace.borrow_mut().clear();
        let wait = dispatch_session_wait(
            DonorToken::Unelevated,
            || panic!("elevated donor must never run in Unelevated mode"),
            || panic!("current-user launch must never run in Unelevated mode"),
            || mark("unelev_donor", SessionWaitOutcome::TimedOut),
            || panic!("linked fallback must not launch a duplicate after donor timeout"),
        );
        assert_eq!(wait, SessionWaitOutcome::TimedOut);
        assert_eq!(launch_outcome(wait, DonorToken::Unelevated), SessionLaunchOutcome::Started);
        assert_eq!(*trace.borrow(), ["unelev_donor"]);

        // Split UAC with no primary donor (None): tries linked fallback only; NEVER touches elevated paths.
        trace.borrow_mut().clear();
        let wait = dispatch_session_wait(
            DonorToken::None,
            || panic!("elevated donor must never run in None mode"),
            || panic!("current-user launch must never run in None mode"),
            || panic!("primary unelevated donor must not run in None mode"),
            || mark("linked", SessionWaitOutcome::NotLaunched),
        );
        assert_eq!(wait, SessionWaitOutcome::NotLaunched);
        assert_eq!(launch_outcome(wait, DonorToken::None), SessionLaunchOutcome::FailedTryBasic);
        assert_eq!(*trace.borrow(), ["linked"]);
    }

    #[test]
    fn elevated_desktop_failures_never_request_runas_basic_fallback() {
        for ok in [SessionWaitOutcome::Exited, SessionWaitOutcome::TimedOut] {
            assert_eq!(launch_outcome(ok, DonorToken::Elevated), SessionLaunchOutcome::Started);
            assert_eq!(launch_outcome(ok, DonorToken::Unelevated), SessionLaunchOutcome::Started);
            assert_eq!(launch_outcome(ok, DonorToken::None), SessionLaunchOutcome::Started);
        }
        assert_eq!(launch_outcome(SessionWaitOutcome::NotLaunched, DonorToken::Elevated), SessionLaunchOutcome::FailedNoFallback);
        assert_eq!(launch_outcome(SessionWaitOutcome::NotLaunched, DonorToken::Unelevated), SessionLaunchOutcome::FailedTryBasic);
        assert_eq!(launch_outcome(SessionWaitOutcome::NotLaunched, DonorToken::None), SessionLaunchOutcome::FailedTryBasic);
    }

    #[test]
    fn spawn_current_user_starts_real_program_and_reports_missing_exe() {
        let rundll = crate::launch::system_program("rundll32.exe");
        assert_eq!(unsafe { spawn_current_user(&format!("\"{rundll}\""), None, Some(5_000)) }, SessionWaitOutcome::Exited);
        assert_eq!(unsafe { spawn_current_user(r#""C:\winrust-nonexistent-exe-4010.exe""#, None, Some(100)) }, SessionWaitOutcome::NotLaunched);
    }
}
