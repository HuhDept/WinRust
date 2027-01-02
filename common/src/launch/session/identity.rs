//! Current-process token identity, interactive session user matching, and UAC policy queries.
use super::donor::{CallerTokenKind, SessionPolicy, classify_caller_token, is_builtin_admin_sid_parts, same_session_account};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Security::{
        GetSidIdentifierAuthority, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, LookupAccountSidW,
        SID_NAME_USE, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TOKEN_USER, TokenElevationType, TokenUser,
    },
    System::{
        RemoteDesktop::{WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_INFO_CLASS, WTSDomainName, WTSFreeMemory, WTSQuerySessionInformationW, WTSUserName},
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

const SYSTEM_POLICIES_KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System";

/// Raw `EnableLUA` DWORD from `HKLM\...\Policies\System` (`Some(0)` = UAC disabled).
pub(in crate::launch) fn enable_lua() -> Option<u32> {
    crate::reg::get_dword(SYSTEM_POLICIES_KEY, "EnableLUA")
}

/// Raw `FilterAdministratorToken` DWORD from `HKLM\...\Policies\System` (`Some(1)` = built-in Admin filtered).
pub(in crate::launch) fn filter_admin_token() -> Option<u32> {
    crate::reg::get_dword(SYSTEM_POLICIES_KEY, "FilterAdministratorToken")
}

/// Opens the current process token with `TOKEN_QUERY` and runs `f`.
fn with_current_token<T>(f: impl FnOnce(HANDLE) -> T) -> Option<T> {
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 || tok.is_null() {
            return None;
        }
        let result = f(tok);
        CloseHandle(tok);
        Some(result)
    }
}

/// Queries `TokenElevationType` of `tok`.
fn token_elevation_type(tok: HANDLE) -> Option<TOKEN_ELEVATION_TYPE> {
    let mut kind: TOKEN_ELEVATION_TYPE = 0;
    let mut len = 0u32;
    let ok = unsafe {
        GetTokenInformation(tok, TokenElevationType, (&mut kind as *mut TOKEN_ELEVATION_TYPE).cast(), size_of::<TOKEN_ELEVATION_TYPE>() as u32, &mut len)
    };
    (ok != 0).then_some(kind)
}

/// Reads the `TokenUser` buffer of `tok` (aligned for `TOKEN_USER` and trailing SID bytes).
fn token_user_buf(tok: HANDLE) -> Option<Vec<usize>> {
    unsafe {
        let mut len = 0u32;
        GetTokenInformation(tok, TokenUser, std::ptr::null_mut(), 0, &mut len);
        if (len as usize) < size_of::<TOKEN_USER>() {
            return None;
        }
        let mut buf = vec![0usize; (len as usize).div_ceil(size_of::<usize>())];
        if GetTokenInformation(tok, TokenUser, buf.as_mut_ptr().cast(), len, &mut len) == 0 {
            return None;
        }
        Some(buf)
    }
}

/// Inspects the current process's `TokenUser` SID: `(is_builtin_admin, Option<(domain, user)>)`.
fn current_user_info(tok: HANDLE) -> (bool, Option<(String, String)>) {
    let Some(buf) = token_user_buf(tok) else {
        return (false, None);
    };
    unsafe {
        let user = &*(buf.as_ptr().cast::<TOKEN_USER>());
        let sid = user.User.Sid;
        if sid.is_null() {
            return (false, None);
        }
        let builtin_admin = sid_is_builtin_admin(sid);
        let account = lookup_account_sid(sid);
        (builtin_admin, account)
    }
}

unsafe fn sid_is_builtin_admin(sid: *mut core::ffi::c_void) -> bool {
    unsafe {
        let auth_ptr = GetSidIdentifierAuthority(sid);
        let count_ptr = GetSidSubAuthorityCount(sid);
        if auth_ptr.is_null() || count_ptr.is_null() {
            return false;
        }
        let count = *count_ptr as usize;
        if !(2..=15).contains(&count) {
            return false;
        }
        let mut subs = [0u32; 15];
        for (i, slot) in subs.iter_mut().take(count).enumerate() {
            let p = GetSidSubAuthority(sid, i as u32);
            if p.is_null() {
                return false;
            }
            *slot = *p;
        }
        is_builtin_admin_sid_parts((*auth_ptr).Value, &subs[..count])
    }
}

