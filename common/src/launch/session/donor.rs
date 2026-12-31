//! Which session donor token a program started from an elevated caller may use (see `session`).
use super::token_elevation;
use windows_sys::Win32::Foundation::CloseHandle;

/// Elevations of the session's donor processes, in order: `None` when the process or token could not be queried.
pub(in crate::launch) fn donor_elevations(donors: &[u32]) -> Vec<Option<bool>> {
    use windows_sys::Win32::{
        Security::TOKEN_QUERY,
        System::Threading::{OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    donors.iter().map(|&pid| unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let mut tok = std::ptr::null_mut();
        let got = OpenProcessToken(p, TOKEN_QUERY, &mut tok) != 0;
        CloseHandle(p);
        if !got {
            return None;
        }
        let e = token_elevation(tok);
        CloseHandle(tok);
        e
    }).collect()
}

/// Which donor token elevation `as_session_user` may start a program with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::launch) enum DonorToken {
    /// A non-elevated session donor: what the desktop gives a split-token administrator.
    Unelevated,
    /// An elevated session donor: only when the session has no non-elevated donor at all and the caller is elevated
    /// itself (UAC off, or the built-in Administrator with Admin Approval Mode off, where Explorer is elevated too).
    Elevated,
    /// No donor token may be used.
    None,
}

/// Whether an elevated session donor carries the rights the desktop itself gives: the caller is elevated and every
/// session donor is elevated — UAC off (`EnableLUA = 0`), or an administrator account that is never filtered (the
/// built-in Administrator with Admin Approval Mode off), where Explorer runs programs elevated too. A non-elevated
/// donor, or an unknown elevation, forbids it; an unelevated caller never gets admin rights this way.
pub(in crate::launch) fn elevated_donor_allowed(caller_elevated: bool, donor_elevations: &[Option<bool>]) -> bool {
    caller_elevated && !donor_elevations.is_empty() && donor_elevations.iter().all(|e| *e == Some(true))
}

/// The donor token elevation to use, from the session donors' elevations in order. A non-elevated donor is used
/// whenever one exists; an elevated donor only when none exists and [`elevated_donor_allowed`] holds (never as a
/// fallback after a non-elevated donor could not start the program). Unknown donors fail closed.
pub(in crate::launch) fn donor_token_choice(donor_elevations: &[Option<bool>], caller_elevated: bool) -> DonorToken {
    if donor_elevations.contains(&Some(false)) {
        DonorToken::Unelevated
    } else if elevated_donor_allowed(caller_elevated, donor_elevations) {
        DonorToken::Elevated
    } else {
        DonorToken::None
    }
}

#[cfg(test)]
mod tests {
    use super::{donor_token_choice, elevated_donor_allowed, DonorToken};

    #[test]
    fn an_unfiltered_administrator_keeps_the_elevated_session_token() {
        // UAC off, or the built-in Administrator with Admin Approval Mode off: sihost.exe and Explorer are elevated
        // too, so there is no non-elevated token to borrow. The caller keeps the admin rights that Explorer gives it;
        // `runas /trustlevel` would strip them. An unelevated caller is never handed an elevated token.
        let all_elevated = [Some(true), Some(true)];
        assert!(elevated_donor_allowed(true, &all_elevated));
        assert_eq!(donor_token_choice(&all_elevated, true), DonorToken::Elevated);
        assert!(!elevated_donor_allowed(false, &all_elevated));
        assert_eq!(donor_token_choice(&all_elevated, false), DonorToken::None);
    }

    #[test]
    fn an_elevated_donor_never_falls_back_for_a_non_elevated_one() {
        // A normal UAC-enabled session with an elevated explorer.exe next to the medium sihost.exe. Even when the
        // medium donor cannot start the program (spawn fails), the elevated donor is not tried: only Unelevated is
        // chosen, so the app never silently gets admin rights.
        let mixed = [Some(false), Some(true)];
        assert!(!elevated_donor_allowed(true, &mixed));
        assert_eq!(donor_token_choice(&mixed, true), DonorToken::Unelevated);
        assert_eq!(donor_token_choice(&mixed, false), DonorToken::Unelevated);
        assert_eq!(donor_token_choice(&[Some(true), Some(false)], true), DonorToken::Unelevated);
        assert_eq!(donor_token_choice(&[Some(false)], true), DonorToken::Unelevated);
    }

    #[test]
    fn unknown_donor_elevation_fails_closed() {
        assert!(!elevated_donor_allowed(true, &[None]));
        assert!(!elevated_donor_allowed(true, &[Some(true), None]));
        assert!(!elevated_donor_allowed(true, &[]));
        assert_eq!(donor_token_choice(&[None], true), DonorToken::None);
        assert_eq!(donor_token_choice(&[Some(true), None], true), DonorToken::None);
        assert_eq!(donor_token_choice(&[], true), DonorToken::None);
        assert_eq!(donor_token_choice(&[Some(false), None], true), DonorToken::Unelevated);
    }
}
