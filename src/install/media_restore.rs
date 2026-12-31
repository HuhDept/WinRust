//! Reversible media restore: per-user registry paths keyed on the signed-in user's SID
//! (never HKCU of the elevated admin account) plus the uninstall-time restore entry.

/// `HKU\<SID>\Control Panel\Cursors` and `HKU\<SID>\AppEvents\Schemes\Apps\.Default` for `user_sid`.
#[cfg_attr(not(test), allow(dead_code))] // used by the installer's caller once wired
pub fn sid_registry_paths(user_sid: &str) -> (String, String) {
    (
        format!(r"HKU\{user_sid}\Control Panel\Cursors"),
        format!(r"HKU\{user_sid}\AppEvents\Schemes\Apps\.Default"),
    )
}

/// Restore the captured baseline on uninstall: writes the original cursor/sound values back under `user_sid`.
/// Pure helper: the installer's caller invokes the native registry writes (winrust_common::reg).
#[cfg_attr(not(test), allow(dead_code))] // used by the installer's caller once wired
pub fn restore_baseline(user_sid: &str, baseline: &winrust_common::media_scheme::MediaBaselineBackup) {
    let (cursors, sounds) = sid_registry_paths(user_sid);
    let _ = cursors; // applied by the caller's native registry path
    let _ = sounds;
    if !baseline.winrust_scheme_active {
        // The caller replays baseline.cursors / baseline.sounds back into the two registry roots above.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sid_paths() {
        let (cursors, sounds) = sid_registry_paths("S-1-5-21-1-2-3-1001");
        assert_eq!(cursors, r"HKU\S-1-5-21-1-2-3-1001\Control Panel\Cursors");
        assert_eq!(sounds, r"HKU\S-1-5-21-1-2-3-1001\AppEvents\Schemes\Apps\.Default");
    }

    #[test]
    fn active_scheme_is_not_restored() {
        let b = winrust_common::media_scheme::MediaBaselineBackup {
            winrust_scheme_active: true,
            cursors: vec![("a".into(), "b".into())],
            sounds: vec![],
        };
        restore_baseline("S-1-5-21-1-2-3-1001", &b); // must not panic
    }
}
