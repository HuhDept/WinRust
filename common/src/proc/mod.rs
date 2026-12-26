//! Process helpers on plain Win32, so nobody has to start PowerShell (30-60 MB and 0.3 s) just to list or end a process.
mod explorer;
pub use explorer::{is_folder_host, kill_folder_host, kill_shell_explorers, shell_explorers, start_shell_explorer};

use std::{ffi::c_void, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::{
            Debug::ReadProcessMemory,
            ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
        },
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, TerminateProcess, WaitForSingleObject},
    },
};

const _: () = assert!(size_of::<usize>() == 8, "the PEB offsets below are 64-bit"); // shortcut: x64 and ARM64 (same layout), add the x86 offsets if a 32-bit build appears
const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;
const MAX_CMDLINE_BYTES: usize = 256 * 1024;
const PROCESS_TERMINATE: u32 = 1;

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(h: *mut c_void, class: u32, out: *mut c_void, len: u32, ret: *mut u32) -> i32;
}

/// Calls `f` with every running process (one snapshot).
fn each(mut f: impl FnMut(&PROCESSENTRY32W)) {
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if s == INVALID_HANDLE_VALUE {
            return;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(s, &mut e) != 0;
        while ok {
            f(&e);
            ok = Process32NextW(s, &mut e) != 0;
        }
        CloseHandle(s);
    }
}

/// `(pid, exe name)` of every running process.
pub fn list() -> Vec<(u32, String)> {
    let mut v = vec![];
    each(|e| {
        let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
        v.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
    });
    v
}

/// PID to parent PID in a single process snapshot.
pub fn parent_ids() -> std::collections::HashMap<u32, u32> {
    let mut ids = std::collections::HashMap::new();
    each(|p| { ids.insert(p.th32ProcessID, p.th32ParentProcessID); });
    ids
}

/// Exe file name of one process (`SearchHost.exe`), without a snapshot of all of them. None when it cannot be opened.
pub fn exe_name(pid: u32) -> Option<String> {
    exe_path(pid).map(|path| path.rsplit('\\').next().unwrap_or("").to_string())
}

/// Full path of the exe of one process. None when it cannot be opened.
pub fn exe_path(pid: u32) -> Option<String> {
    use windows_sys::Win32::System::Threading::QueryFullProcessImageNameW;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let (mut b, mut n) = ([0u16; 520], 520u32);
        let ok = QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n) != 0;
        CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// Whether `pid` belongs to the same Windows session as this process.
pub(super) fn same_session(pid: u32) -> bool {
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    let (mut mine, mut other) = (0u32, 0u32);
    unsafe {
        ProcessIdToSessionId(std::process::id(), &mut mine) != 0
            && ProcessIdToSessionId(pid, &mut other) != 0
            && mine == other
    }
}

/// Ends every process started from the exe at `path`. By path, not by name: `taskkill /im wiztree.exe` also ends the real
/// WizTree (its 32-bit exe is WizTree.exe), and names are no proof of anything. Returns how many were ended.
pub fn kill_exe(path: &std::path::Path) -> usize {
    let want = path.to_string_lossy().to_lowercase();
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { return 0 };
    let hits: Vec<u32> = pids(&name).into_iter().filter(|&p| exe_path(p).is_some_and(|e| e.to_lowercase() == want)).collect();
    hits.iter().for_each(|&p| kill(p));
    hits.len()
}

/// Pids of the processes with this exe name (case-insensitive, e.g. `explorer.exe`).
pub fn pids(name: &str) -> Vec<u32> {
    list().into_iter().filter(|(_, n)| n.eq_ignore_ascii_case(name)).map(|p| p.0).collect()
}

/// Reads the command line via `ProcessCommandLineInformation` (Windows 8.1+): needs only
/// `PROCESS_QUERY_LIMITED_INFORMATION` and never touches the target process's virtual memory.
pub(super) unsafe fn cmdline_nt(h: *mut c_void) -> Option<String> {
    let mut need = 0u32;
    let mut buf = vec![0usize; 128]; // 1024 bytes, pointer-aligned for UNICODE_STRING
    let mut status = unsafe {
        NtQueryInformationProcess(h, PROCESS_COMMAND_LINE_INFORMATION, buf.as_mut_ptr().cast(), (buf.len() * size_of::<usize>()) as u32, &mut need)
    };
    if status != 0 && need > 0 && (need as usize) <= MAX_CMDLINE_BYTES {
        buf.resize((need as usize).div_ceil(size_of::<usize>()), 0);
        status = unsafe {
            NtQueryInformationProcess(h, PROCESS_COMMAND_LINE_INFORMATION, buf.as_mut_ptr().cast(), (buf.len() * size_of::<usize>()) as u32, &mut need)
        };
    }
    if status != 0 {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), buf.len() * size_of::<usize>()) };
    if bytes.len() < 16 {
        return None;
    }
    let len = crate::utf16::whole_units(u16::from_le_bytes([bytes[0], bytes[1]]) as usize);
    if len == 0 {
        return Some(String::new());
    }
    let ptr = usize::from_le_bytes(bytes[8..16].try_into().ok()?);
    let base = bytes.as_ptr() as usize;
    let end = base.checked_add(bytes.len())?;
    let ptr_end = ptr.checked_add(len)?;
    if ptr < base || ptr_end > end || !(ptr - base).is_multiple_of(2) {
        return None;
    }
    let w = unsafe { std::slice::from_raw_parts(ptr as *const u16, len / 2) };
    Some(String::from_utf16_lossy(w))
}

