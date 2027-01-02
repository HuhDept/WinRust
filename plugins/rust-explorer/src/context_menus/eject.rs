//! Direct "Eject" action for mounted virtual disks (VHD/VHDX), ISO/optical drives, and removable drives.
use crate::*;
use std::{
    mem::size_of,
    sync::atomic::{AtomicU64, Ordering::Relaxed},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDriveTypeW, OPEN_EXISTING},
    System::{
        IO::DeviceIoControl,
        Ioctl::{
            IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR,
            STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
        },
    },
    UI::Shell::SEE_MASK_NOASYNC,
};

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_CDROM: u32 = 5;
const BUS_TYPE_VIRTUAL: u32 = 0x0E;
const BUS_TYPE_FILE_BACKED_VIRTUAL: u32 = 0x0F;
const WM_UI_REFRESH: usize = 7; // handlers/mod.rs: refresh drives/nav and reload folder

static DRIVE_MASKS: AtomicU64 = AtomicU64::new(0); // high 32 bits = probed, low 32 bits = ejectable

pub(crate) fn label() -> &'static str {
    tr!("rust_explorer.eject")
}

/// Returns the uppercase ASCII drive letter when `path` is a drive root (`E:\`, `e:`, `\\?\E:\`).
fn drive_root_letter(path: &Path) -> Option<char> {
    let raw = path.to_str()?;
    let trimmed = raw.strip_prefix(r"\\?\").unwrap_or(raw);
    let b = trimmed.as_bytes();
    let letter = b.first().copied().filter(u8::is_ascii_alphabetic)?;
    if b.get(1) != Some(&b':') { return None; }
    match b.get(2..) {
        Some([]) | Some([b'\\']) | Some([b'/']) => Some((letter as char).to_ascii_uppercase()),
        _ => None,
    }
}

/// Pure predicate: optical (`DRIVE_CDROM`), removable (`DRIVE_REMOVABLE`), and virtual-bus fixed disks (VHD/VHDX).
fn is_ejectable_drive_with(drive_type: u32, bus_type: Option<u32>) -> bool {
    match drive_type {
        DRIVE_CDROM | DRIVE_REMOVABLE => true,
        DRIVE_FIXED => matches!(bus_type, Some(BUS_TYPE_VIRTUAL | BUS_TYPE_FILE_BACKED_VIRTUAL)),
        _ => false,
    }
}

fn query_storage_bus_type(letter: char) -> Option<u32> {
    struct HandleGuard(windows_sys::Win32::Foundation::HANDLE);
    impl Drop for HandleGuard {
        fn drop(&mut self) { unsafe { CloseHandle(self.0); } }
    }
    let dev = w(&format!(r"\\.\{letter}:"));
    let handle = unsafe {
        CreateFileW(dev.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, ptr::null(), OPEN_EXISTING, 0, ptr::null_mut())
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() { return None; }
    let _guard = HandleGuard(handle);
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut desc: STORAGE_DEVICE_DESCRIPTOR = unsafe { std::mem::zeroed() };
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&query as *const STORAGE_PROPERTY_QUERY).cast(),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            (&mut desc as *mut STORAGE_DEVICE_DESCRIPTOR).cast(),
            size_of::<STORAGE_DEVICE_DESCRIPTOR>() as u32,
            &mut returned,
            ptr::null_mut(),
        )
    };
    (ok != 0 && returned as usize >= size_of::<STORAGE_DEVICE_DESCRIPTOR>()).then_some(desc.BusType as u32)
}

/// Runs off the UI thread (during `ui::drives::drive_inventory`) to classify optical, removable, and VHD/VHDX drives.
pub(crate) fn probe_drive_ejectable(letter: char) -> bool {
    let root = w(&format!("{letter}:\\"));
    let drive_type = unsafe { GetDriveTypeW(root.as_ptr()) };
    let bus_type = (drive_type == DRIVE_FIXED).then(|| query_storage_bus_type(letter)).flatten();
    is_ejectable_drive_with(drive_type, bus_type)
}

/// Publishes the background-probed drive masks so UI-thread menu checks never block on storage I/O.
pub(crate) fn set_cached_masks(probed: u32, ejectable: u32) {
    DRIVE_MASKS.store(((probed as u64) << 32) | (ejectable as u64), Relaxed);
}

/// True when `path` is a mounted ISO/optical drive, VHD/VHDX virtual disk, or removable drive root.
/// Never performs blocking storage I/O on the UI thread.
pub(crate) fn can_eject(path: &Path) -> bool {
    let Some(letter) = drive_root_letter(path) else { return false; };
    let bit = 1u32 << (letter as u8 - b'A');
    let masks = DRIVE_MASKS.load(Relaxed);
    if ((masks >> 32) as u32) & bit != 0 {
        return (masks as u32) & bit != 0;
    }
    let root = w(&format!("{letter}:\\"));
    let drive_type = unsafe { GetDriveTypeW(root.as_ptr()) };
    is_ejectable_drive_with(drive_type, None)
}

/// Invokes the Windows Shell `"eject"` verb on a drive root off the UI thread and refreshes the window on success.
pub(crate) fn eject(h: HWND, path: &Path) {
    let Some(letter) = drive_root_letter(path) else { return; };
    let root = format!("{letter}:\\");
    let hw = h as usize;
    let _ = std::thread::Builder::new().name("rx-eject".into()).spawn(move || {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize};
        struct ComGuard(bool);
        impl Drop for ComGuard {
            fn drop(&mut self) { if self.0 { unsafe { CoUninitialize(); } } }
        }
        let com_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok() };
        let _com = ComGuard(com_ok);
        let (file, verb) = (w(&root), w("eject"));
        let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = SEE_MASK_INVOKEIDLIST | SEE_MASK_NOASYNC;
        sei.hwnd = ptr::null_mut();
        sei.lpVerb = verb.as_ptr();
        sei.lpFile = file.as_ptr();
        sei.nShow = SW_SHOWNORMAL;
        let ok = unsafe { ShellExecuteExW(&mut sei) };
        let hwnd = hw as HWND;
        if ok != 0 && !hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0 {
            unsafe { PostMessageW(hwnd, wm::WM_UI, WM_UI_REFRESH, 0); }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_drive_roots() {
        assert_eq!(drive_root_letter(Path::new(r"E:\")), Some('E'));
        assert_eq!(drive_root_letter(Path::new("e:")), Some('E'));
        assert_eq!(drive_root_letter(Path::new("d:/")), Some('D'));
        assert_eq!(drive_root_letter(Path::new(r"\\?\F:\")), Some('F'));
        assert_eq!(drive_root_letter(Path::new(r"E:\Folder")), None);
        assert_eq!(drive_root_letter(Path::new(r"\\server\share")), None);
        assert_eq!(drive_root_letter(Path::new("relative")), None);
    }

    #[test]
    fn classifies_ejectable_drive_types() {
        assert!(is_ejectable_drive_with(DRIVE_CDROM, None));
        assert!(is_ejectable_drive_with(DRIVE_REMOVABLE, None));
        assert!(is_ejectable_drive_with(DRIVE_FIXED, Some(BUS_TYPE_VIRTUAL)));
        assert!(is_ejectable_drive_with(DRIVE_FIXED, Some(BUS_TYPE_FILE_BACKED_VIRTUAL)));
        assert!(!is_ejectable_drive_with(DRIVE_FIXED, Some(0x11))); // NVMe
        assert!(!is_ejectable_drive_with(DRIVE_FIXED, None));
        assert!(!is_ejectable_drive_with(4, None)); // DRIVE_REMOTE
    }
}
