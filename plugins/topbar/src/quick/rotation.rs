//! Windows rotation lock, the setting behind the quick-settings tile.
//! The shell keeps it in the machine-wide AutoRotation key: `Enable` 0 means locked.
const KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AutoRotation";
const ENABLE: &str = "Enable";
const SENSOR_PRESENT: &str = "SensorPresent";

/// True when this PC has an orientation sensor; the tile is hidden elsewhere.
pub fn rotation_supported() -> bool {
    winrust_common::reg::get_dword(KEY, SENSOR_PRESENT) == Some(1)
}

/// True while rotation is locked.
pub fn rotation_lock() -> bool {
    winrust_common::reg::get_dword(KEY, ENABLE) == Some(0)
}

/// Set rotation lock; false when Windows did not accept the value.
pub fn set_rotation_lock(locked: bool) -> bool {
    winrust_common::reg::set_dword(KEY, ENABLE, u32::from(!locked))
}

/// Flip rotation lock; false when Windows did not accept the value.
pub fn toggle_rotation_lock() -> bool {
    set_rotation_lock(!rotation_lock())
}
