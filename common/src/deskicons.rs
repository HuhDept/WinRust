//! The desktop icons of Windows' Personalization -> Themes -> "Desktop icon settings" dialog: shown or hidden per
//! namespace item through `HKCU\...\Explorer\HideDesktopIcons\NewStartPanel` (with `HKLM` fallback and Group Policy
//! `Policies\NonEnum` override). The dialog writes `1` for hidden and `0` for shown. When a value is absent Windows
//! uses per-icon defaults: only the Recycle Bin is shown on a fresh profile, the other four are hidden. WinRust's
//! desktop and settings follow the same values and defaults.

/// The key as `winrust_common::reg` wants it (root first).
pub const REG_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel";
/// Machine-wide default key when the per-user value is absent.
pub const MACHINE_REG_KEY: &str = r"HKLM\Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel";
/// Per-user Group Policy `NonEnum` key (`1` forces the namespace icon hidden on the desktop).
pub const POLICY_USER_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Policies\NonEnum";
/// Machine-wide Group Policy `NonEnum` key (`1` forces the namespace icon hidden on the desktop).
pub const POLICY_MACHINE_KEY: &str = r"HKLM\Software\Microsoft\Windows\CurrentVersion\Policies\NonEnum";
/// The same key without the root, for a read or write through an already-known `HKEY_CURRENT_USER`.
pub const SETTINGS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel";

pub const THIS_PC: &str = "{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
pub const RECYCLE_BIN: &str = "{645FF040-5081-101B-9F08-00AA002F954E}";
/// "用户的文件": the user's home folder as the dialog's checkbox knows it.
pub const USERS_FILES: &str = "{59031A47-3F72-44A7-89C5-5595FE6B30EE}";
/// Windows 11's desktop Control Panel icon (the old `{21EC2020-…}` is gone from modern systems).
pub const CONTROL_PANEL: &str = "{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}";
/// The desktop Network icon on Windows 8 and newer.
pub const NETWORK: &str = "{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}";

/// Windows' default while the value is absent from `NewStartPanel`: only the Recycle Bin is shown on a fresh profile;
/// This PC, User's Files, Control Panel and Network start hidden until explicitly enabled.
pub fn default_hidden(clsid: &str) -> bool { clsid != RECYCLE_BIN }

/// Pure rule of the key: an explicit `1` hides and `0` shows, regardless of the default. An absent value follows the
/// icon's Windows default (`default_hidden`).
pub fn value_hides(v: Option<u32>, default_hidden: bool) -> bool {
    match v {
        Some(value) => value == 1,
        None => default_hidden,
    }
}

/// True when Group Policy (`Policies\NonEnum` == 1 in HKCU or HKLM) forces this desktop icon hidden.
pub fn forced_hidden_by_policy(hkcu_policy: Option<u32>, hklm_policy: Option<u32>) -> bool {
    hkcu_policy == Some(1) || hklm_policy == Some(1)
}

/// Pure effective-visibility rule combining Group Policy (`Policies\NonEnum`), per-user `HKCU`, machine `HKLM`,
/// and Windows' per-icon absent default.
pub fn effective_hidden(
    hkcu_hide: Option<u32>,
    hklm_hide: Option<u32>,
    hkcu_policy: Option<u32>,
    hklm_policy: Option<u32>,
    default_hidden: bool,
) -> bool {
    if forced_hidden_by_policy(hkcu_policy, hklm_policy) {
        return true;
    }
    value_hides(hkcu_hide.or(hklm_hide), default_hidden)
}

/// DWORD to write to `HKCU\...\HideDesktopIcons\NewStartPanel` when toggling (`shown = true` -> `Some(1)` to hide,
/// `shown = false` -> `Some(0)` to show), or `None` when Group Policy forces the icon hidden.
pub fn toggle_hide_dword(shown: bool, forced_by_policy: bool) -> Option<u32> {
    if forced_by_policy { None } else { Some(u32::from(shown)) }
}

/// Whether Group Policy (`Policies\NonEnum`) currently forces this desktop icon hidden.
pub fn forced_hidden(clsid: &str) -> bool {
    forced_hidden_by_policy(
        crate::reg::get_dword(POLICY_USER_KEY, clsid),
        crate::reg::get_dword(POLICY_MACHINE_KEY, clsid),
    )
}

