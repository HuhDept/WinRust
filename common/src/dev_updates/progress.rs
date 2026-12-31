//! Translate the shared progress file at display time, in the reader's language.
use crate::tr;

pub fn progress_label(stage: &str) -> &str {
    match stage {
        "Verifying signed manifest…" => tr!("common_lib.verifying_signed_manifest"),
        "Downloading signed developer build…" => tr!("common_lib.downloading_signed_developer_build"),
        "Validating embedded build identity…" => tr!("common_lib.validating_embedded_build_identity"),
        "Re-verifying GitHub Actions metadata…" => tr!("common_lib.re_verifying_github_actions_metadata"),
        "Verifying and extracting archive…" => tr!("common_lib.verifying_and_extracting_archive"),
        "Waiting for explicit confirmation…" => tr!("common_lib.waiting_for_explicit_confirmation"),
        "Installing WinRust.exe…" => tr!("common_lib.installing_winrust_exe"),
        "Refreshing installed plugins…" => tr!("common_lib.refreshing_installed_plugins"),
        "Download interrupted" => tr!("common_lib.download_interrupted"),
        "Previous developer installation was interrupted" => tr!("common_lib.previous_developer_installation_was_inte"),
        "Installation ended unexpectedly" => tr!("common_lib.installation_ended_unexpectedly"),
        "Complete" => tr!("common_lib.complete"),
        "Canceled" => tr!("common_lib.canceled"),
        "Failed" => tr!("common_lib.failed"),
        "Rolled back cleanly" => tr!("common_lib.rolled_back_cleanly"),
        "Plugin refresh pending — retry required" => tr!("common_lib.plugin_refresh_pending_retry_required"),
        "Rollback incomplete — retry plugin refresh" => tr!("common_lib.rollback_incomplete_retry_plugin_refresh"),
        "Up to date" => tr!("common_lib.already_on_the_latest_developer_build"),
        "Plugin refresh pending" => tr!("common_lib.plugin_refresh_pending"),
        other => other,
    }
}
