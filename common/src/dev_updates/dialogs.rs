//! Shared localized themed dialog specs for Developer Updates (Settings + standalone Updater).
use crate::dialog::{BTN_CANCEL, BTN_PRIMARY, BTN_SECONDARY, ButtonLayout, DialogButton, DialogSpec, Tone};
use crate::{tr, trf};

pub fn enable_dev_spec() -> DialogSpec {
    DialogSpec {
        title: "WinRust".into(),
        brand: "WinRust".into(),
        heading: tr!("common_lib.enable_developer_builds").into(),
        body: tr!("common_lib.developer_builds_include_the_latest_chan").into(),
        bullets: vec![
            tr!("common_lib.builds_may_be_unstable_or_contain_regres").into(),
            tr!("common_lib.artifacts_lack_stable_publisher_signatur").into(),
            tr!("common_lib.downloading_requires_git_for_windows_git").into(),
        ],
        icon: "\u{E7BA}",
        icon_tone: Tone::Warn,
        layout: ButtonLayout::Row,
        default_id: BTN_CANCEL,
        buttons: vec![
            DialogButton::new(BTN_PRIMARY, tr!("common_lib.enable_developer_builds_2"), Some(Tone::Warn)),
            DialogButton::new(BTN_CANCEL, tr!("common_lib.cancel"), None),
        ],
    }
}

pub fn stable_restore_spec(stable_ver: &str) -> DialogSpec {
    DialogSpec {
        title: "WinRust".into(),
        brand: "WinRust".into(),
        heading: tr!("common_lib.switch_back_to_stable").into(),
        body: tr!("common_lib.a_developer_build_is_currently_installed").into(),
        bullets: Vec::new(),
        icon: "\u{E72C}",
        icon_tone: Tone::Accent,
        layout: ButtonLayout::Stacked,
        default_id: BTN_CANCEL,
        buttons: vec![
            DialogButton::with_subtitle(
                BTN_PRIMARY,
                trf!("common_lib.install_latest_stable_now", stable_ver = stable_ver),
                tr!("common_lib.verified_with_winrust_publisher_signatur"),
                Some(Tone::Accent),
            ),
            DialogButton::with_subtitle(
                BTN_SECONDARY,
                tr!("common_lib.keep_current_build_until_the_next_stable"),
                tr!("common_lib.pauses_developer_checks_until_a_newer_st"),
                None,
            ),
            DialogButton::with_subtitle(
                BTN_CANCEL,
                tr!("common_lib.cancel"),
                tr!("common_lib.stay_on_the_developer_builds_channel"),
                None,
            ),
        ],
    }
}

pub fn gcm_signin_spec() -> DialogSpec {
    DialogSpec {
        title: "WinRust".into(),
        brand: "WinRust".into(),
        heading: tr!("common_lib.sign_in_to_github").into(),
        body: tr!("common_lib.git_credential_manager_needs_browser_sig").into(),
        bullets: vec![
            tr!("common_lib.your_credentials_stay_in_git_credential").into(),
            tr!("common_lib.canceling_leaves_your_current_installati").into(),
        ],
        icon: "\u{E72E}",
        icon_tone: Tone::Accent,
        layout: ButtonLayout::Row,
        default_id: BTN_CANCEL,
        buttons: vec![
            DialogButton::new(BTN_PRIMARY, tr!("common_lib.sign_in_with_browser"), Some(Tone::Accent)),
            DialogButton::new(BTN_CANCEL, tr!("common_lib.cancel"), None),
        ],
    }
}

pub fn gcm_missing_spec(git_missing: bool) -> DialogSpec {
    DialogSpec {
        title: "WinRust".into(),
        brand: "WinRust".into(),
        heading: if git_missing {
            tr!("common_lib.git_for_windows_required").into()
        } else {
            tr!("common_lib.git_credential_manager_required").into()
        },
        body: tr!("common_lib.downloading_developer_builds_from_github").into(),
        bullets: vec![
            tr!("common_lib.install_git_for_windows_and_keep_git_cre").into(),
            tr!("common_lib.after_installation_completes_retry_downl").into(),
        ],
        icon: "\u{E896}",
        icon_tone: Tone::Warn,
        layout: ButtonLayout::Row,
        default_id: BTN_CANCEL,
        buttons: vec![
            DialogButton::new(BTN_PRIMARY, tr!("common_lib.download_git_for_windows"), Some(Tone::Accent)),
            DialogButton::new(BTN_CANCEL, tr!("common_lib.close"), None),
        ],
    }
}

pub fn unsigned_install_spec(short_sha: &str, run_number: u64, sha256_short: &str) -> DialogSpec {
    DialogSpec {
        title: "WinRust".into(),
        brand: "WinRust".into(),
        heading: trf!("common_lib.install_unsigned_build_commit", short_sha = short_sha),
        body: trf!("common_lib.build_commit_run_sha_256_does_not_carry", run_number = run_number, sha256_short = sha256_short, short_sha = short_sha),
        bullets: vec![
            tr!("common_lib.only_huhdept_winrust_repository_main_bra").into(),
            tr!("common_lib.this_confirmation_applies_only_to_this_b").into(),
        ],
        icon: "\u{E7BA}",
        icon_tone: Tone::Warn,
        layout: ButtonLayout::Row,
        default_id: BTN_CANCEL,
        buttons: vec![
            DialogButton::new(BTN_PRIMARY, tr!("common_lib.install_anyway"), Some(Tone::Warn)),
            DialogButton::new(BTN_CANCEL, tr!("common_lib.cancel"), None),
        ],
    }
}
