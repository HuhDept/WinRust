//! Current-process token identity, interactive session user matching, and UAC policy queries.
use super::donor::{
    CallerTokenKind, SessionPolicy, classify_caller_token, is_builtin_admin_sid_parts, is_service_account_sid_parts,
    same_session_account,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Security::{
        EqualSid, GetSidIdentifierAuthority, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation,
        LookupAccountNameW, LookupAccountSidW, SID_NAME_USE, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TOKEN_USER,
        TokenElevationType, TokenUser,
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

/// Raw `FilterAdministratorToken` DWORD from `HKLM\...\Policies\System` (non-zero = built-in Admin filtered).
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

/// Extracts `(authority, sub_authorities, count)` from a Win32 SID (supports 1..=15 sub-authorities so
/// single-sub-authority service SIDs such as `S-1-5-18`, `S-1-5-19`, and `S-1-5-20` are classified accurately).
unsafe fn sid_parts(sid: *mut core::ffi::c_void) -> Option<([u8; 6], [u32; 15], usize)> {
    unsafe {
        let auth_ptr = GetSidIdentifierAuthority(sid);
        let count_ptr = GetSidSubAuthorityCount(sid);
        if auth_ptr.is_null() || count_ptr.is_null() {
            return None;
        }
        let count = *count_ptr as usize;
        if !(1..=15).contains(&count) {
            return None;
        }
        let mut subs = [0u32; 15];
        for (i, slot) in subs.iter_mut().take(count).enumerate() {
            let p = GetSidSubAuthority(sid, i as u32);
            if p.is_null() {
                return None;
            }
            *slot = *p;
        }
        Some(((*auth_ptr).Value, subs, count))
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
        dlen = domain.len() as u32;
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

/// Resolves `"DOMAIN\\user"` to an aligned binary SID buffer via `LookupAccountNameW`.
unsafe fn lookup_account_name_sid(account: &str) -> Option<Vec<usize>> {
    let wide: Vec<u16> = account.encode_utf16().chain([0]).collect();
    unsafe {
        let (mut slen, mut dlen, mut kind): (u32, u32, SID_NAME_USE) = (0, 0, 0);
        LookupAccountNameW(std::ptr::null(), wide.as_ptr(), std::ptr::null_mut(), &mut slen, std::ptr::null_mut(), &mut dlen, &mut kind);
        if slen == 0 {
            return None;
        }
        let mut sid = vec![0usize; (slen as usize).div_ceil(size_of::<usize>())];
        let mut domain = vec![0u16; dlen.max(1) as usize];
        dlen = domain.len() as u32;
        if LookupAccountNameW(std::ptr::null(), wide.as_ptr(), sid.as_mut_ptr().cast(), &mut slen, domain.as_mut_ptr(), &mut dlen, &mut kind) == 0 {
            return None;
        }
        Some(sid)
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

/// Compares `caller_sid` against the current session's logged-on user from LSM/WTS.
/// Returns `Some(false)` for non-interactive sessions (empty `WTSUserName`, e.g. Session 0), and `None`
/// if `WTSUserName` or `WTSDomainName` fails or is empty (fail-closed). Prefers authoritative SID comparison
/// via `LookupAccountNameW` + `EqualSid`, falling back to strict non-empty-domain `same_session_account`
/// only when `LookupAccountNameW` cannot resolve the name.
unsafe fn matches_current_session_user(caller_sid: *mut core::ffi::c_void) -> Option<bool> {
    let session_user = wts_session_string(WTSUserName)?;
    let su = session_user.trim();
    if su.is_empty() {
        return Some(false);
    }
    let session_domain = wts_session_string(WTSDomainName)?;
    let sd = session_domain.trim();
    if sd.is_empty() {
        return None;
    }
    let qualified = format!("{sd}\\{su}");
    if let Some(session_sid) = unsafe { lookup_account_name_sid(&qualified) } {
        return Some(unsafe { EqualSid(caller_sid, session_sid.as_ptr() as *mut core::ffi::c_void) != 0 });
    }
    let (caller_domain, caller_user) = unsafe { lookup_account_sid(caller_sid) }?;
    Some(same_session_account(&caller_domain, &caller_user, sd, su))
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
    let (caller, builtin_admin, caller_matches) = with_current_token(|tok| {
        let et = token_elevation_type(tok);
        let Some(buf) = token_user_buf(tok) else {
            return (classify_caller_token(caller_elevated, et, None), false, None);
        };
        let sid = unsafe { (*(buf.as_ptr().cast::<TOKEN_USER>())).User.Sid };
        if sid.is_null() {
            return (classify_caller_token(caller_elevated, et, None), false, None);
        }
        let Some((auth, subs, count)) = (unsafe { sid_parts(sid) }) else {
            return (classify_caller_token(caller_elevated, et, None), false, None);
        };
        let subs = &subs[..count];
        let is_service = is_service_account_sid_parts(auth, subs);
        let builtin_admin = is_builtin_admin_sid_parts(auth, subs);
        let caller = classify_caller_token(caller_elevated, et, Some(is_service));
        let matched = (caller == CallerTokenKind::UnsplitElevated)
            .then(|| unsafe { matches_current_session_user(sid) })
            .flatten();
        (caller, builtin_admin, matched)
    }).unwrap_or((CallerTokenKind::UnknownElevated, false, None));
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
        caller_matches_session_user: caller_matches,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Security::{CreateWellKnownSid, WinLocalServiceSid, WinLocalSystemSid, WinNetworkServiceSid};

    #[test]
    fn current_process_identity_and_sid_resolution_succeed_in_interactive_session() {
        with_current_token(|tok| {
            assert!(token_elevation_type(tok).is_some(), "current process token has an elevation type");
            let buf = token_user_buf(tok).expect("current token has TokenUser");
            let sid = unsafe { (*(buf.as_ptr().cast::<TOKEN_USER>())).User.Sid };
            assert!(!sid.is_null());
            assert!(unsafe { sid_parts(sid) }.is_some(), "current user SID parts are readable");
            let (domain, user) = unsafe { lookup_account_sid(sid) }.expect("LookupAccountSidW resolves current user");
            assert!(!user.is_empty());
            assert!(!domain.is_empty());
            let resolved = unsafe { lookup_account_name_sid(&format!("{domain}\\{user}")) }
                .expect("LookupAccountNameW resolves DOMAIN\\user");
            assert_ne!(unsafe { EqualSid(sid, resolved.as_ptr() as *mut core::ffi::c_void) }, 0);
            if let Some(wts_user) = wts_session_string(WTSUserName).filter(|s| !s.trim().is_empty()) {
                let matched = unsafe { matches_current_session_user(sid) }.expect("session match result");
                let same_name = std::env::var("USERNAME").ok().is_some_and(|u| u.to_lowercase() == wts_user.to_lowercase());
                if same_name {
                    assert!(matched, "interactive user SID should match WTS session user");
                }
            }
        }).expect("OpenProcessToken on current process");
    }

    #[test]
    fn win32_well_known_service_sids_are_classified_as_service_accounts() {
        for wk in [WinLocalSystemSid, WinLocalServiceSid, WinNetworkServiceSid] {
            let mut raw = [0usize; 16];
            let mut len = (raw.len() * size_of::<usize>()) as u32;
            let ok = unsafe { CreateWellKnownSid(wk, std::ptr::null_mut(), raw.as_mut_ptr().cast(), &mut len) };
            assert_ne!(ok, 0);
            let (auth, subs, count) = unsafe { sid_parts(raw.as_mut_ptr().cast()) }.expect("service SID parts");
            assert!(is_service_account_sid_parts(auth, &subs[..count]));
            assert!(!is_builtin_admin_sid_parts(auth, &subs[..count]));
            if wts_session_string(WTSUserName).is_some_and(|s| !s.trim().is_empty()) {
                assert_eq!(unsafe { matches_current_session_user(raw.as_mut_ptr().cast()) }, Some(false));
            }
        }
    }
}
