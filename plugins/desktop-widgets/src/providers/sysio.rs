//! Network and disk throughput sampling for the System widget.

use std::ffi::c_void;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE};

#[derive(Clone, Copy, Default, PartialEq)]
pub struct IoBytes {
    pub net_in: u64,
    pub net_out: u64,
    pub disk_read: u64,
    pub disk_write: u64,
}

fn net_bytes() -> (u64, u64) {
    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    let mut sum = (0u64, 0u64);
    unsafe {
        if GetIfTable2(&mut table) == 0 && !table.is_null() {
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
            for r in rows {
                // Skip loopback (24): only real links count as traffic.
                if r.OperStatus == IfOperStatusUp && r.Type != 24 {
                    sum.0 = sum.0.saturating_add(r.InOctets);
                    sum.1 = sum.1.saturating_add(r.OutOctets);
                }
            }
            FreeMibTable(table as *const c_void);
        }
    }
    sum
}

fn disk_bytes() -> (u64, u64) {
    let name: Vec<u16> = r"\\.\PhysicalDrive0".encode_utf16().chain([0]).collect();
    unsafe {
        let h = CreateFileW(
            name.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | 4,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            return (0, 0);
        }
        let mut dp = DISK_PERFORMANCE::default();
        let mut got = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_DISK_PERFORMANCE,
            std::ptr::null(),
            0,
            &mut dp as *mut DISK_PERFORMANCE as *mut c_void,
            std::mem::size_of::<DISK_PERFORMANCE>() as u32,
            &mut got,
            std::ptr::null_mut(),
        );
        CloseHandle(h);
        if ok != 0 && got as usize >= std::mem::size_of::<DISK_PERFORMANCE>() {
            (dp.BytesRead.max(0) as u64, dp.BytesWritten.max(0) as u64)
        } else {
            (0, 0)
        }
    }
}

pub fn io_sample() -> IoBytes {
    let (net_in, net_out) = net_bytes();
    let (disk_read, disk_write) = disk_bytes();
    IoBytes { net_in, net_out, disk_read, disk_write }
}

pub fn rate(now: u64, prev: u64, dt: f32) -> f32 {
    (now.saturating_sub(prev) as f64 / dt.max(0.1) as f64).min(1.0e12) as f32
}
