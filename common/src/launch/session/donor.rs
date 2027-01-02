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

/// Classification of the calling process's own token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::launch) enum CallerTokenKind {
    /// Not an effective administrator (`IsUserAnAdmin() == false`): standard user, limited split token,
    /// or a restricted "basic user" token whose Administrators SID is deny-only.
    NotAdmin,
    /// Built-in Windows service account (`SYSTEM` `S-1-5-18`, `LOCAL SERVICE` `S-1-5-19`,
    /// `NETWORK SERVICE` `S-1-5-20`): never an interactive desktop user.
    ServiceAccount,
    /// Elevated half of a split UAC token (`TokenElevationTypeFull` with `IsUserAnAdmin() == true`).
    SplitElevated,
    /// Unsplit elevated administrator token (`TokenElevationTypeDefault` with `IsUserAnAdmin() == true`
    /// and a non-service SID): `EnableLUA = 0` or built-in Administrator with Admin Approval Mode disabled.
    UnsplitElevated,
    /// Effective administrator whose elevation type or user SID could not be verified (fail-closed).
    UnknownElevated,
}

/// Pure classifier mapping `(IsUserAnAdmin, TokenElevationType, is_service_account)` to [`CallerTokenKind`].
/// Service accounts (`S-1-5-18`, `S-1-5-19`, `S-1-5-20`) are rejected before admin/elevation checks;
/// an unreadable SID (`is_service_account == None`) fails closed to [`CallerTokenKind::UnknownElevated`].
pub(in crate::launch) fn classify_caller_token(
    is_admin: bool,
    elevation_type: Option<i32>,
    is_service_account: Option<bool>,
) -> CallerTokenKind {
    use windows_sys::Win32::Security::{TokenElevationTypeDefault, TokenElevationTypeFull};
    if is_service_account == Some(true) {
        return CallerTokenKind::ServiceAccount;
    }
    if !is_admin {
        return CallerTokenKind::NotAdmin;
    }
    if is_service_account.is_none() {
        return CallerTokenKind::UnknownElevated;
    }
    match elevation_type {
        Some(t) if t == TokenElevationTypeFull => CallerTokenKind::SplitElevated,
        Some(t) if t == TokenElevationTypeDefault => CallerTokenKind::UnsplitElevated,
        _ => CallerTokenKind::UnknownElevated,
    }
}

/// True when the SID is a Windows built-in service account: `LocalSystem` (`S-1-5-18`),
/// `LOCAL SERVICE` (`S-1-5-19`), or `NETWORK SERVICE` (`S-1-5-20`).
pub(in crate::launch) fn is_service_account_sid_parts(authority: [u8; 6], sub_authorities: &[u32]) -> bool {
    const NT_AUTHORITY: [u8; 6] = [0, 0, 0, 0, 0, 5];
    authority == NT_AUTHORITY && matches!(sub_authorities, [18] | [19] | [20])
}

/// True when the SID is a local or domain built-in Administrator (`S-1-5-21-...-500`).
/// Rejects `SYSTEM` (`S-1-5-18`), service accounts, `BUILTIN\Administrators` (`S-1-5-32-544`),
/// and regular user accounts (`RID >= 1000`).
pub(in crate::launch) fn is_builtin_admin_sid_parts(authority: [u8; 6], sub_authorities: &[u32]) -> bool {
    const NT_AUTHORITY: [u8; 6] = [0, 0, 0, 0, 0, 5];
    const SECURITY_NT_NON_UNIQUE: u32 = 21;
    const DOMAIN_USER_RID_ADMIN: u32 = 500;
    authority == NT_AUTHORITY
        && sub_authorities.len() >= 2
        && sub_authorities[0] == SECURITY_NT_NON_UNIQUE
        && sub_authorities.last() == Some(&DOMAIN_USER_RID_ADMIN)
}

/// Explicit `EnableLUA == 0`. Missing or unreadable values stay `false` (fail-closed).
pub(in crate::launch) fn is_uac_disabled_value(enable_lua: Option<u32>) -> bool {
    enable_lua == Some(0)
}

/// True when `FilterAdministratorToken` explicitly enables Admin Approval Mode for the built-in Administrator
/// (any non-zero DWORD, matching Windows policy semantics). `None` / `Some(0)` match Windows' default
/// (unfiltered built-in Administrator); only consulted after the kernel has already confirmed
/// [`CallerTokenKind::UnsplitElevated`].
pub(in crate::launch) fn is_admin_token_filtered_value(filter_admin_token: Option<u32>) -> bool {
    matches!(filter_admin_token, Some(v) if v != 0)
}

