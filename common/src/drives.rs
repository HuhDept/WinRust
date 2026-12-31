//! The drives of This PC: names, kinds, capacity and icons.
use crate::tr;
use std::{ptr, sync::Mutex};
use windows_sys::Win32::{Storage::FileSystem::FILE_ATTRIBUTE_NORMAL, UI::Shell::*};

/// `cap`: (free, total) bytes; `sys`: the row's icon in the system image list (the drive's own, else the stock one), -1 = none
#[derive(Clone, PartialEq, Eq)]
pub struct Drive { pub root: String, pub title: String, pub kind: &'static str, pub cap: Option<(u64, u64)>, pub icon: SHSTOCKICONID, pub sys: i32 }

fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

fn wstr(buf: &[u16]) -> String { String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]) }

fn logical_drives() -> Vec<(char, String, &'static str, SHSTOCKICONID)> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    let mut out = Vec::new();
    unsafe {
        let mask = GetLogicalDrives();
        for i in 0..26u32 {
            if mask & (1 << i) == 0 { continue; }
            let letter = (b'A' + i as u8) as char;
            let root = format!("{letter}:\\");
            let path = w(&root);
            let (kind, icon) = match GetDriveTypeW(path.as_ptr()) {
                2 => (tr!("rust_explorer.removable_drive"), SIID_DRIVEREMOVE),
                3 => (tr!("rust_explorer.local_disk"), SIID_DRIVEFIXED),
                4 => (tr!("rust_explorer.network_drive"), SIID_DRIVENET),
                5 => (tr!("rust_explorer.optical_drive"), SIID_DRIVECD),
                6 => (tr!("rust_explorer.ram_disk"), SIID_DRIVEFIXED),
                _ => continue,
            };
            out.push((letter, root, kind, icon));
        }
    }
    out
}

/// Kernel-only drive list with no disk, volume, network, or shell-drive I/O: something to show
/// at once while `inventory()` runs on a background worker.
pub fn inventory_fast() -> Vec<Drive> {
    logical_drives().into_iter().map(|(letter, root, kind, icon)| {
        let sys = stock_icon(icon);
        Drive { root, title: format!("{kind} ({letter}:)"), kind, cap: None, icon, sys }
    }).collect()
}

/// The drives in the order of their letters. Without `own_icons` a drive shows the stock icon of its kind and the shell is
/// not asked about the drive itself.
pub fn inventory(own_icons: bool) -> Vec<Drive> {
    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW;
    let mut drives = Vec::new();
    unsafe {
        for (letter, root, kind, icon) in logical_drives() {
            let path = w(&root);
            // Do not query a network share's metadata: an unavailable share can stall the UI.
            let mut label = [0u16; 64];
            let mut cap = None;
            if icon != SIID_DRIVENET && GetVolumeInformationW(path.as_ptr(), label.as_mut_ptr(), label.len() as u32,
                ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), 0) != 0
            {
                cap = capacity(&root);
            }
            let mut label = wstr(&label);
            if icon == SIID_DRIVENET {
                // the local redirector's table, not the server: a dead share answers at once (#1109)
                let (local, mut remote) = (w(&format!("{letter}:")), [0u16; 300]);
                let mut len = remote.len() as u32;
                if windows_sys::Win32::NetworkManagement::WNet::WNetGetConnectionW(local.as_ptr(), remote.as_mut_ptr(), &mut len) == 0 {
                    let remote = wstr(&remote);
                    label = share_label(&remote).or_else(|| share_title(&remote)).unwrap_or_default();
                }
            }
            let name = if label.is_empty() { kind } else { &label };
            // The drive's own icon, as Explorer shows it (Windows logo on the system drive, Google Drive, a stick's autorun icon).
            // A network drive keeps the stock icon: asking the shell about a dead share can stall the UI.
            let sys = if icon == SIID_DRIVENET || !own_icons { -1 } else { own_icon(&path) };
            let sys = if sys >= 0 { sys } else { stock_icon(icon) };
            drives.push(Drive { root, title: format!("{name} ({letter}:)"), kind, cap, icon, sys });
        }
    }
    drives
}

