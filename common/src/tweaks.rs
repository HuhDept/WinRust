//! Registry groups that debloat applies and the task manager's Speed page shows.
use crate::{reg, tr};

/// Telemetry scheduled tasks (Tiny11 deletes the same ones). purge deletes them for good; debloat disables every task whose path starts
/// with one of these ("... Appraiser Exp" on newer builds).
pub const TELEMETRY_TASKS: &[&str] = &[
    r"\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser",
    r"\Microsoft\Windows\Application Experience\ProgramDataUpdater",
    r"\Microsoft\Windows\Application Experience\StartupAppTask",
    r"\Microsoft\Windows\Customer Experience Improvement Program\Consolidator",
    r"\Microsoft\Windows\Customer Experience Improvement Program\UsbCeip",
    r"\Microsoft\Windows\Customer Experience Improvement Program\KernelCeipTask",
    r"\Microsoft\Windows\Feedback\Siuf\DmClient",
    r"\Microsoft\Windows\Feedback\Siuf\DmClientOnScenarioDownload",
    r"\Microsoft\Windows\Windows Error Reporting\QueueReporting",
];

// (key, value, DWORD data, what it does). A function, not a `const`: `t!` needs the language at run time.
pub fn ntfs_regs() -> Vec<(&'static str, &'static str, u32, &'static str)> {
    vec![
        (r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem", "NtfsDisableLastAccessUpdate", 0x8000_0001, tr!("common_lib.no_last_access_time_written_on_every_rea")),
        (r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem", "NtfsDisable8dot3NameCreation", 1, tr!("common_lib.no_8_3_short_name_created_with_every_new")),
    ]
}

pub fn bg_regs() -> Vec<(&'static str, &'static str, u32, &'static str)> {
    vec![
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\AppPrivacy", "LetAppsRunInBackground", 2, tr!("common_lib.store_apps_do_not_run_in_the_background")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization", "DODownloadMode", 0, tr!("common_lib.updates_are_not_shared_with_other_pcs_ov")),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize", "StartupDelayInMSec", 0, tr!("common_lib.startup_apps_without_the_10_s_delay_afte")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows Defender\Scan", "LowCpuPriority", 1, tr!("common_lib.defender_s_scheduled_scans_at_low_cpu_pr")),
    ]
}

pub fn vbs_regs() -> Vec<(&'static str, &'static str, u32, &'static str)> {
    vec![
        (r"HKLM\SYSTEM\CurrentControlSet\Control\DeviceGuard", "EnableVirtualizationBasedSecurity", 0, tr!("common_lib.virtualization_based_security_off")),
        (r"HKLM\SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity", "Enabled", 0, tr!("common_lib.memory_integrity_hvci_off")),
    ]
}

/// Every value of the group already has the wanted data, whoever set it. False for groups that are not plain registry values.
pub fn already_set(group: &str) -> bool {
    let regs = match group {
        "ntfs" => ntfs_regs(),
        "background" => bg_regs(),
        "vbs" => vbs_regs(),
        _ => return false,
    };
    regs.iter().all(|(key, value, data, _)| reg::get_dword(&reg::user_path(key), value) == Some(*data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_without_registry_values_are_never_already_set() {
        for g in ["updaters", "defender", "dns", "", "no-such-group"] {
            assert!(!already_set(g), "{g}");
        }
    }
}
