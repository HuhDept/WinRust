//! Low-level Win32 registry and PIDL helpers for reading Windows Explorer ShellBags from HKCU.

use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::{ERROR_MORE_DATA, FILETIME},
        System::{
            Com::CoTaskMemFree,
            Registry::{
                HKEY, HKEY_CURRENT_USER, KEY_READ, REG_BINARY, REG_DWORD, REG_SZ, REG_VALUE_TYPE,
                RegCloseKey, RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW, RegQueryInfoKeyW,
                RegQueryValueExW,
            },
        },
        UI::Shell::{Common::ITEMIDLIST, SHGetNameFromIDList, SIGDN_FILESYSPATH},
    },
    core::{PCWSTR, PWSTR},
};
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub(super) struct RegKey(pub(super) HKEY);
impl Drop for RegKey {
    fn drop(&mut self) {
        unsafe { let _ = RegCloseKey(self.0); }
    }
}

pub(super) fn open_hkcu(subkey: &str) -> Option<RegKey> {
    let mut h = HKEY::default();
    let w = wide_z(subkey);
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(w.as_ptr()), Some(0), KEY_READ, &mut h).is_ok() {
            Some(RegKey(h))
        } else {
            None
        }
    }
}

pub(super) fn open_subkey(parent: HKEY, name: &str) -> Option<RegKey> {
    let mut h = HKEY::default();
    let w = wide_z(name);
    unsafe {
        if RegOpenKeyExW(parent, PCWSTR(w.as_ptr()), Some(0), KEY_READ, &mut h).is_ok() {
            Some(RegKey(h))
        } else {
            None
        }
    }
}

pub(super) fn key_mtime(h: HKEY) -> u64 {
    let mut ft = FILETIME::default();
    unsafe {
        if RegQueryInfoKeyW(h, None, None, None, None, None, None, None, None, None, None, Some(&mut ft)).is_ok() {
            ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
        } else {
            0
        }
    }
}

pub(super) fn query_dword(h: HKEY, name: &str) -> Option<u32> {
    let w = wide_z(name);
    let mut kind = REG_VALUE_TYPE::default();
    let mut buf = [0u8; 4];
    let mut len = 4u32;
    unsafe {
        if RegQueryValueExW(h, PCWSTR(w.as_ptr()), None, Some(&mut kind), Some(buf.as_mut_ptr()), Some(&mut len)).is_err() {
            return None;
        }
    }
    (kind == REG_DWORD && len == 4).then(|| u32::from_le_bytes(buf))
}

