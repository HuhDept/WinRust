//! The memory lists (free / standby) and purging the standby list, as ISLC does: when a game needs memory and the free list is
//! empty, Windows has to repurpose standby pages one by one, which shows as stutter. Needs administrator rights.
//! Not done on purpose: emptying working sets. Trimmed pages land on the standby list, which already counts as available
//! memory, and the trimmed program faults them back in: slower, not faster.
use std::{ffi::c_void, path::PathBuf, thread, time::Duration};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, LUID},
    Security::{AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES},
    System::{
        Performance::{PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE, PDH_FMT_LARGE, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue, PdhOpenQueryW},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: u32, info: *mut c_void, len: u32, ret: *mut u32) -> i32;
    fn NtSetSystemInformation(class: u32, info: *const c_void, len: u32) -> i32;
}

const SYSTEM_MEMORY_LIST_INFORMATION: u32 = 80;
const MEMORY_PURGE_STANDBY_LIST: u32 = 4;
const PAGE: u64 = 4096;

#[repr(C)]
#[derive(Default)]
struct MemoryLists {
    zero: usize,
    free: usize,
    modified: usize,
    modified_no_write: usize,
    bad: usize,
    standby_by_priority: [usize; 8],
    repurposed_by_priority: [usize; 8],
    modified_pagefile: usize,
}

/// Free and standby memory in bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lists {
    pub free: u64,
    pub standby: u64,
}

/// Turns on a privilege this process already holds; false when it does not hold it.
pub fn enable_privilege(name: &str) -> bool {
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut tok) == 0 {
            return false;
        }
        let w: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let mut luid = LUID { LowPart: 0, HighPart: 0 };
        let mut ok = LookupPrivilegeValueW(std::ptr::null(), w.as_ptr(), &mut luid) != 0;
        if ok {
            let tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [windows_sys::Win32::Security::LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }] };
            // succeeds without the privilege too; GetLastError would say ERROR_NOT_ALL_ASSIGNED
            ok = AdjustTokenPrivileges(tok, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut()) != 0 && windows_sys::Win32::Foundation::GetLastError() == 0;
        }
        CloseHandle(tok);
        ok
    }
}

/// None without administrator rights (the query needs SeProfileSingleProcessPrivilege).
pub fn lists() -> Option<Lists> {
    if !enable_privilege("SeProfileSingleProcessPrivilege") {
        return None;
    }
    let mut m = MemoryLists::default();
    let st = unsafe { NtQuerySystemInformation(SYSTEM_MEMORY_LIST_INFORMATION, &mut m as *mut _ as *mut c_void, size_of::<MemoryLists>() as u32, std::ptr::null_mut()) };
    (st >= 0).then(|| Lists { free: (m.zero + m.free) as u64 * PAGE, standby: m.standby_by_priority.iter().sum::<usize>() as u64 * PAGE })
}

/// Drops the standby list (cached file data nobody holds). Err(NTSTATUS) without administrator rights.
pub fn purge_standby() -> Result<(), i32> {
    if !enable_privilege("SeProfileSingleProcessPrivilege") {
        return Err(0xC000_0061u32 as i32); // STATUS_PRIVILEGE_NOT_HELD
    }
    let cmd = MEMORY_PURGE_STANDBY_LIST;
    let st = unsafe { NtSetSystemInformation(SYSTEM_MEMORY_LIST_INFORMATION, &cmd as *const u32 as *const c_void, 4) };
    if st >= 0 { Ok(()) } else { Err(st) }
}

pub fn total_ram() -> u64 {
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    unsafe { GlobalMemoryStatusEx(&mut m) };
    m.ullTotalPhys
}

/// When the auto purge acts: the free list below max(512 MB, 5% of RAM) while the standby list holds over 1 GB.
pub fn should_purge(l: Lists, total: u64) -> bool {
    l.free < (512 << 20).max(total / 20) && l.standby > 1 << 30
}

/// The switch file of the auto purge (rtaskmgr's Speed page writes it, topbar's thread acts on it).
pub fn auto_file() -> Option<PathBuf> {
    Some(PathBuf::from(crate::launch::program_data_dir()).join(r"WinRust\autopurge.txt"))
}

pub fn auto_on() -> bool {
    auto_file().is_some_and(|f| f.is_file())
}