unsafe fn lookup_account_sid(sid: *mut core::ffi::c_void) -> Option<(String, String)> {
    unsafe {
        let (mut nlen, mut dlen, mut kind): (u32, u32, SID_NAME_USE) = (0, 0, 0);
        LookupAccountSidW(std::ptr::null(), sid, std::ptr::null_mut(), &mut nlen, std::ptr::null_mut(), &mut dlen, &mut kind);
        if nlen == 0 {
            return None;
        }
        let mut name = vec![0u16; nlen as usize];
        let mut domain = vec![0u16; dlen.max(1) as usize];
        if LookupAccountSidW(std::ptr::null(), sid, name.as_mut_ptr(), &mut nlen, domain.as_mut_ptr(), &mut dlen, &mut kind) == 0 {
            return None;
        }
        let to_string = |buf: &[u16]| {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            String::from_utf16_lossy(&buf[..end])
        };
        Some((to_string(&domain), to_string(&name)))
    }
}

fn wts_session_string(class: WTS_INFO_CLASS) -> Option<String> {
    unsafe {
        let mut buf: *mut u16 = std::ptr::null_mut();
        let mut bytes = 0u32;
        if WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, class, &mut buf, &mut bytes) == 0 || buf.is_null() {
            return None;
        }
        let units = std::slice::from_raw_parts(buf, (bytes / 2) as usize);
        let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
        let value = String::from_utf16_lossy(&units[..end]);
        WTSFreeMemory(buf.cast());
        Some(value)
    }
}

/// Compares the caller's `(domain, user)` against the current session's logged-on user from LSM/WTS.
/// Returns `Some(false)` for non-interactive sessions (empty `WTSUserName`, e.g. Session 0), and `None`
/// if WTS or `LookupAccountSidW` failed.
fn matches_current_session_user(caller_account: Option<&(String, String)>) -> Option<bool> {
    let session_user = wts_session_string(WTSUserName)?;
    if session_user.trim().is_empty() {
        return Some(false);
    }
    let session_domain = wts_session_string(WTSDomainName).unwrap_or_default();
    let (caller_domain, caller_user) = caller_account?;
    Some(same_session_account(caller_domain, caller_user, &session_domain, &session_user))
}

/// Builds the live [`SessionPolicy`] for the current process and donor snapshot.
/// Fast-paths non-elevated callers and sessions with any confirmed non-elevated donor so normal UAC
/// desktops avoid extra registry, SID, and WTS queries.
pub(in crate::launch) fn current_session_policy(caller_elevated: bool, donor_elevations: &[Option<bool>]) -> SessionPolicy<'_> {
    if !caller_elevated || donor_elevations.contains(&Some(false)) {
        return SessionPolicy {
            caller: if caller_elevated { CallerTokenKind::UnknownElevated } else { CallerTokenKind::NotAdmin },
            donor_elevations,
            enable_lua: None,
            filter_admin_token: None,
            caller_is_builtin_admin: false,
            caller_matches_session_user: None,
        };
    }
    let (elev_type, builtin_admin, account) = with_current_token(|tok| {
        let et = token_elevation_type(tok);
        let (admin_sid, account) = current_user_info(tok);
        (et, admin_sid, account)
    }).unwrap_or((None, false, None));
    let caller = classify_caller_token(caller_elevated, elev_type);
    if caller != CallerTokenKind::UnsplitElevated {
        return SessionPolicy {
            caller,
            donor_elevations,
            enable_lua: None,
            filter_admin_token: None,
            caller_is_builtin_admin: builtin_admin,
            caller_matches_session_user: None,
        };
    }
    SessionPolicy {
        caller,
        donor_elevations,
        enable_lua: enable_lua(),
        filter_admin_token: filter_admin_token(),
        caller_is_builtin_admin: builtin_admin,
        caller_matches_session_user: matches_current_session_user(account.as_ref()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_process_identity_queries_succeed_in_interactive_session() {
        let (elev_type, account) = with_current_token(|tok| (token_elevation_type(tok), current_user_info(tok).1)).unwrap();
        assert!(elev_type.is_some(), "current process token has an elevation type");
        let (domain, user) = account.expect("LookupAccountSidW resolves current token user");
        assert!(!user.is_empty());
        // If WTS reports a logged-on user in this session (interactive desktop), compare against it cleanly.
        if let Some(wts_user) = wts_session_string(WTSUserName).filter(|s| !s.trim().is_empty()) {
            let matched = matches_current_session_user(Some(&(domain, user))).expect("session match result");
            let same_name = std::env::var("USERNAME").ok().is_some_and(|u| u.to_lowercase() == wts_user.to_lowercase());
            if same_name {
                assert!(matched, "interactive user should match WTSUserName");
            }
        }
    }
}
