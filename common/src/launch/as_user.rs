//! Work in the signed-in user's own folders, done with that user's rights.
use super::session::{
    is_clean_medium_session_token, linked_session_donors, session_donors, token_elevation, token_profile_dir,
    unsplit_elevated_desktop,
};
use std::{path::PathBuf, sync::OnceLock};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Security::{ImpersonateLoggedOnUser, RevertToSelf, TOKEN_DUPLICATE, TOKEN_QUERY},
    System::{
        RemoteDesktop::{WTSGetActiveConsoleSessionId, WTSQueryUserToken},
        Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION},
    },
};

struct Token(HANDLE);

// SAFETY: a handle is the process's, any thread may use it
unsafe impl Send for Token {}
unsafe impl Sync for Token {}

impl Drop for Token {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// Selects a user token according to the fail-closed impersonation policy:
/// 1. First confirmed non-elevated (`Some(false)`) primary donor.
/// 2. If none and `caller_elevated`, a clean linked non-elevated donor under split-token UAC.
/// 3. Otherwise, only when `unsplit_elevated()` holds, the first confirmed elevated (`Some(true)`) primary donor
///    (unknown-elevation `None` donors are never stored or returned).
/// 4. Otherwise `wts_console_token()` (for Session 0 `SYSTEM` tasks with `SeTcbPrivilege`).
/// 5. Finally, only when `unsplit_elevated()` holds, `current_process_token()`.
fn select_user_token<T>(
    primary_donors: impl IntoIterator<Item = (T, Option<bool>)>,
    caller_elevated: bool,
    linked_donor: impl FnOnce() -> Option<T>,
    mut unsplit_elevated: impl FnMut() -> bool,
    wts_console_token: impl FnOnce() -> Option<T>,
    current_process_token: impl FnOnce() -> Option<T>,
) -> Option<T> {
    let mut elevated = None;
    for (tok, elev) in primary_donors {
        match elev {
            Some(false) => return Some(tok),
            Some(true) => {
                if elevated.is_none() {
                    elevated = Some(tok);
                }
            }
            None => {}
        }
    }
    if caller_elevated
        && let Some(tok) = linked_donor()
    {
        return Some(tok);
    }
    let mut unsplit_cache = None;
    let mut is_unsplit = || *unsplit_cache.get_or_insert_with(&mut unsplit_elevated);
    if elevated.is_some() && is_unsplit() {
        return elevated;
    }
    wts_console_token().or_else(|| is_unsplit().then(current_process_token).flatten())
}

/// The desktop's token of this session, one that is not elevated first. Under split-token UAC, an elevated
/// primary donor is never impersonated; linked non-elevated donors are tried before failing closed. The update
/// task (`SYSTEM`) has no desktop: there it uses the active console session user via `WTSQueryUserToken`.
fn user_token() -> Option<Token> {
    let open = |pid| unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let mut tok = std::ptr::null_mut();
        let got = OpenProcessToken(p, TOKEN_DUPLICATE | TOKEN_QUERY, &mut tok) != 0;
        CloseHandle(p);
        got.then_some(Token(tok))
    };
    let primary_donors = session_donors().into_iter().filter_map(open).map(|tok| {
        let elev = token_elevation(tok.0);
        (tok, elev)
    });
    select_user_token(
        primary_donors,
        super::elevated(),
        || {
            let (auth_id, pids) = linked_session_donors()?;
            pids.into_iter().filter_map(open).find(|tok| is_clean_medium_session_token(tok.0, auth_id))
        },
        unsplit_elevated_desktop,
        || unsafe {
            let mut tok = std::ptr::null_mut();
            (WTSQueryUserToken(WTSGetActiveConsoleSessionId(), &mut tok) != 0).then_some(Token(tok))
        },
        || unsafe {
            let mut tok = std::ptr::null_mut();
            (OpenProcessToken(GetCurrentProcess(), TOKEN_DUPLICATE | TOKEN_QUERY, &mut tok) != 0).then_some(Token(tok))
        },
    )
}

/// The profile folder of the user `as_user` works for. None: nobody is signed in.
pub fn user_profile() -> Option<PathBuf> {
    let dir = token_profile_dir(user_token()?.0)?;
    Some(PathBuf::from(String::from_utf16_lossy(&dir[..dir.len() - 1])))
}

/// Runs `f` on this thread with the rights of the signed-in user, for files in their profile. They can put a junction there that
/// leads to a system folder: done with the installer's rights, the write or the delete would go through it. `f` starts no
/// threads (they would have the full rights again). None: nobody is signed in, `f` was not run.
pub fn as_user<T>(f: impl FnOnce() -> T) -> Option<T> {
    with_token(&user_token()?, f)
}

fn with_token<T>(tok: &Token, f: impl FnOnce() -> T) -> Option<T> {
    struct Back;
    impl Drop for Back {
        fn drop(&mut self) {
            if unsafe { RevertToSelf() } == 0 {
                std::process::abort(); // Windows' advice: do not go on under the wrong account
            }
        }
    }
    if unsafe { ImpersonateLoggedOnUser(tok.0) } == 0 {
        return None;
    }
    let _back = Back;
    Some(f())
}