/// Case-insensitive Unicode match between caller's `(domain, user)` and the interactive session's `(domain, user)`.
/// Requires both usernames and both domains to be non-empty so cross-domain username collisions fail closed.
pub(in crate::launch) fn same_session_account(
    caller_domain: &str,
    caller_user: &str,
    session_domain: &str,
    session_user: &str,
) -> bool {
    let cu = caller_user.trim();
    let su = session_user.trim();
    let cd = caller_domain.trim();
    let sd = session_domain.trim();
    !cu.is_empty()
        && !su.is_empty()
        && !cd.is_empty()
        && !sd.is_empty()
        && cu.to_lowercase() == su.to_lowercase()
        && cd.to_lowercase() == sd.to_lowercase()
}

/// Pure inputs to the session launch policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::launch) struct SessionPolicy<'a> {
    pub caller: CallerTokenKind,
    pub donor_elevations: &'a [Option<bool>],
    pub enable_lua: Option<u32>,
    pub filter_admin_token: Option<u32>,
    pub caller_is_builtin_admin: bool,
    pub caller_matches_session_user: Option<bool>,
}

/// Which donor token elevation `as_session_user` may start a program with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::launch) enum DonorToken {
    /// A non-elevated session donor: what the desktop gives a split-token administrator or standard user.
    Unelevated,
    /// An unsplit elevated desktop (`EnableLUA = 0`, or built-in Administrator with Admin Approval Mode off,
    /// where stock Explorer itself runs elevated): use an elevated session donor or the caller's own unsplit
    /// elevated token — never `runas /trustlevel:0x20000`.
    Elevated,
    /// No primary donor may be used without escalating (fail-closed).
    None,
}

/// Whether the desktop session itself runs unsplit elevated so an elevated caller should keep full admin
/// rights (matching stock Explorer) rather than falling back to `runas /trustlevel:0x20000`.
///
/// Fail-closed invariants:
/// - Requires [`CallerTokenKind::UnsplitElevated`] (`IsUserAnAdmin() == true`, `TokenElevationTypeDefault`,
///   and non-service SID): split-token UAC admins (`TokenElevationTypeFull`), service accounts (`SYSTEM`,
///   `LOCAL SERVICE`, `NETWORK SERVICE`), non-admins, and unknown tokens can NEVER pass.
/// - Any confirmed non-elevated donor (`Some(false)`) immediately returns `false` (protects split UAC, mixed
///   sessions, and standard-user desktops with Over-the-Shoulder UAC / `runas /user:Admin`).
/// - Requires `caller_matches_session_user == Some(true)` BEFORE consulting donor elevations or policy
///   (blocks cross-user escalation and ensures WTS/`LookupAccount*` failures always fail closed).
/// - Otherwise allowed when every primary donor is confirmed elevated (non-empty, all `Some(true)`), OR when
///   OS policy confirms unsplit admin operation (`EnableLUA == 0`, or built-in Administrator RID 500 with
///   `FilterAdministratorToken` absent or `0`).
pub(in crate::launch) fn unsplit_elevated_allowed(policy: &SessionPolicy<'_>) -> bool {
    if policy.caller != CallerTokenKind::UnsplitElevated {
        return false;
    }
    if policy.donor_elevations.contains(&Some(false)) {
        return false;
    }
    if policy.caller_matches_session_user != Some(true) {
        return false;
    }
    let all_donors_elevated = !policy.donor_elevations.is_empty()
        && policy.donor_elevations.iter().all(|e| *e == Some(true));
    all_donors_elevated
        || is_uac_disabled_value(policy.enable_lua)
        || (policy.caller_is_builtin_admin && !is_admin_token_filtered_value(policy.filter_admin_token))
}

