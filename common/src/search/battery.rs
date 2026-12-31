//! "Pause indexing on battery" (#4667): a switch in the rust-search component's settings, off by default. In HKLM, where
//! only an administrator writes, so the SYSTEM service can read it before anyone signs in.

/// The key, as `winrust_common::reg` wants it.
pub const BATTERY_KEY: &str = r"HKLM\SOFTWARE\plugin-launcher";
/// The same key below HKEY_LOCAL_MACHINE.
pub const BATTERY_SUBKEY: &str = r"SOFTWARE\plugin-launcher";
pub const BATTERY_VAL: &str = "PauseIndexingOnBattery";

pub fn pause_on_battery() -> bool {
    crate::reg::get_dword(BATTERY_KEY, BATTERY_VAL) == Some(1)
}
