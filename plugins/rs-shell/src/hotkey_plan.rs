//! Actual RegisterHotKey ownership and stale queued messages, independent of Win32 calls.

/// Default Win+E is not ours after the user turns off Explorer replacement; explicit remaps and NONE are unchanged.
pub(super) fn effective_files(configured: u32, default: u32, replacement_off: bool) -> u32 {
    if replacement_off && configured == default { 0 } else { configured }
}

/// `applied` and `want` are packed Shortcuts: zero means no registration. A failed release leaves the old binding
/// pending; a successful release followed by a failed registration leaves *no* binding, so that switching back to
/// the old key still registers it. A disabled binding never calls `register`, including retry ticks (#5530).
pub(super) fn reconcile(applied: u32, want: u32, release: impl FnOnce() -> bool, register: impl FnOnce() -> bool) -> u32 {
    if applied == want { return applied; }
    if applied != 0 && !release() { return applied; }
    if want != 0 && register() { want } else { 0 }
}

/// Win32 WM_HOTKEY carries the registered chord in lParam, not only the slot ID. Reject an event for an old or
/// disabled binding even if its ID is still the same. MOD_NOREPEAT is not part of the modifier chord.
pub(super) fn current_message(applied: u32, want: u32, lp: u32) -> bool {
    let chord = ((lp & 0xF) << 16) | (lp >> 16);
    want != 0 && applied == want && chord == want
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIN_E: u32 = (8 << 16) | b'E' as u32;
    const CUSTOM: u32 = (3 << 16) | b'E' as u32;
    const WIN_D: u32 = (8 << 16) | b'D' as u32;
    const fn message(chord: u32) -> u32 { (chord << 16) | (chord >> 16) }

    #[test]
    fn disabled_default_yields_but_explicit_remap_still_works() {
        assert_eq!(effective_files(WIN_E, WIN_E, false), WIN_E);
        assert_eq!(effective_files(WIN_E, WIN_E, true), 0);
        assert_eq!(effective_files(CUSTOM, WIN_E, true), CUSTOM);
        assert_eq!(effective_files(0, WIN_E, false), 0);
        assert_eq!(effective_files(0, WIN_E, true), 0);
    }

    #[test]
    fn pending_registration_stays_pending_but_disabling_never_regrabs() {
        let mut applied = 0;
        // Another file manager owns Win+E. A retry while still enabled is appropriate (#1829).
        for _ in 0..3 {
            applied = reconcile(applied, WIN_E, || panic!("no registration to release"), || false);
            assert_eq!(applied, 0);
        }
        // Turn off, then the other program releases Win+E. Repeated retries must leave the chord free.
        for _ in 0..3 {
            applied = reconcile(applied, 0, || panic!("nothing to release"), || panic!("disabled must not register"));
            assert_eq!(applied, 0);
        }
        // Only the user's explicit re-enable tries the now-free key again.
        applied = reconcile(applied, WIN_E, || panic!("nothing to release"), || true);
        assert_eq!(applied, WIN_E);
        assert_eq!(reconcile(applied, WIN_E, || panic!("unchanged"), || panic!("unchanged")), WIN_E);
    }

    #[test]
    fn disabling_an_owned_key_retries_a_failed_release_without_registering() {
        let applied = reconcile(WIN_E, 0, || false, || panic!("disabled must not register"));
        assert_eq!(applied, WIN_E); // old release did not succeed, keep retrying
        assert!(!current_message(applied, 0, message(WIN_E)));
        let applied = reconcile(applied, 0, || true, || panic!("disabled must not register"));
        assert_eq!(applied, 0);
        assert_eq!(reconcile(applied, 0, || panic!("already free"), || panic!("disabled")), 0);
    }

    #[test]
    fn failed_remap_does_not_remember_the_released_chord() {
        let applied = reconcile(WIN_E, CUSTOM, || true, || false);
        assert_eq!(applied, 0);
        assert!(!current_message(applied, CUSTOM, message(WIN_E)));
        assert_eq!(reconcile(applied, WIN_E, || panic!("already free"), || true), WIN_E);
    }

    #[test]
    fn queued_messages_must_match_current_registration_and_config() {
        assert!(current_message(WIN_E, WIN_E, message(WIN_E)));
        assert!(current_message(WIN_E, WIN_E, message(WIN_E) | 0x4000));
        assert!(!current_message(WIN_E, 0, message(WIN_E)));
        assert!(!current_message(0, WIN_E, message(WIN_E)));
        assert!(!current_message(CUSTOM, CUSTOM, message(WIN_E)));
        assert!(!current_message(WIN_E, CUSTOM, message(WIN_E)));
        assert!(!current_message(WIN_E, WIN_E, message(WIN_D)));
        assert!(current_message(CUSTOM, CUSTOM, message(CUSTOM)));
    }
}