/// `as_user` for a program that may also run with normal rights: those are the user's already. None: elevated and nobody is
/// signed in, `f` was not run. Files only, no COM in `f`: under the user's token COM may take a class from their HKCU, and
/// that DLL would be loaded into the elevated process.
pub fn with_user_rights<T>(f: impl FnOnce() -> T) -> Option<T> {
    if super::elevated() { with_kept_token(f) } else { Some(f()) }
}

/// Looking for the token takes milliseconds, and the bar may write a hundred files in a row: a normal one is kept for good
/// (the program ends with the session). An elevated one is not: the real desktop may still be starting.
fn with_kept_token<T>(f: impl FnOnce() -> T) -> Option<T> {
    static KEPT: OnceLock<Token> = OnceLock::new();
    if let Some(tok) = KEPT.get() {
        return with_token(tok, f);
    }
    let tok = user_token()?;
    if token_elevation(tok.0) == Some(false) { with_token(KEPT.get_or_init(|| tok), f) } else { with_token(&tok, f) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, OpenThreadToken};

    fn impersonating() -> bool {
        let mut tok = std::ptr::null_mut();
        let yes = unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &mut tok) } != 0;
        if yes {
            unsafe { CloseHandle(tok) };
        }
        yes
    }

    #[test]
    fn an_elevated_program_drops_its_rights_and_a_normal_one_just_runs() {
        let elevated = super::super::elevated();
        match with_user_rights(impersonating) {
            Some(borrowed) => assert_eq!(borrowed, elevated),
            None => assert!(elevated, "only an elevated program without a desktop may refuse"),
        }
        assert!(!impersonating());
    }

    #[test]
    fn the_users_rights_last_only_for_the_call() {
        // a build server may have no desktop: then nothing runs
        if let Some(profile) = user_profile() {
            assert!(profile.is_dir());
            assert_eq!(as_user(|| (impersonating(), profile.read_dir().is_ok())), Some((true, true)));
        }
        assert!(!impersonating());
        for _ in 0..2 {
            assert_ne!(with_kept_token(impersonating), Some(false), "the kept token works again");
            assert!(!impersonating());
        }
        let _ = std::panic::catch_unwind(|| as_user(|| panic!("in the middle")));
        assert!(!impersonating(), "after a panic too");
    }

    #[test]
    fn select_user_token_prefers_unelevated_donor_and_blocks_elevated_impersonation_under_split_uac() {
        // Primary non-elevated donor wins immediately even after an elevated or unknown donor.
        assert_eq!(
            select_user_token(
                [("elev_explorer", Some(true)), ("unknown", None), ("sihost", Some(false))],
                true,
                || panic!("linked donor not needed when primary non-elevated donor exists"),
                || panic!("unsplit check not needed when primary non-elevated donor exists"),
                || panic!("WTS not needed when primary non-elevated donor exists"),
                || panic!("current process token not needed"),
            ),
            Some("sihost"),
        );

        // EnableLUA = 1 with unreadable sihost + elevated explorer: uses linked non-elevated donor instead of elevated explorer.
        assert_eq!(
            select_user_token(
                [("elev_explorer", Some(true))],
                true,
                || Some("linked_taskhostw"),
                || false,
                || None,
                || Some("self_elevated"),
            ),
            Some("linked_taskhostw"),
        );

        // EnableLUA = 1 with elevated explorer and NO linked donor: MUST fail closed (never impersonate elevated donor or self).
        assert_eq!(
            select_user_token(
                [("elev_explorer", Some(true)), ("unknown_donor", None)],
                true,
                || None,
                || false,
                || None,
                || panic!("current process token must not be opened when unsplit_elevated is false"),
            ),
            None,
        );

        // Unknown-elevation donor (None) is NEVER treated as an elevated donor even on an unsplit elevated desktop.
        assert_eq!(
            select_user_token(
                [("unknown_donor", None)],
                true,
                || None,
                || true,
                || None,
                || Some("self_unsplit"),
            ),
            Some("self_unsplit"),
        );

        // Unsplit elevated desktop (EnableLUA = 0 / unfiltered built-in Admin) allows confirmed elevated donor or self.
        assert_eq!(
            select_user_token(
                [("unknown_donor", None), ("elev_sihost", Some(true))],
                true,
                || None,
                || true,
                || None,
                || Some("self_unsplit"),
            ),
            Some("elev_sihost"),
        );
        assert_eq!(
            select_user_token::<&str>([], true, || None, || true, || None, || Some("self_unsplit")),
            Some("self_unsplit"),
        );

        // Session 0 SYSTEM (unsplit_elevated = false): uses WTS console token, never self or elevated donor.
        assert_eq!(
            select_user_token(
                [("elev_donor", Some(true))],
                true,
                || None,
                || false,
                || Some("wts_console"),
                || panic!("SYSTEM must not fall back to current process token"),
            ),
            Some("wts_console"),
        );

        // Unelevated caller never queries linked donors (an unelevated split token's linked token is elevated).
        assert_eq!(
            select_user_token::<&str>(
                [],
                false,
                || panic!("unelevated caller must not query linked donors"),
                || false,
                || None,
                || None,
            ),
            None,
        );
    }
}