/// The argument of the task manager, and the scheduled task that starts it with that argument as administrator. The bar has
/// the user's normal rights and Windows gives the purge to administrators only.
pub const PURGE_ARG: &str = "--clear-standby";
pub const PURGE_TASK: &str = "rtaskmgr-memory";

/// `lists` without administrator rights: from the performance counters.
struct Counters { query: *mut c_void, free: *mut c_void, standby: [*mut c_void; 3] }

impl Counters {
    fn open() -> Option<Self> {
        let mut c = Self { query: std::ptr::null_mut(), free: std::ptr::null_mut(), standby: [std::ptr::null_mut(); 3] };
        if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut c.query) } != 0 { return None; }
        let names = ["Free & Zero Page List Bytes", "Standby Cache Reserve Bytes", "Standby Cache Normal Priority Bytes", "Standby Cache Core Bytes"];
        for (name, to) in names.into_iter().zip(std::iter::once(&mut c.free).chain(&mut c.standby)) {
            let path: Vec<u16> = format!(r"\Memory\{name}").encode_utf16().chain([0]).collect();
            if unsafe { PdhAddEnglishCounterW(c.query, path.as_ptr(), 0, to) } != 0 { return None; }
        }
        Some(c)
    }

    fn read(&self) -> Option<Lists> {
        let value = |counter| unsafe {
            let mut v: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
            (PdhGetFormattedCounterValue(counter, PDH_FMT_LARGE, std::ptr::null_mut(), &mut v) == 0 && v.CStatus == PDH_CSTATUS_VALID_DATA).then(|| v.Anonymous.largeValue.max(0) as u64)
        };
        if unsafe { PdhCollectQueryData(self.query) } != 0 { return None; }
        Some(Lists { free: value(self.free)?, standby: self.standby.iter().map(|&c| value(c)).sum::<Option<u64>>()? })
    }
}

impl Drop for Counters {
    fn drop(&mut self) { unsafe { PdhCloseQuery(self.query); } }
}

/// What `PURGE_TASK` does: one look, one purge. Any program of the user can start that task, so the switch and the rule
/// are checked here again.
pub fn purge_if_due() -> bool {
    auto_on() && lists().is_some_and(|l| should_purge(l, total_ram())) && purge_standby().is_ok()
}

/// Endless loop for the bar: every 10 s, while the switch file exists, purges when `should_purge`, at most once a minute.
/// Without administrator rights the task manager's task does it.
pub fn auto_loop() {
    let total = total_ram();
    let mut last: Option<std::time::Instant> = None;
    let mut counters = None;
    loop {
        thread::sleep(Duration::from_secs(10));
        if !auto_on() {
            counters = None;
            continue;
        }
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            continue;
        }
        if crate::proc::elevated() {
            if purge_if_due() { last = Some(std::time::Instant::now()); }
            continue;
        }
        if counters.is_none() { counters = Counters::open(); }
        if counters.as_ref().and_then(Counters::read).is_some_and(|l| should_purge(l, total)) {
            run_purge_task();
            last = Some(std::time::Instant::now()); // also when it failed: not one process after another
        }
    }
}

fn run_purge_task() {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new(crate::launch::system_program("schtasks.exe")).args(["/Run", "/TN", PURGE_TASK]).creation_flags(0x0800_0000 /* CREATE_NO_WINDOW */).output();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn purge_rule() {
        let gb = 1u64 << 30;
        assert!(should_purge(Lists { free: 100 << 20, standby: 4 * gb }, 16 * gb));
        assert!(!should_purge(Lists { free: 2 * gb, standby: 4 * gb }, 16 * gb), "enough free memory");
        assert!(!should_purge(Lists { free: 100 << 20, standby: 500 << 20 }, 16 * gb), "nothing worth dropping");
        assert!(should_purge(Lists { free: gb, standby: 8 * gb }, 64 * gb), "5% of 64 GB is 3.2 GB");
    }

    #[test]
    fn the_counters_tell_the_lists_without_rights() {
        let l = Counters::open().and_then(|c| c.read()).expect("counters");
        assert!(l.free + l.standby > 0 && l.free + l.standby <= total_ram(), "{l:?}");
    }

    #[test]
    fn struct_matches_the_kernel_layout() {
        assert_eq!(size_of::<MemoryLists>(), 22 * size_of::<usize>());
        assert!(total_ram() > 0);
    }
}
