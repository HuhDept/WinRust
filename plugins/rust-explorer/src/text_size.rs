//! Folder labels follow Accessibility > Text size, independently of monitor DPI and desktop icon labels.
use crate::compact::Spacing;
use std::cell::Cell;

thread_local! { static PERCENT: Cell<i32> = const { Cell::new(100) }; }

pub(crate) fn reload() -> bool {
    let value = winrust_common::reg::get_dword(r"HKCU\Software\Microsoft\Accessibility", "TextScaleFactor");
    let percent = value.unwrap_or(100).clamp(100, 225) as i32;
    PERCENT.replace(percent) != percent
}

/// The font helpers apply monitor DPI afterwards.
pub(crate) fn dip(base: i32) -> i32 { (base * PERCENT.get() + 50) / 100 }

// Reserve a line including leading, using the existing padding before making rows taller.
fn line(base: i32) -> i32 { (dip(base) * 4 + 2) / 3 }
pub(crate) fn edit_height() -> i32 { 20.max(line(14) + 1) }

pub(crate) fn spacing(mut s: Spacing) -> Spacing {
    if PERCENT.get() == 100 { return s; }
    s.details_row_h = s.details_row_h.max(edit_height() + 8);
    s.nav_head = s.nav_head.max(6 + line(12));
    s.nav_row = s.nav_row.max(line(13) + 4);
    // The title is centred in nav_row. Keep the usage bar below it and the free-space label below the bar.
    s.nav_bar = s.nav_bar.max((s.nav_row + line(13) + 1) / 2 + 1);
    s.nav_drive = s.nav_drive.max(s.nav_bar + 4 + 1 + line(11) + 2);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn larger_labels_fit_both_densities_without_scaling_icon_gaps() {
        let old = PERCENT.get();
        for base in [crate::compact::NORMAL, crate::compact::COMPACT_SPACING] {
            for percent in [125, 160, 225] {
                PERCENT.set(percent);
                let s = spacing(base);
                if percent == 160 { assert_eq!((dip(14), dip(13)), (22, 21)); }
                assert!(s.details_row_h - 8 >= edit_height());
                assert!(s.nav_head - 6 >= line(12));
                assert!(2 * s.nav_bar > s.nav_row + line(13));
                assert!(s.nav_drive - s.nav_bar - 7 >= line(11));
                assert_eq!((s.grid_gap_x, s.grid_gap_y), (base.grid_gap_x, base.grid_gap_y));
            }
            PERCENT.set(100);
            assert_eq!(spacing(base), base);
        }
        PERCENT.set(old);
    }
}
