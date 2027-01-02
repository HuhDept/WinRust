//! Shared keyboard-layout ownership model for all topbar flyouts.

use super::{FLY, Kind, PASS, cal_reminders_on};

/// How an open flyout interacts with the taskbar keyboard-layout indicator and layout switching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FlyoutLangMode {
    /// Flyout accepts text input on topbar's own thread (Start, Calendar with reminders, Wi-Fi password).
    /// The bar indicator tracks topbar's thread; layout switches apply to topbar's thread.
    OwnTextInput,
    /// Interactive panel without active text input (Volume Mixer, Quick Settings, Volume, Wi-Fi list,
    /// Bluetooth, Night Light, Brightness, Tools, Calendar without reminders).
    /// The bar indicator tracks topbar's thread; layout switches also forward a best-effort request
    /// to the background app so the chosen layout carries over once the flyout closes.
    PanelSyncApp,
    /// Context menu or language picker (`Kind::Menu`).
    /// The bar indicator stays on the background app while `follow_in_picker` tracks topbar's thread.
    MenuOverlay,
}

impl FlyoutLangMode {
    /// Whether the taskbar indicator should read topbar's own thread instead of `app_window()`.
    pub(crate) fn indicator_tracks_own_thread(self) -> bool {
        matches!(self, Self::OwnTextInput | Self::PanelSyncApp)
    }

    /// Whether a layout switch while this flyout is open should also be forwarded to `app_window()`.
    pub(crate) fn forwards_to_app(self) -> bool {
        matches!(self, Self::PanelSyncApp)
    }

    /// Whether opening this flyout should seed topbar's thread layout from `app_window()`.
    pub(crate) fn syncs_from_app_on_open(self) -> bool {
        matches!(self, Self::OwnTextInput | Self::PanelSyncApp)
    }

}

/// Pure, exhaustive mapping from every `fly::Kind` (plus dynamic text-field state) to its `FlyoutLangMode`.
pub(crate) fn lang_mode_for(kind: Option<Kind>, cal_reminders: bool, wifi_password: bool) -> Option<FlyoutLangMode> {
    match kind? {
        Kind::Start => Some(FlyoutLangMode::OwnTextInput),
        Kind::Cal if cal_reminders => Some(FlyoutLangMode::OwnTextInput),
        Kind::Wifi if wifi_password => Some(FlyoutLangMode::OwnTextInput),
        Kind::Cal
        | Kind::Wifi
        | Kind::Mixer
        | Kind::Quick
        | Kind::Volume
        | Kind::Bt
        | Kind::Night
        | Kind::Brightness
        | Kind::Tools => Some(FlyoutLangMode::PanelSyncApp),
        Kind::Menu => Some(FlyoutLangMode::MenuOverlay),
    }
}

/// Current open flyout's language mode on the bar thread.
pub(crate) fn lang_mode() -> Option<FlyoutLangMode> {
    let kind = FLY.get();
    let cal_reminders = kind == Some(Kind::Cal) && cal_reminders_on();
    let wifi_password = kind == Some(Kind::Wifi) && PASS.with_borrow(|pass| pass.is_some());
    lang_mode_for(kind, cal_reminders, wifi_password)
}

/// Whether the taskbar indicator should track topbar's own thread for the currently open flyout.
pub(crate) fn indicator_tracks_own_thread() -> bool {
    lang_mode().is_some_and(FlyoutLangMode::indicator_tracks_own_thread)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_flyout_kind_maps_to_expected_language_mode() {
        assert_eq!(lang_mode_for(None, false, false), None);
        assert_eq!(lang_mode_for(Some(Kind::Start), false, false), Some(FlyoutLangMode::OwnTextInput));
        assert_eq!(lang_mode_for(Some(Kind::Cal), true, false), Some(FlyoutLangMode::OwnTextInput));
        assert_eq!(lang_mode_for(Some(Kind::Cal), false, false), Some(FlyoutLangMode::PanelSyncApp));
        assert_eq!(lang_mode_for(Some(Kind::Wifi), false, true), Some(FlyoutLangMode::OwnTextInput));
        assert_eq!(lang_mode_for(Some(Kind::Wifi), false, false), Some(FlyoutLangMode::PanelSyncApp));
        for kind in [Kind::Mixer, Kind::Quick, Kind::Volume, Kind::Bt, Kind::Night, Kind::Brightness, Kind::Tools] {
            assert_eq!(lang_mode_for(Some(kind), false, false), Some(FlyoutLangMode::PanelSyncApp), "{kind:?}");
        }
        assert_eq!(lang_mode_for(Some(Kind::Menu), false, false), Some(FlyoutLangMode::MenuOverlay));
    }

    #[test]
    fn mode_capabilities_match_design() {
        assert!(FlyoutLangMode::OwnTextInput.indicator_tracks_own_thread());
        assert!(FlyoutLangMode::OwnTextInput.syncs_from_app_on_open());
        assert!(!FlyoutLangMode::OwnTextInput.forwards_to_app());

        assert!(FlyoutLangMode::PanelSyncApp.indicator_tracks_own_thread());
        assert!(FlyoutLangMode::PanelSyncApp.syncs_from_app_on_open());
        assert!(FlyoutLangMode::PanelSyncApp.forwards_to_app());

        assert!(!FlyoutLangMode::MenuOverlay.indicator_tracks_own_thread());
        assert!(!FlyoutLangMode::MenuOverlay.syncs_from_app_on_open());
        assert!(!FlyoutLangMode::MenuOverlay.forwards_to_app());
    }
}