/// The donor token strategy to use from [`SessionPolicy`]. A non-elevated donor is used whenever one exists;
/// [`DonorToken::Elevated`] only when none exists and [`unsplit_elevated_allowed`] holds (never as a fallback
/// after a non-elevated donor fails). Unknown states fail closed.
pub(in crate::launch) fn donor_token_choice(policy: &SessionPolicy<'_>) -> DonorToken {
    if policy.donor_elevations.contains(&Some(false)) {
        DonorToken::Unelevated
    } else if unsplit_elevated_allowed(policy) {
        DonorToken::Elevated
    } else {
        DonorToken::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Security::{TokenElevationTypeDefault, TokenElevationTypeFull, TokenElevationTypeLimited};

    fn base_policy<'a>(caller: CallerTokenKind, donor_elevations: &'a [Option<bool>]) -> SessionPolicy<'a> {
        SessionPolicy {
            caller,
            donor_elevations,
            enable_lua: Some(1),
            filter_admin_token: Some(0),
            caller_is_builtin_admin: false,
            caller_matches_session_user: Some(true),
        }
    }

    #[test]
    fn caller_token_classification_distinguishes_split_unsplit_service_and_non_admin() {
        assert_eq!(classify_caller_token(false, Some(TokenElevationTypeDefault), Some(false)), CallerTokenKind::NotAdmin);
        assert_eq!(classify_caller_token(false, Some(TokenElevationTypeLimited), Some(false)), CallerTokenKind::NotAdmin);
        assert_eq!(classify_caller_token(false, Some(TokenElevationTypeFull), Some(false)), CallerTokenKind::NotAdmin); // basic-user token
        assert_eq!(classify_caller_token(false, None, Some(false)), CallerTokenKind::NotAdmin);
        assert_eq!(classify_caller_token(false, Some(TokenElevationTypeDefault), None), CallerTokenKind::NotAdmin);
        assert_eq!(classify_caller_token(true, Some(TokenElevationTypeDefault), Some(true)), CallerTokenKind::ServiceAccount); // SYSTEM
        assert_eq!(classify_caller_token(false, Some(TokenElevationTypeDefault), Some(true)), CallerTokenKind::ServiceAccount); // LOCAL/NETWORK SERVICE
        assert_eq!(classify_caller_token(true, Some(TokenElevationTypeFull), Some(true)), CallerTokenKind::ServiceAccount);
        assert_eq!(classify_caller_token(true, Some(TokenElevationTypeDefault), None), CallerTokenKind::UnknownElevated); // unreadable SID fails closed
        assert_eq!(classify_caller_token(true, Some(TokenElevationTypeFull), Some(false)), CallerTokenKind::SplitElevated);
        assert_eq!(classify_caller_token(true, Some(TokenElevationTypeDefault), Some(false)), CallerTokenKind::UnsplitElevated);
        assert_eq!(classify_caller_token(true, Some(TokenElevationTypeLimited), Some(false)), CallerTokenKind::UnknownElevated);
        assert_eq!(classify_caller_token(true, None, Some(false)), CallerTokenKind::UnknownElevated);
    }

    #[test]
    fn service_account_sid_matches_system_local_and_network_service_only() {
        let nt = [0, 0, 0, 0, 0, 5];
        assert!(is_service_account_sid_parts(nt, &[18]), "SYSTEM S-1-5-18");
        assert!(is_service_account_sid_parts(nt, &[19]), "LOCAL SERVICE S-1-5-19");
        assert!(is_service_account_sid_parts(nt, &[20]), "NETWORK SERVICE S-1-5-20");
        assert!(!is_service_account_sid_parts(nt, &[21, 111, 222, 333, 500]), "built-in Admin");
        assert!(!is_service_account_sid_parts(nt, &[21, 111, 222, 333, 1001]), "regular user");
        assert!(!is_service_account_sid_parts(nt, &[32, 544]), "BUILTIN\\Administrators");
        assert!(!is_service_account_sid_parts(nt, &[18, 1]), "extra sub-authority");
        assert!(!is_service_account_sid_parts(nt, &[]), "empty");
        assert!(!is_service_account_sid_parts([0, 0, 0, 0, 0, 1], &[18]), "wrong authority");
    }

    #[test]
    fn builtin_admin_sid_matches_only_rid_500_accounts() {
        let nt = [0, 0, 0, 0, 0, 5];
        assert!(is_builtin_admin_sid_parts(nt, &[21, 111, 222, 333, 500]));
        assert!(!is_builtin_admin_sid_parts(nt, &[21, 111, 222, 333, 1001]), "regular user/admin");
        assert!(!is_builtin_admin_sid_parts(nt, &[18]), "SYSTEM");
        assert!(!is_builtin_admin_sid_parts(nt, &[32, 544]), "BUILTIN\\Administrators group");
        assert!(!is_builtin_admin_sid_parts([0, 0, 0, 0, 0, 1], &[21, 1, 2, 3, 500]), "wrong authority");
        assert!(!is_builtin_admin_sid_parts(nt, &[500]), "too short");
    }

    #[test]
    fn session_account_matching_requires_non_empty_domains_and_handles_unicode_case() {
        assert!(same_session_account("PC", "Administrator", "pc", "administrator"));
        assert!(same_session_account("PC", "Администратор", "PC", "администратор"));
        // Empty domains must NEVER wildcard-match (prevents CORP\Alice vs PC01\Alice collision).
        assert!(!same_session_account("CORP", "Alice", "", "Alice"));
        assert!(!same_session_account("", "Alice", "PC01", "Alice"));
        assert!(!same_session_account("   ", "Alice", "PC01", "Alice"));
        assert!(!same_session_account("CORP", "Alice", "   ", "Alice"));
        assert!(!same_session_account("PC", "Administrator", "PC", "Alice"));
        assert!(!same_session_account("CORP", "Alice", "PC01", "Alice"));
        assert!(!same_session_account("PC", "Administrator", "PC", ""));
        assert!(!same_session_account("PC", "", "PC", "Administrator"));
    }

    #[test]
    fn uac_enabled_split_admin_never_uses_elevated_donor_or_direct_elevation() {
        // EnableLUA = 1, split-token admin: always Unelevated when a medium donor exists, fail-closed otherwise.
        for donors in [&[Some(false)][..], &[Some(false), Some(true)][..], &[Some(true), Some(false)][..]] {
            let p = base_policy(CallerTokenKind::SplitElevated, donors);
            assert!(!unsplit_elevated_allowed(&p));
            assert_eq!(donor_token_choice(&p), DonorToken::Unelevated);
        }
        // Even if primary donors are missing, unreadable, or elevated, a split-token UAC caller NEVER elevates.
        for donors in [&[][..], &[None][..], &[Some(true)][..], &[Some(true), Some(true)][..]] {
            let mut p = base_policy(CallerTokenKind::SplitElevated, donors);
            assert!(!unsplit_elevated_allowed(&p));
            assert_eq!(donor_token_choice(&p), DonorToken::None);
            // Even if EnableLUA was flipped to 0 without rebooting (kernel token is still SplitElevated), stay safe.
            p.enable_lua = Some(0);
            assert!(!unsplit_elevated_allowed(&p));
            assert_eq!(donor_token_choice(&p), DonorToken::None);
        }
    }

    #[test]
    fn uac_disabled_admin_keeps_elevated_desktop_even_without_donors() {
        // EnableLUA = 0, admin user (TokenElevationTypeDefault): works with elevated donors, missing donors
        // (ReplaceExplorer = 1 / stripped LTSC / ReviOS), or unreadable donors.
        for donors in [&[Some(true)][..], &[Some(true), Some(true)][..], &[][..], &[None][..], &[Some(true), None][..]] {
            let mut p = base_policy(CallerTokenKind::UnsplitElevated, donors);
            p.enable_lua = Some(0);
            assert!(unsplit_elevated_allowed(&p), "donors={donors:?}");
            assert_eq!(donor_token_choice(&p), DonorToken::Elevated);
        }
    }

    #[test]
    fn uac_disabled_standard_user_desktop_never_escalates_for_ots_admin() {
        // Standard user logged in with EnableLUA = 0, admin ran via `runas /user:Admin`.
        let mut with_donor = base_policy(CallerTokenKind::UnsplitElevated, &[Some(false)]);
        with_donor.enable_lua = Some(0);
        with_donor.caller_matches_session_user = Some(false);
        assert!(!unsplit_elevated_allowed(&with_donor));
        assert_eq!(donor_token_choice(&with_donor), DonorToken::Unelevated);

        // Even if sihost/explorer are missing, unreadable, or elevated, session-user mismatch blocks elevation.
        for donors in [&[][..], &[None][..], &[Some(true)][..]] {
            let mut p = base_policy(CallerTokenKind::UnsplitElevated, donors);
            p.enable_lua = Some(0);
            p.caller_matches_session_user = Some(false);
            assert!(!unsplit_elevated_allowed(&p), "donors={donors:?}");
            assert_eq!(donor_token_choice(&p), DonorToken::None);
        }
    }

    #[test]
    fn builtin_administrator_respects_filter_administrator_token() {
        assert!(!is_admin_token_filtered_value(None));
        assert!(!is_admin_token_filtered_value(Some(0)));
        assert!(is_admin_token_filtered_value(Some(1)));
        assert!(is_admin_token_filtered_value(Some(2)));
        assert!(is_admin_token_filtered_value(Some(u32::MAX)));

        // FilterAdministratorToken = 0 or absent (Windows default): unsplit elevated desktop, even if donors missing.
        for filter in [None, Some(0)] {
            for donors in [&[Some(true)][..], &[][..], &[None][..], &[Some(true), None][..]] {
                let mut p = base_policy(CallerTokenKind::UnsplitElevated, donors);
                p.enable_lua = Some(1);
                p.filter_admin_token = filter;
                p.caller_is_builtin_admin = true;
                assert!(unsplit_elevated_allowed(&p), "filter={filter:?} donors={donors:?}");
                assert_eq!(donor_token_choice(&p), DonorToken::Elevated);
            }
        }
        // Any non-zero FilterAdministratorToken (1, 2, ...) enables Admin Approval Mode.
        for filter in [Some(1), Some(2)] {
            let mut filtered_split = base_policy(CallerTokenKind::SplitElevated, &[Some(false)]);
            filtered_split.enable_lua = Some(1);
            filtered_split.filter_admin_token = filter;
            filtered_split.caller_is_builtin_admin = true;
            assert!(!unsplit_elevated_allowed(&filtered_split));
            assert_eq!(donor_token_choice(&filtered_split), DonorToken::Unelevated);

            // Defense-in-depth: non-zero FilterAdministratorToken with missing donors fails closed even for UnsplitElevated.
            let mut filtered_missing = base_policy(CallerTokenKind::UnsplitElevated, &[]);
            filtered_missing.enable_lua = Some(1);
            filtered_missing.filter_admin_token = filter;
            filtered_missing.caller_is_builtin_admin = true;
            assert!(!unsplit_elevated_allowed(&filtered_missing), "filter={filter:?}");
            assert_eq!(donor_token_choice(&filtered_missing), DonorToken::None);
        }

        // OTS UAC as built-in Admin on a standard user's desktop never escalates.
        for donors in [&[Some(false)][..], &[][..], &[None][..], &[Some(true)][..]] {
            let mut ots = base_policy(CallerTokenKind::UnsplitElevated, donors);
            ots.enable_lua = Some(1);
            ots.filter_admin_token = Some(0);
            ots.caller_is_builtin_admin = true;
            ots.caller_matches_session_user = Some(false);
            assert!(!unsplit_elevated_allowed(&ots), "donors={donors:?}");
        }
    }

    #[test]
    fn missing_or_unreadable_registry_values_service_accounts_and_unknown_identity_fail_safe() {
        // Missing/unreadable EnableLUA with empty donors fails closed for a non-builtin admin.
        let mut missing_lua = base_policy(CallerTokenKind::UnsplitElevated, &[]);
        missing_lua.enable_lua = None;
        assert!(!unsplit_elevated_allowed(&missing_lua));
        assert_eq!(donor_token_choice(&missing_lua), DonorToken::None);

        // Missing/unreadable EnableLUA with confirmed elevated donors AND verified session user stays allowed.
        let mut missing_lua_confirmed = base_policy(CallerTokenKind::UnsplitElevated, &[Some(true)]);
        missing_lua_confirmed.enable_lua = None;
        assert!(unsplit_elevated_allowed(&missing_lua_confirmed));
        assert_eq!(donor_token_choice(&missing_lua_confirmed), DonorToken::Elevated);

        // Missing WTS session match (None) ALWAYS fails closed — even with confirmed elevated donors,
        // EnableLUA = 0, and built-in Administrator!
        for donors in [&[Some(true)][..], &[Some(true), Some(true)][..], &[][..], &[None][..], &[Some(true), None][..]] {
            let mut unknown_user = base_policy(CallerTokenKind::UnsplitElevated, donors);
            unknown_user.enable_lua = Some(0);
            unknown_user.caller_is_builtin_admin = true;
            unknown_user.caller_matches_session_user = None;
            assert!(!unsplit_elevated_allowed(&unknown_user), "donors={donors:?}");
            assert_eq!(donor_token_choice(&unknown_user), DonorToken::None);
        }

        // Service accounts (SYSTEM / LOCAL SERVICE / NETWORK SERVICE), unknown elevation, and non-admin callers
        // ALWAYS fail closed even with elevated donors, EnableLUA = 0, and caller_matches_session_user = Some(true).
        for caller in [CallerTokenKind::ServiceAccount, CallerTokenKind::NotAdmin, CallerTokenKind::UnknownElevated] {
            let mut p = base_policy(caller, &[Some(true), Some(true)]);
            p.enable_lua = Some(0);
            p.caller_is_builtin_admin = true;
            p.caller_matches_session_user = Some(true);
            assert!(!unsplit_elevated_allowed(&p), "caller={caller:?}");
            assert_eq!(donor_token_choice(&p), DonorToken::None);
        }

        // Standard user (NotAdmin) with medium donor stays Unelevated.
        let std_user = base_policy(CallerTokenKind::NotAdmin, &[Some(false)]);
        assert!(!unsplit_elevated_allowed(&std_user));
        assert_eq!(donor_token_choice(&std_user), DonorToken::Unelevated);
    }
}
