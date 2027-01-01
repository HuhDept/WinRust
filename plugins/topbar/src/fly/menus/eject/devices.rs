//! The disks that can be removed safely, and removing one through the Plug and Play manager.
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Devices::DeviceAndDriverInstallation::*,
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{CreateFileW, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::IO::DeviceIoControl,
};
use windows_sys::core::GUID;

const GUID_DEVINTERFACE_DISK: GUID = GUID::from_u128(0x53f56307_b6bf_11d0_94f2_00a0c91efb8b);
const IOCTL_STORAGE_GET_DEVICE_NUMBER: u32 = 0x002D_1080;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Device {
    /// The removable node's instance id: a node number may be reused while the menu is open.
    pub(super) id: String,
    pub(super) name: String,
    pub(super) drives: Vec<char>,
}

fn text(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

fn number(node: u32, prop: u32) -> Option<u32> {
    let (mut v, mut len) = (0u32, 4u32);
    (unsafe { CM_Get_DevNode_Registry_PropertyW(node, prop, null_mut(), (&mut v as *mut u32).cast(), &mut len, 0) } == CR_SUCCESS).then_some(v)
}

fn string(node: u32, prop: u32) -> Option<String> {
    let mut buf = [0u16; 256];
    let mut len = (size_of_val(&buf) - 2) as u32;
    let ok = unsafe { CM_Get_DevNode_Registry_PropertyW(node, prop, null_mut(), buf.as_mut_ptr().cast(), &mut len, 0) } == CR_SUCCESS;
    ok.then(|| text(&buf).trim().to_string()).filter(|s| !s.is_empty())
}

fn instance_id(node: u32) -> Option<String> {
    let mut buf = [0u16; MAX_DEVICE_ID_LEN as usize + 1];
    (unsafe { CM_Get_Device_IDW(node, buf.as_mut_ptr(), MAX_DEVICE_ID_LEN, 0) } == CR_SUCCESS).then(|| text(&buf))
}

fn parent(node: u32) -> Option<u32> {
    let mut p = 0;
    (unsafe { CM_Get_Parent(&mut p, node, 0) } == CR_SUCCESS).then_some(p)
}

/// The node that is removed for `disk`: the disk itself (a card) or what it hangs on (a USB stick's USB device). The
/// search ends at a hub or at the machine's own bus, which are not the disk's to remove.
fn removable_node(disk: u32, caps: impl Fn(u32) -> u32, up: impl Fn(u32) -> Option<u32>, boundary: impl Fn(u32) -> bool) -> Option<u32> {
    let mut node = disk;
    for _ in 0..4 {
        if node != disk && boundary(node) { return None; }
        let c = caps(node);
        if c & CM_DEVCAP_REMOVABLE != 0 && c & (CM_DEVCAP_DOCKDEVICE | CM_DEVCAP_SURPRISEREMOVALOK) == 0 {
            return Some(node);
        }
        node = up(node)?;
    }
    None
}

fn is_boundary(id: &str, service: &str) -> bool {
    let bus = id.split('\\').next().unwrap_or("").to_ascii_uppercase();
    let service = service.to_ascii_lowercase();
    matches!(bus.as_str(), "PCI" | "ACPI" | "HTREE" | "ROOT") || service.starts_with("usbhub") || id.to_ascii_uppercase().starts_with(r"USB\ROOT_HUB")
}

fn boundary(node: u32) -> bool {
    is_boundary(&instance_id(node).unwrap_or_default(), &string(node, CM_DRP_SERVICE).unwrap_or_default())
}

fn disk_number(path: &[u16]) -> Option<u32> {
    unsafe {
        let h = CreateFileW(path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, null(), OPEN_EXISTING, 0, null_mut());
        if h == INVALID_HANDLE_VALUE { return None; }
        let (mut out, mut n) = ([0u32; 3], 0u32); // STORAGE_DEVICE_NUMBER: type, number, partition
        let ok = DeviceIoControl(h, IOCTL_STORAGE_GET_DEVICE_NUMBER, null(), 0, out.as_mut_ptr().cast(), 12, &mut n, null_mut());
        CloseHandle(h);
        (ok != 0 && n >= 8).then_some(out[1])
    }
}

/// (disk node, physical disk number) of every present disk.
fn disks() -> Vec<(u32, Option<u32>)> {
    let mut out = Vec::new();
    unsafe {
        let set = SetupDiGetClassDevsW(&GUID_DEVINTERFACE_DISK, null(), null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if set == 0 || set == -1 { return out; }
        for i in 0.. {
            let mut face: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            face.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(set, null(), &GUID_DEVINTERFACE_DISK, i, &mut face) == 0 { break; }
            let mut info: SP_DEVINFO_DATA = std::mem::zeroed();
            info.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            let mut buf = vec![0u64; 256];
            let detail = buf.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &face, detail, (buf.len() * 8) as u32, null_mut(), &mut info) == 0 { continue; }
            let path = std::slice::from_raw_parts(buf.as_ptr().cast::<u16>().add(2), buf.len() * 4 - 3);
            out.push((info.DevInst, disk_number(path)));
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    out
}

/// The drives on each physical disk.
fn letters() -> Vec<(char, Vec<u32>)> {
    winrust_common::search::drive_letters().into_iter()
        .filter_map(|d| winrust_common::storage::volume_physical_disks(d).ok().map(|v| (d, v)))
        .collect()
}

/// The removable disks, one entry per device that is removed as a whole. Never the one Windows runs from.
pub(super) fn list() -> Vec<Device> {
    let found: Vec<(u32, u32, Option<u32>)> = disks().into_iter()
        .filter_map(|(disk, n)| removable_node(disk, |d| number(d, CM_DRP_CAPABILITIES).unwrap_or(0), parent, boundary).map(|r| (r, disk, n)))
        .collect();
    if found.is_empty() { return Vec::new(); }
    let letters = letters();
    let system = winrust_common::launch::windows_dir().chars().next().map(|c| c.to_ascii_uppercase());
    let mut out: Vec<Device> = Vec::new();
    let mut system_ids = Vec::new();
    for (node, disk, n) in found {
        let Some(id) = instance_id(node) else { continue };
        let drives: Vec<char> = letters.iter().filter(|(_, on)| n.is_some_and(|n| on.contains(&n))).map(|(d, _)| *d).collect();
        if system.is_some_and(|s| drives.contains(&s)) { system_ids.push(id.clone()); }
        if let Some(d) = out.iter_mut().find(|d| d.id == id) {
            d.drives.extend(drives);
            d.drives.sort_unstable();
            d.drives.dedup();
            continue;
        }
        let name = string(disk, CM_DRP_FRIENDLYNAME).or_else(|| string(disk, CM_DRP_DEVICEDESC)).or_else(|| string(node, CM_DRP_DEVICEDESC)).unwrap_or_else(|| id.clone());
        out.push(Device { id, name, drives });
    }
    out.retain(|d| !system_ids.contains(&d.id));
    out
}

/// Asks Windows to stop the device so it can be unplugged. False when something still uses it or it is gone.
pub(super) fn eject(id: &str) -> bool {
    let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
    let mut node = 0;
    if unsafe { CM_Locate_DevNodeW(&mut node, wide.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS { return false; }
    // a program that just let go of a file may still hold it for a moment
    for attempt in 0..3 {
        if attempt > 0 { std::thread::sleep(std::time::Duration::from_millis(400)); }
        let (mut veto, mut who): (PNP_VETO_TYPE, [u16; 260]) = (PNP_VetoTypeUnknown, [0; 260]);
        let r = unsafe { CM_Request_Device_EjectW(node, &mut veto, who.as_mut_ptr(), who.len() as u32, 0) };
        if r == CR_SUCCESS && veto == PNP_VetoTypeUnknown { return true; }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_removable_node_above_a_disk_is_found() {
        // 0 disk, 1 USB device, 2 hub, 3 PCI controller
        let up = |n: u32| (n < 3).then_some(n + 1);
        let caps = |n: u32| if n == 1 || n == 2 { CM_DEVCAP_REMOVABLE } else { 0 };
        assert_eq!(removable_node(0, caps, up, |n| n >= 2), Some(1));
        assert_eq!(removable_node(0, |n| if n == 0 { CM_DEVCAP_REMOVABLE } else { 0 }, up, |_| false), Some(0), "a card");
        assert_eq!(removable_node(0, |n| if n == 2 { CM_DEVCAP_REMOVABLE } else { 0 }, up, |n| n >= 2), None, "never the hub");
        assert_eq!(removable_node(0, |_| CM_DEVCAP_REMOVABLE | CM_DEVCAP_SURPRISEREMOVALOK, up, |_| false), None);
        assert_eq!(removable_node(0, |_| 0, up, |_| false), None);
    }

    #[test]
    fn hubs_and_the_machines_buses_end_the_search() {
        assert!(is_boundary(r"PCI\VEN_8086", "stornvme"));
        assert!(is_boundary(r"USB\ROOT_HUB30\4&1", "USBHUB3"));
        assert!(is_boundary(r"USB\VID_05E3&PID_0610\5", "USBHUB3"));
        assert!(!is_boundary(r"USB\VID_0781&PID_5581\4C53", "USBSTOR"));
        assert!(!is_boundary(r"USB\VID_174C&PID_55AA\1", "UASPStor"));
    }

    #[test]
    fn a_missing_device_is_not_ejected() {
        assert!(!eject(r"USB\VID_0000&PID_0000\WINRUST-NONE"));
    }

    #[test]
    fn the_system_drive_is_never_offered() {
        let system = winrust_common::launch::windows_dir().chars().next().unwrap().to_ascii_uppercase();
        let on = winrust_common::storage::volume_physical_disks(system).unwrap_or_default();
        let all = disks();
        assert!(on.iter().all(|n| all.iter().any(|(_, d)| *d == Some(*n))), "every disk's number is read: {all:?}");
        assert!(list().iter().all(|d| !d.drives.contains(&system)));
    }
}
