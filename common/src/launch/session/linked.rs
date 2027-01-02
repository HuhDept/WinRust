//! Fallback session donors matched via the elevated process's non-elevated `TokenLinkedToken`.
//!
//! When primary shell donors (`sihost.exe`, `explorer.exe`) are missing or blocked by third-party
//! security software, an elevated split-token process can still read its own `TokenLinkedToken`
//! (at `SecurityIdentification` level, without `SeTcbPrivilege`) to learn the user's non-elevated
//! logon session (`AuthenticationId`) and locate another clean medium-integrity process in that
//! exact logon session to borrow a normal user token from.

use super::donor::DonorToken;
use super::token_elevation;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};

const SECURITY_MANDATORY_MEDIUM_RID: u32 = 0x2000;

/// Whether the caller may fall back to searching for another non-elevated donor in its own
/// linked logon session after primary shell donors failed or could not be queried.
///
/// Only elevated callers are allowed (an unelevated split-token caller's linked token is elevated),
/// and never when every session donor was already confirmed elevated (UAC off / unfiltered admin).
pub(super) fn linked_token_fallback_allowed(caller_elevated: bool, choice: DonorToken) -> bool {
    caller_elevated && choice != DonorToken::Elevated
}

/// Priority rank for fallback donor processes in the current session.
/// `sihost.exe` and `explorer.exe` return `None` because the primary donor pass already tried them.
fn fallback_donor_rank(name: &str) -> Option<u8> {
    match name {
        "sihost.exe" | "explorer.exe" => None,
        "taskhostw.exe"
        | "ctfmon.exe"
        | "shellexperiencehost.exe"
        | "startmenuexperiencehost.exe"
        | "searchhost.exe"
        | "runtimebroker.exe"
        | "dllhost.exe"
        | "conhost.exe" => Some(0),
        _ => Some(1),
    }
}

/// Logon session `AuthenticationId` (`(LowPart, HighPart)`) of `tok`, or `None` on query failure.
fn token_authentication_id(tok: HANDLE) -> Option<(u32, i32)> {
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_STATISTICS, TokenStatistics};
    let mut stats: TOKEN_STATISTICS = unsafe { std::mem::zeroed() };
    let mut len = 0u32;
    let ok = unsafe {
        GetTokenInformation(tok, TokenStatistics, (&mut stats as *mut TOKEN_STATISTICS).cast(), size_of::<TOKEN_STATISTICS>() as u32, &mut len)
    };
    (ok != 0).then_some((stats.AuthenticationId.LowPart, stats.AuthenticationId.HighPart))
}

/// Mandatory integrity level RID of `tok` (e.g. `0x2000` for Medium), or `None` on query failure.
fn token_integrity_rid(tok: HANDLE) -> Option<u32> {
    use windows_sys::Win32::Security::{GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TokenIntegrityLevel};
    unsafe {
        let mut len = 0u32;
        GetTokenInformation(tok, TokenIntegrityLevel, std::ptr::null_mut(), 0, &mut len);
        if (len as usize) < size_of::<TOKEN_MANDATORY_LABEL>() {
            return None;
        }
        let mut buf = vec![0usize; (len as usize).div_ceil(size_of::<usize>())];
        if GetTokenInformation(tok, TokenIntegrityLevel, buf.as_mut_ptr().cast(), len, &mut len) == 0 {
            return None;
        }
        let label = &*(buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>());
        if label.Label.Sid.is_null() {
            return None;
        }
        let count_ptr = GetSidSubAuthorityCount(label.Label.Sid);
        if count_ptr.is_null() || *count_ptr == 0 {
            return None;
        }
        let rid_ptr = GetSidSubAuthority(label.Label.Sid, (*count_ptr - 1) as u32);
        (!rid_ptr.is_null()).then(|| *rid_ptr)
    }
}

/// True when `tok` belongs to the expected non-elevated logon session, is not elevated, is not
/// restricted (rejects `runas /trustlevel:0x20000` and restricted sandboxes), is not an
/// AppContainer, and runs at Medium integrity.
pub(in crate::launch) fn is_clean_medium_session_token(tok: HANDLE, expected_auth_id: (u32, i32)) -> bool {
    use windows_sys::Win32::Security::{GetTokenInformation, IsTokenRestricted, TokenIsAppContainer};
    if token_authentication_id(tok) != Some(expected_auth_id) || token_elevation(tok) != Some(false) {
        return false;
    }
    unsafe {
        if IsTokenRestricted(tok) != 0 {
            return false;
        }
        let mut app_container = 0u32;
        let mut len = 0u32;
        if GetTokenInformation(tok, TokenIsAppContainer, (&mut app_container as *mut u32).cast(), size_of::<u32>() as u32, &mut len) == 0
            || app_container != 0
        {
            return false;
        }
    }
    token_integrity_rid(tok) == Some(SECURITY_MANDATORY_MEDIUM_RID)
}