/// (free, total) bytes of the drive with root `root`; None when Windows cannot tell.
pub fn capacity(root: &str) -> Option<(u64, u64)> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let (mut free, mut total) = (0u64, 0u64);
    let ok = unsafe { GetDiskFreeSpaceExW(w(root).as_ptr(), &mut free, &mut total, ptr::null_mut()) };
    (ok != 0 && total > 0).then_some((free, total))
}

/// `\\server\share` as Explorer names a mapped drive: `share (\\server)`.
pub fn share_title(remote: &str) -> Option<String> {
    let (server, share) = remote.strip_prefix(r"\\")?.trim_end_matches('\\').split_once('\\')?;
    (!server.is_empty() && !share.is_empty()).then(|| format!(r"{share} (\\{server})"))
}

/// The name the user gave a mapped drive in Explorer (#1932). It is kept per share, not per letter.
fn share_label(remote: &str) -> Option<String> {
    crate::reg::get_text(&share_label_key(remote), "_LabelFromReg").filter(|l| !l.trim().is_empty())
}

/// Explorer names the share's key after its path, with `#` for each `\`: `\\nas\leo` -> `##nas#leo`.
fn share_label_key(remote: &str) -> String {
    format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\MountPoints2\{}", remote.trim_end_matches('\\').replace('\\', "#"))
}

/// The system image list's small icons, as an HIMAGELIST; 0 = Windows has none. Ask here before anything else that gives an index into it:
/// when two threads make a program's first request at once, Windows gives one of them nothing.
pub fn small_icons() -> isize {
    static LIST: Mutex<isize> = Mutex::new(0);
    let mut list = LIST.lock().unwrap_or_else(|e| e.into_inner());
    for _ in 0..3 { // the other thread may be one that does not come through here
        if *list != 0 { break; }
        let (name, mut fi): (_, SHFILEINFOW) = (w("x"), unsafe { std::mem::zeroed() });
        *list = unsafe { SHGetFileInfoW(name.as_ptr(), FILE_ATTRIBUTE_NORMAL, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES) } as isize;
    }
    *list
}

/// System image-list index of a drive root's own icon (`root` is a NUL-terminated wide string); -1 = the shell has none.
pub fn own_icon(root: &[u16]) -> i32 {
    small_icons();
    let mut fi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let ok = unsafe { SHGetFileInfoW(root.as_ptr(), 0, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_SMALLICON) };
    if ok != 0 { fi.iIcon } else { -1 }
}

/// System image-list index of a stock icon; -1 = none.
pub fn stock_icon(id: SHSTOCKICONID) -> i32 {
    small_icons();
    let mut info = SHSTOCKICONINFO { cbSize: size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
    if unsafe { SHGetStockIconInfo(id, SHGSI_SYSICONINDEX, &mut info) } >= 0 { info.iSysImageIndex } else { -1 }
}

#[cfg(test)]
mod tests {
    #[test]
    fn threads_that_ask_at_once_all_get_the_icons() {
        let all: Vec<isize> = (0..4).map(|_| std::thread::spawn(super::small_icons)).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap()).collect();
        assert!(all[0] != 0 && all.iter().all(|&l| l == all[0]), "{all:?}");
    }

    #[test]
    fn a_mapped_drive_is_named_like_in_explorer() {
        assert_eq!(super::share_title(r"\\nas\leo").as_deref(), Some(r"leo (\\nas)"));
        assert_eq!(super::share_title(r"\\nas"), None);
    }

    #[test]
    fn a_share_s_own_name_is_read_from_its_key() {
        for remote in [r"\\nas\leo", r"\\nas\leo\"] {
            assert!(super::share_label_key(remote).ends_with(r"\Explorer\MountPoints2\##nas#leo"));
        }
        assert!(super::share_label_key(r"\\nas\leo\photos").ends_with(r"\##nas#leo#photos"));
    }
}