/// Reads the command line from the target process's PEB (`PROCESS_QUERY_INFORMATION | PROCESS_VM_READ`).
unsafe fn cmdline_peb(h: *mut c_void) -> Option<String> {
    unsafe {
        let read = |addr: usize, buf: *mut c_void, n: usize| ReadProcessMemory(h, addr as *const c_void, buf, n, null_mut()) != 0;
        let mut pbi = [0usize; 6]; // PROCESS_BASIC_INFORMATION: [1] = PebBaseAddress
        if NtQueryInformationProcess(h, 0, pbi.as_mut_ptr().cast(), 48, null_mut()) != 0 {
            return None;
        }
        let mut params = 0usize; // PEB.ProcessParameters
        if !read(pbi[1] + 0x20, (&mut params as *mut usize).cast(), 8) {
            return None;
        }
        let mut us = [0u8; 16]; // RTL_USER_PROCESS_PARAMETERS.CommandLine, a UNICODE_STRING: len u16, max u16, pad, buffer ptr
        if !read(params + 0x70, us.as_mut_ptr().cast(), 16) {
            return None;
        }
        let len = crate::utf16::whole_units(u16::from_le_bytes([us[0], us[1]]) as usize);
        let buf = usize::from_le_bytes(us[8..16].try_into().ok()?);
        let mut w = vec![0u16; len / 2];
        if !read(buf, w.as_mut_ptr().cast(), len) {
            return None;
        }
        Some(String::from_utf16_lossy(&w))
    }
}

/// Reads the command line from an already-opened process handle, preferring `ProcessCommandLineInformation`
/// over PEB `ReadProcessMemory`.
pub(super) unsafe fn cmdline_handle(h: *mut c_void) -> Option<String> {
    unsafe { cmdline_nt(h).filter(|s| !s.is_empty()).or_else(|| cmdline_peb(h)) }
}

/// The command line of a process. Tries `PROCESS_QUERY_LIMITED_INFORMATION` (`ProcessCommandLineInformation`)
/// first so AV/EDR blocks on `PROCESS_VM_READ` or cross-integrity handles do not hide the command line,
/// falling back to reading the PEB for same-user processes.
pub fn cmdline(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !h.is_null() {
            let r = cmdline_nt(h);
            CloseHandle(h);
            if r.as_deref().is_some_and(|s| !s.is_empty()) {
                return r;
            }
        }
        let h = OpenProcess(0x0410, 0, pid); // QUERY_INFORMATION | VM_READ
        if h.is_null() {
            return None;
        }
        let r = cmdline_peb(h);
        CloseHandle(h);
        r
    }
}

/// Terminates `pid` and optionally waits up to `wait_ms` for it to exit.
/// Returns `true` when termination succeeded or the process was already gone.
pub(super) fn kill_wait(pid: u32, wait_ms: u32) -> bool {
    unsafe {
        let mut has_sync = wait_ms > 0;
        let mut h = if has_sync { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid) } else { null_mut() };
        if h.is_null() {
            has_sync = false;
            h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        }
        if h.is_null() {
            return GetLastError() == ERROR_INVALID_PARAMETER;
        }
        let ok = TerminateProcess(h, 1) != 0;
        if ok && has_sync {
            WaitForSingleObject(h, wait_ms);
        }
        CloseHandle(h);
        ok
    }
}

pub fn kill(pid: u32) {
    let _ = kill_wait(pid, 0);
}

/// The executable token of a command line (unquoted) and the rest, trimmed.
pub fn split_exe(c: &str) -> Option<(&str, &str)> {
    let c = c.trim();
    if let Some(stripped) = c.strip_prefix('"') {
        stripped.find('"').map(|i| (&stripped[..i], stripped[i + 1..].trim()))
    } else {
        Some(match c.find(char::is_whitespace) {
            Some(i) => (&c[..i], c[i..].trim()),
            None => (c, ""),
        })
    }
}

/// Whether this process runs with an elevated (administrator) token.
pub fn elevated() -> bool {
    use windows_sys::Win32::{Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation}, System::Threading::{GetCurrentProcess, OpenProcessToken}};
    let (mut t, mut e, mut n) = (null_mut(), TOKEN_ELEVATION { TokenIsElevated: 0 }, 0u32);
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t) == 0 {
            return false;
        }
        let ok = GetTokenInformation(t, TokenElevation, &mut e as *mut _ as _, size_of::<TOKEN_ELEVATION>() as u32, &mut n);
        CloseHandle(t);
        ok != 0 && e.TokenIsElevated != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_own_process() {
        let me = std::process::id();
        assert!(list().iter().any(|(p, _)| *p == me));
        assert!(same_session(me));
        let line = cmdline(me).expect("own cmdline");
        assert!(!line.is_empty());
        // Verify ProcessCommandLineInformation works with PROCESS_QUERY_LIMITED_INFORMATION alone.
        let nt_line = unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, me);
            assert!(!h.is_null());
            let r = cmdline_nt(h);
            CloseHandle(h);
            r
        };
        assert_eq!(nt_line.as_deref(), Some(line.as_str()));
        let name = exe_name(me).unwrap();
        assert!(name.to_lowercase().ends_with(".exe") && !name.contains('\\'), "{name}");
        assert!(list().iter().any(|(p, n)| *p == me && n.eq_ignore_ascii_case(&name)));
    }
}