/// Returns the `AuthenticationId` of the current process's linked non-elevated token, or `None`
/// when the current process has no linked token or its linked token is elevated.
pub(super) fn linked_non_elevated_auth_id() -> Option<(u32, i32)> {
    use windows_sys::Win32::{
        Security::{GetTokenInformation, TOKEN_QUERY, TokenLinkedToken},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    unsafe {
        let mut cur: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut cur) == 0 {
            return None;
        }
        let mut linked: HANDLE = std::ptr::null_mut();
        let mut len = 0u32;
        let ok = GetTokenInformation(cur, TokenLinkedToken, (&mut linked as *mut HANDLE).cast(), size_of::<HANDLE>() as u32, &mut len) != 0;
        CloseHandle(cur);
        if !ok || linked.is_null() {
            return None;
        }
        let auth_id = (token_elevation(linked) == Some(false)).then(|| token_authentication_id(linked)).flatten();
        CloseHandle(linked);
        auth_id
    }
}

/// Returns `(expected_auth_id, candidate_pids)` for non-elevated, unrestricted, medium-integrity
/// processes in the current session matching this elevated process's linked non-elevated logon
/// session, ordered with standard Windows user-session hosts first.
pub(in crate::launch) fn linked_session_donors() -> Option<((u32, i32), Vec<u32>)> {
    use windows_sys::Win32::{
        Security::TOKEN_QUERY,
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
            RemoteDesktop::ProcessIdToSessionId,
            Threading::{OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };
    let expected_auth_id = linked_non_elevated_auth_id()?;
    let self_pid = std::process::id();
    unsafe {
        let mut mine = 0u32;
        if ProcessIdToSessionId(self_pid, &mut mine) == 0 {
            return None;
        }
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return None;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut candidates: Vec<(u8, u32)> = vec![];
        let mut more = Process32FirstW(snap, &mut pe) != 0;
        while more {
            let pid = pe.th32ProcessID;
            if pid != 0 && pid != self_pid {
                let end = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
                let name = String::from_utf16_lossy(&pe.szExeFile[..end]).to_lowercase();
                let mut s = u32::MAX;
                if let Some(rank) = fallback_donor_rank(&name)
                    && ProcessIdToSessionId(pid, &mut s) != 0
                    && s == mine
                {
                    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if !p.is_null() {
                        let mut tok: HANDLE = std::ptr::null_mut();
                        if OpenProcessToken(p, TOKEN_QUERY, &mut tok) != 0 {
                            if is_clean_medium_session_token(tok, expected_auth_id) {
                                candidates.push((rank, pid));
                            }
                            CloseHandle(tok);
                        }
                        CloseHandle(p);
                    }
                }
            }
            more = Process32NextW(snap, &mut pe) != 0;
        }
        CloseHandle(snap);
        candidates.sort();
        Some((expected_auth_id, candidates.into_iter().map(|(_, pid)| pid).collect()))
    }
}

/// True when the current elevated process has a non-elevated linked logon session with at least
/// one readable clean medium-integrity donor process in this session.
pub(super) fn has_linked_session_donor() -> bool {
    linked_session_donors().is_some_and(|(_, pids)| !pids.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{fallback_donor_rank, linked_token_fallback_allowed};
    use crate::launch::session::donor::DonorToken;

    #[test]
    fn linked_fallback_requires_elevated_caller_and_non_elevated_session_mode() {
        assert!(linked_token_fallback_allowed(true, DonorToken::Unelevated));
        assert!(linked_token_fallback_allowed(true, DonorToken::None));
        assert!(!linked_token_fallback_allowed(true, DonorToken::Elevated));
        assert!(!linked_token_fallback_allowed(false, DonorToken::Unelevated));
        assert!(!linked_token_fallback_allowed(false, DonorToken::Elevated));
        assert!(!linked_token_fallback_allowed(false, DonorToken::None));
    }

    #[test]
    fn fallback_donor_rank_skips_primary_shells_and_prioritizes_session_hosts() {
        assert_eq!(fallback_donor_rank("sihost.exe"), None);
        assert_eq!(fallback_donor_rank("explorer.exe"), None);
        assert_eq!(fallback_donor_rank("taskhostw.exe"), Some(0));
        assert_eq!(fallback_donor_rank("ctfmon.exe"), Some(0));
        assert_eq!(fallback_donor_rank("notepad.exe"), Some(1));
    }
}
