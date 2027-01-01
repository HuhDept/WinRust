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

type SetAutoRotation = unsafe extern "system" fn(i32) -> i32;

/// Resolve the live-shell call once, from System32 only. The module stays loaded
/// for the process lifetime; the export pointer is cached in the OnceLock.
fn set_auto_rotation() -> Option<SetAutoRotation> {
    use std::sync::OnceLock;
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    static SET: OnceLock<Option<SetAutoRotation>> = OnceLock::new();
    *SET.get_or_init(|| {
        let lib = winrust_common::load_system_dll("win32u.dll");
        if lib.is_null() {
            return None;
        }
        // SAFETY: GetProcAddress only reads the module name table; the pointer is
        // checked for null and converted to NtUserSetAutoRotation's BOOL(BOOL) signature.
        let f = unsafe { GetProcAddress(lib, c"NtUserSetAutoRotation".as_ptr().cast()) }?;
        Some(unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, SetAutoRotation>(f)
        })
    })
}

/// Ask the shell to apply rotation lock live. The registry alone is not enough:
/// win32k keeps the active state and updates the key itself. Returns None when
/// the export is absent so the caller can fall back to the registry values.
fn apply_live(locked: bool) -> Option<bool> {
    let set = set_auto_rotation()?;
    Some(unsafe { set(i32::from(!locked)) } != 0)
}

/// Set rotation lock; false when Windows did not accept the value.
pub fn set_rotation_lock(locked: bool) -> bool {
    if let Some(ok) = apply_live(locked) {
        return ok;
    }
    let value = u32::from(!locked);
    winrust_common::reg::set_dword(KEY, ENABLE, value)
        && winrust_common::reg::set_dword(KEY, "SlateEnable", value)
}

/// Flip rotation lock; false when Windows did not accept the value.
pub fn toggle_rotation_lock() -> bool {
    set_rotation_lock(!rotation_lock())
}
