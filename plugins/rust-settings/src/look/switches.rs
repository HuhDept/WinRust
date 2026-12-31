//! Preferences that are a yes or a no: the keeps-its-customizations switch of a preset change is in
//! `overrides_ui`; this is the one the bar reads while a window is maximized.
use crate::note;
use winrust_common::style as st;

/// Whether the bar turns opaque over a maximized window: the override when the user set one, else
/// the bar's own choice — the flag an older Settings wrote into `topbar-opaque-maximized.txt` or the
/// preset's. The bar reads the same three in the same order (topbar's `opaque_maximized_active_for`).
pub(crate) fn opaque_maximized_effective(legacy_flag: bool, resolved: bool, over: Option<bool>) -> bool {
    over.unwrap_or(legacy_flag || resolved)
}

pub(crate) fn opaque_maximized_switch() -> Option<bool> {
    let legacy = crate::topbar_opts::flag_fn::<109>().unwrap_or(false);
    let ov = st::user_overrides();
    Some(opaque_maximized_effective(legacy, st::resolved_bar().opaque_maximized, ov.opaque_maximized))
}

pub(crate) fn toggle_opaque_maximized() {
    let next = !opaque_maximized_switch().unwrap_or(false);
    if st::try_update_overrides(|o| o.opaque_maximized = Some(next)).is_err() {
        note(tr!("rust_settings.this_setting_cannot_be_written_yet_updat").to_string());
    } else {
        st::broadcast();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opaque_switch_reads_the_override_then_the_bar_and_the_legacy_flag() {
        assert!(!opaque_maximized_effective(false, false, None));
        assert!(opaque_maximized_effective(true, false, None)); // an older Settings' file still counts
        assert!(opaque_maximized_effective(false, true, None)); // the preset asks for it
        assert!(opaque_maximized_effective(false, false, Some(true)));
        assert!(!opaque_maximized_effective(true, true, Some(false))); // an explicit override wins
    }
}