pub(super) fn query_string(h: HKEY, name: &str) -> Option<String> {
    let w = wide_z(name);
    let mut kind = REG_VALUE_TYPE::default();
    let mut len = 0u32;
    unsafe {
        if RegQueryValueExW(h, PCWSTR(w.as_ptr()), None, Some(&mut kind), None, Some(&mut len)).is_err() {
            return None;
        }
        if kind != REG_SZ || len < 2 { return None; }
        let mut buf = vec![0u16; (len as usize).div_ceil(2)];
        let mut blen = (buf.len() * 2) as u32;
        if RegQueryValueExW(h, PCWSTR(w.as_ptr()), None, Some(&mut kind), Some(buf.as_mut_ptr().cast()), Some(&mut blen)).is_err() {
            return None;
        }
        let words = (blen as usize / 2).min(buf.len());
        let end = buf[..words].iter().position(|&c| c == 0).unwrap_or(words);
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}

pub(super) fn query_binary(h: HKEY, name: &str) -> Option<Vec<u8>> {
    let w = wide_z(name);
    let mut kind = REG_VALUE_TYPE::default();
    let mut len = 0u32;
    unsafe {
        if RegQueryValueExW(h, PCWSTR(w.as_ptr()), None, Some(&mut kind), None, Some(&mut len)).is_err() {
            return None;
        }
        if kind != REG_BINARY || len == 0 || len > 4096 { return None; }
        let mut buf = vec![0u8; len as usize];
        if RegQueryValueExW(h, PCWSTR(w.as_ptr()), None, Some(&mut kind), Some(buf.as_mut_ptr()), Some(&mut len)).is_err() {
            return None;
        }
        buf.truncate(len as usize);
        Some(buf)
    }
}

pub(super) fn enum_subkeys(h: HKEY) -> Vec<String> {
    let mut out = Vec::new();
    let mut idx = 0u32;
    let mut name_buf = [0u16; 256];
    loop {
        let mut len = name_buf.len() as u32;
        let res = unsafe {
            RegEnumKeyExW(h, idx, Some(PWSTR(name_buf.as_mut_ptr())), &mut len, None, None, None, None)
        };
        if res.is_err() { break; }
        out.push(String::from_utf16_lossy(&name_buf[..len as usize]));
        idx += 1;
    }
    out
}

pub(super) fn enum_numeric_pidls(h: HKEY) -> HashMap<String, Vec<u8>> {
    let mut out = HashMap::new();
    let mut idx = 0u32;
    let mut name_buf = [0u16; 64];
    let mut data_buf = vec![0u8; 1024];
    loop {
        let mut nlen = name_buf.len() as u32;
        let mut dlen = data_buf.len() as u32;
        let mut kind = 0u32;
        let res = unsafe {
            RegEnumValueW(h, idx, Some(PWSTR(name_buf.as_mut_ptr())), &mut nlen, None, Some(&mut kind), Some(data_buf.as_mut_ptr()), Some(&mut dlen))
        };
        if res == ERROR_MORE_DATA {
            data_buf.resize(dlen as usize + 16, 0);
            continue;
        }
        if res.is_err() { break; }
        idx += 1;
        if kind != REG_BINARY.0 || dlen < 4 { continue; }
        let name = String::from_utf16_lossy(&name_buf[..nlen as usize]);
        if !name.bytes().all(|b| b.is_ascii_digit()) || name.is_empty() { continue; }
        let val = &data_buf[..dlen as usize];
        let mut pos = 0usize;
        while pos + 2 <= val.len() {
            let cb = u16::from_le_bytes([val[pos], val[pos + 1]]) as usize;
            if cb == 0 || pos + cb > val.len() { break; }
            pos += cb;
        }
        if pos > 0 { out.insert(name, val[..pos].to_vec()); }
    }
    out
}

pub(super) fn pidl_to_path(pidl_bytes: &[u8]) -> Option<String> {
    if pidl_bytes.is_empty() { return None; }
    let mut full = Vec::with_capacity(pidl_bytes.len() + 2);
    full.extend_from_slice(pidl_bytes);
    full.extend_from_slice(&[0u8, 0u8]);
    unsafe {
        let ptr = full.as_ptr() as *const ITEMIDLIST;
        let pstr = SHGetNameFromIDList(ptr, SIGDN_FILESYSPATH).ok()?;
        let path = pstr.to_string().ok();
        CoTaskMemFree(Some(pstr.0 as *const _));
        path
    }
}

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_RAMDISK: u32 = 6;

// Non-filesystem and network root CLSIDs whose ShellItem resolution can stall or never yield a local path.
pub(super) const SKIPPED_ROOT_CLSIDS: &[[u8; 16]] = &[
    [0x0D, 0x1A, 0x2C, 0xF0, 0x21, 0xBE, 0x50, 0x43, 0x88, 0xB0, 0x73, 0x67, 0xFC, 0x96, 0xEF, 0x3C], // Network
    [0x60, 0x2C, 0x8D, 0x20, 0xEA, 0x3A, 0x69, 0x10, 0xA2, 0xD7, 0x08, 0x00, 0x2B, 0x30, 0x30, 0x9D], // My Network Places
    [0x40, 0xF0, 0x5F, 0x64, 0x81, 0x50, 0x1B, 0x10, 0x9F, 0x08, 0x00, 0xAA, 0x00, 0x2F, 0x95, 0x4E], // Recycle Bin
    [0x68, 0x06, 0xEE, 0x26, 0x0A, 0xA0, 0xD7, 0x44, 0x93, 0x71, 0xBE, 0xB0, 0x64, 0xC9, 0x86, 0x83], // Control Panel
    [0x20, 0x20, 0xEC, 0x21, 0xEA, 0x3A, 0x69, 0x10, 0xA2, 0xDD, 0x08, 0x00, 0x2B, 0x30, 0x30, 0x9D], // Control Panel (legacy)
    [0x94, 0xE6, 0x99, 0x53, 0xE5, 0x6C, 0x6C, 0x4D, 0x8F, 0xCE, 0x1D, 0x88, 0x70, 0xFD, 0xCB, 0xA0], // All Control Panel Items
    [0x80, 0xA2, 0x27, 0x22, 0xEA, 0x3A, 0x69, 0x10, 0xA2, 0xDE, 0x08, 0x00, 0x2B, 0x30, 0x30, 0x9D], // Printers
    [0x80, 0xB3, 0x84, 0xBD, 0xA2, 0x8C, 0x69, 0x10, 0xAB, 0x1D, 0x08, 0x00, 0x09, 0x48, 0xF5, 0x34], // Fonts
];

/// Bitmask of mounted local removable, fixed, and RAM disk drive letters, skipping remote, optical, and missing drives.
pub(super) fn local_drive_mask() -> u32 {
    let mounted = unsafe { GetLogicalDrives() };
    let mut local = 0u32;
    for i in 0..26u8 {
        if mounted & (1 << i) == 0 { continue; }
        let root = [(b'A' + i) as u16, b':' as u16, b'\\' as u16, 0];
        if matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, DRIVE_REMOVABLE | DRIVE_FIXED | DRIVE_RAMDISK) {
            local |= 1 << i;
        }
    }
    local
}

/// Returns true when a SHITEMID sequence contains a network, URI, virtual-root, or non-local/unmounted drive entry.
pub(super) fn skip_pidl(pidl: &[u8], local_drives: u32) -> bool {
    let mut pos = 0usize;
    while pos + 2 <= pidl.len() {
        let cb = u16::from_le_bytes([pidl[pos], pidl[pos + 1]]) as usize;
        if cb == 0 { break; }
        if cb < 3 || pos + cb > pidl.len() { return true; }
        let item = &pidl[pos..pos + cb];
        match item[2] {
            0x40..=0x4F | 0x61 | 0x71 => return true, // Network shares/servers, URI/FTP/HTTP, and Control Panel sub-items
            0x1F | 0x2E if item.len() >= 20 => {
                // Root folder (0x1F) and shell-extension/delegate (0x2E) store a 16-byte CLSID at offset 4.
                let clsid = &item[4..20];
                if SKIPPED_ROOT_CLSIDS.iter().any(|g| g.as_slice() == clsid) {
                    return true;
                }
            }
            kind if (0x20..=0x2F).contains(&kind) && kind != 0x2E && item.len() >= 5 && item[3].is_ascii_alphabetic() && item[4] == b':' => {
                // Volume/drive root items store the ASCII drive letter and colon at offsets 3..5.
                let bit = 1u32 << (item[3].to_ascii_uppercase() - b'A');
                if local_drives & bit == 0 { return true; }
            }
            _ => {}
        }
        pos += cb;
    }
    false
}
