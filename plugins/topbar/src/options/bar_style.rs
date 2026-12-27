//! Style-dependent bar flags, Start layout choices and bar metrics.

use super::*;

/// Windows 7 look family: taskbar buttons are labeled by default, a two-column Start menu and a
/// taskbar with its tools behind one dropdown.
pub(crate) fn win7() -> bool {
    style().is_win7()
}

/// The Aero look of the Windows 7 style: a glass bar, a round Start orb and a tile under each running app. The
/// Win7 dark style has the same taskbar and Start menu without them.
pub(crate) fn win7_aero() -> bool {
    style() == Style::Win7
}

/// Windows 7 two-column Start menu: always on in the Windows 7 style, or opt-in on any other style.
pub(crate) fn start_win7() -> bool { start_win7_of(win7(), opt(Opt::StartWin7)) }
pub(crate) fn start_win7_of(style_win7: bool, opt_val: u32) -> bool { style_win7 || opt_val != 0 }
/// macOS Start layout: active in the macOS style unless the Windows 7 Start menu is enabled.
pub(crate) fn start_mac() -> bool { start_mac_of(mac(), start_win7()) }
pub(crate) fn start_mac_of(is_mac: bool, is_win7: bool) -> bool { is_mac && !is_win7 }

/// Whether the Settings gear shows at the bar's left end. The Windows 7 style keeps it in the tools dropdown.
pub(crate) fn gear_on_bar() -> bool {
    opt(Opt::NoGear) == 0 && !win7()
}

/// Bar button width limits in bar pixels for the current style and bar size: (smallest compact, largest compact,
/// largest labeled). The Windows 7 style is slimmer, so more of the taskbar fits on one row.
pub(crate) fn bar_button_limits() -> (i32, i32, i32) {
    let s = i18n::style::bar_size() as usize % 4;
    if win7() {
        (sc(14), sc(36 + [-4, 0, 6, -8][s]), sc(124 + [-12, 0, 16, -20][s]))
    } else {
        (sc(16), sc(44 + [-6, 0, 8, -12][s] + spacing_delta()), sc(160 + [-12, 0, 20, -24][s]))
    }
}

/// Gap between the bar's app buttons.
pub(crate) fn bar_gap() -> i32 {
    sc(if side_titles() { 2 } else if win7() { 3 } else { 4 })
}

/// Horizontal app buttons are labeled for never-combine or Win7, unless the Win7-only icon preference is on.
pub(crate) fn show_labels() -> bool {
    show_labels_for(vert())
}

pub(crate) fn show_labels_for(vertical: bool) -> bool {
    show_labels_of(uncombine(), win7(), vertical, opt(Opt::Win7IconOnly) != 0)
}

fn show_labels_of(uncombined: bool, win7_style: bool, vertical: bool, win7_icons_only: bool) -> bool {
    !vertical && (uncombined || win7_style) && !(win7_style && win7_icons_only)
}

/// The width the show-desktop strip at the bar's right end takes in logical px (12 like Windows 7's own).
pub(crate) fn showdesk_w() -> i32 {
    12
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win7_icon_only_is_opt_in_and_does_not_change_other_styles_or_grouping() {
        for uncombined in [false, true] {
            assert!(show_labels_of(uncombined, true, false, false));
            assert!(!show_labels_of(uncombined, true, false, true));
            assert_eq!(show_labels_of(uncombined, false, false, true), uncombined);
            assert_eq!(show_labels_of(uncombined, false, false, false), uncombined);
            for win7_style in [false, true] {
                for icons_only in [false, true] {
                    assert!(!show_labels_of(uncombined, win7_style, true, icons_only));
                }
            }
        }
    }

    #[test]
    fn start_win7_is_on_for_win7_style_or_opt() {
        assert!(!start_win7_of(false, 0));
        assert!(start_win7_of(false, 1));
        assert!(start_win7_of(true, 0));
        assert!(start_win7_of(true, 1));
    }

    #[test]
    fn start_mac_yields_to_win7_start() {
        assert!(!start_mac_of(false, false));
        assert!(!start_mac_of(false, true));
        assert!(start_mac_of(true, false));
        assert!(!start_mac_of(true, true));
    }
}