/// Whether this desktop icon is hidden, honoring Group Policy, HKCU, HKLM, and Windows' per-icon absent default.
pub fn hidden(clsid: &str) -> bool {
    effective_hidden(
        crate::reg::get_dword(REG_KEY, clsid),
        crate::reg::get_dword(MACHINE_REG_KEY, clsid),
        crate::reg::get_dword(POLICY_USER_KEY, clsid),
        crate::reg::get_dword(POLICY_MACHINE_KEY, clsid),
        default_hidden(clsid),
    )
}

/// Shows or hides the icon the way the dialog does: an explicit `0` for shown, `1` for hidden.
/// Returns `false` without writing when Group Policy forces the icon hidden.
pub fn set_shown(clsid: &str, shown: bool) -> bool {
    if forced_hidden(clsid) { return false; }
    crate::reg::set_dword(REG_KEY, clsid, u32::from(!shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_hides_and_missing_values_follow_the_per_icon_windows_default() {
        // Explicit values written by the Windows dialog override the default for every icon.
        for default_hidden in [false, true] {
            assert!(!value_hides(Some(0), default_hidden));
            assert!(value_hides(Some(1), default_hidden));
            assert!(!value_hides(Some(2), default_hidden));
            assert_eq!(value_hides(None, default_hidden), default_hidden);
        }
        // On a fresh profile only the Recycle Bin is shown; the other four start hidden.
        assert!(!default_hidden(RECYCLE_BIN));
        let names = [THIS_PC, RECYCLE_BIN, USERS_FILES, CONTROL_PANEL, NETWORK];
        for clsid in names {
            assert_eq!(default_hidden(clsid), clsid != RECYCLE_BIN, "{clsid}");
            assert_eq!(value_hides(None, default_hidden(clsid)), clsid != RECYCLE_BIN, "{clsid}");
        }
        assert_eq!(names.len(), 5);
        for a in 0..names.len() {
            for b in (a + 1)..names.len() {
                assert_ne!(names[a], names[b]);
            }
        }
        assert!(names.iter().all(|n| n.starts_with('{') && n.ends_with('}') && n.len() == 38)); // {8-4-4-12}
    }

    #[test]
    fn effective_hidden_covers_hklm_and_policy_precedence() {
        let vals = [None, Some(0), Some(1), Some(2)];
        for default_hidden in [false, true] {
            for hkcu_hide in vals {
                for hklm_hide in vals {
                    for hkcu_pol in vals {
                        for hklm_pol in vals {
                            let expected = if hkcu_pol == Some(1) || hklm_pol == Some(1) {
                                true
                            } else {
                                value_hides(hkcu_hide.or(hklm_hide), default_hidden)
                            };
                            assert_eq!(
                                effective_hidden(hkcu_hide, hklm_hide, hkcu_pol, hklm_pol, default_hidden),
                                expected,
                                "hkcu_hide={hkcu_hide:?} hklm_hide={hklm_hide:?} hkcu_pol={hkcu_pol:?} hklm_pol={hklm_pol:?} default={default_hidden}"
                            );
                        }
                    }
                }
            }
        }
        // HKLM applies when HKCU is absent; HKCU overrides HKLM in both directions.
        assert!(effective_hidden(None, Some(1), None, None, false));
        assert!(!effective_hidden(None, Some(0), None, None, true));
        assert!(!effective_hidden(Some(0), Some(1), None, None, false));
        assert!(effective_hidden(Some(1), Some(0), None, None, false));
        // Group Policy NonEnum == 1 overrides explicit HKCU == 0 and HKLM == 0.
        assert!(effective_hidden(Some(0), Some(0), Some(1), None, false));
        assert!(effective_hidden(Some(0), Some(0), None, Some(1), false));
        assert!(!effective_hidden(Some(0), Some(0), Some(0), Some(0), true));
        assert!(!forced_hidden_by_policy(None, None));
        assert!(!forced_hidden_by_policy(Some(0), Some(0)));
        assert!(forced_hidden_by_policy(Some(1), None));
        assert!(forced_hidden_by_policy(None, Some(1)));
    }

    #[test]
    fn toggle_hide_dword_flips_visibility_and_blocks_under_policy() {
        assert_eq!(toggle_hide_dword(true, false), Some(1));
        assert_eq!(toggle_hide_dword(false, false), Some(0));
        assert_eq!(toggle_hide_dword(false, true), None);
        assert_eq!(toggle_hide_dword(true, true), None);
    }
}
