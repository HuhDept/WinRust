//! Handle-based process identity and exact `CommandLineToArgvW` checks for WinRust's desktop host (#5233).

use crate::shell::{dir, wide};
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree};
use windows_sys::Win32::Security::{
    CopySid, GetLengthSid, GetTokenInformation, IsValidSid, TOKEN_QUERY, TOKEN_USER, TokenSessionId, TokenUser,
};
use windows_sys::Win32::System::Threading::{OpenProcessToken, PROCESS_NAME_WIN32, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;
const MAX_CMDLINE_BYTES: usize = 128 * 1024;

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(h: *mut std::ffi::c_void, class: u32, out: *mut std::ffi::c_void, len: u32, ret: *mut u32) -> i32;
}

#[repr(align(8))]
struct AlignedTokenBuf([u8; 128]);

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *mut u16,
}

/// Owned copy of validated raw Windows SID bytes (never stores an internal pointer into a stack buffer).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SidBytes(Vec<u8>);

impl SidBytes {
    /// Validates and copies raw SID bytes from `psid`, checking header and `max_bytes` before calling Win32.
    pub(crate) unsafe fn copy_from_bounded(psid: *const u8, max_bytes: usize) -> Option<Self> {
        if psid.is_null() || max_bytes < 8 {
            return None;
        }
        let rev = unsafe { *psid };
        let sub_count = unsafe { *psid.add(1) } as usize;
        if rev != 1 || sub_count > 15 {
            return None;
        }
        let expected_len = 8 + 4 * sub_count;
        if expected_len > max_bytes || unsafe { IsValidSid(psid.cast_mut().cast()) } == 0 {
            return None;
        }
        let len = unsafe { GetLengthSid(psid.cast_mut().cast()) } as usize;
        if len != expected_len {
            return None;
        }
        let mut out = vec![0u8; len];
        (unsafe { CopySid(len as u32, out.as_mut_ptr().cast(), psid.cast_mut().cast()) } != 0).then_some(Self(out))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProcessIdentity {
    pub(crate) session_id: Option<u32>,
    pub(crate) user_sid: Option<SidBytes>,
    pub(crate) exe_path: Option<String>,
    pub(crate) cmdline: Option<String>,
}

/// Parses `cmd` with Windows `CommandLineToArgvW` and checks `argv[1] == "--desktop"` (exact match
/// to `plugins/rust-explorer/src/main.rs:138`).
pub(crate) fn is_desktop_cmdline(cmd: &str) -> bool {
    if cmd.trim().is_empty() {
        return false;
    }
    let wide_cmd = wide(cmd);
    let mut argc = 0i32;
    let argv = unsafe { CommandLineToArgvW(wide_cmd.as_ptr(), &mut argc) };
    if argv.is_null() {
        return false;
    }
    let matched = if argc >= 2 {
        let arg1 = unsafe { *argv.add(1) };
        if arg1.is_null() {
            false
        } else {
            let len = unsafe { (0..).take_while(|&i| *arg1.add(i) != 0).count() };
            String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(arg1, len) }) == "--desktop"
        }
    } else {
        false
    };
    unsafe { LocalFree(argv.cast()) };
    matched
}

pub(crate) fn normalize_path(path: &str) -> String {
    let trimmed = path.trim().trim_matches('"');
    let stripped = trimmed.strip_prefix(r"\\?\").unwrap_or(trimmed);
    stripped.replace('/', "\\").to_lowercase()
}

pub(crate) fn exe_matches_expected(actual: &str, expected: &[PathBuf]) -> bool {
    let norm = normalize_path(actual);
    !norm.is_empty() && expected.iter().any(|p| normalize_path(&p.to_string_lossy()) == norm)
}

/// Pure fail-closed check: every metadata field must be present and match the current user/session/install.
pub(crate) fn should_terminate_desktop(mine: &ProcessIdentity, target: &ProcessIdentity, expected: &[PathBuf]) -> bool {
    let (Some(ms), Some(ts)) = (mine.session_id, target.session_id) else { return false };
    let (Some(mu), Some(tu)) = (&mine.user_sid, &target.user_sid) else { return false };
    let Some(exe) = target.exe_path.as_deref() else { return false };
    let Some(cmd) = target.cmdline.as_deref() else { return false };
    ms == ts && mu == tu && exe_matches_expected(exe, expected) && is_desktop_cmdline(cmd)
}

pub(crate) fn expected_rust_explorer_paths() -> Vec<PathBuf> {
    let pf = PathBuf::from(winrust_common::launch::program_files_dir());
    let mut paths = vec![
        dir().join("rust-explorer.exe"),
        pf.join("rust-explorer").join("rust-explorer.exe"),
        pf.join("topbar").join("rust-explorer.exe"),
    ];
    for p in paths.clone() {
        if let Ok(canon) = p.canonicalize() {
            paths.push(canon);
        }
    }
    paths
}

fn handle_exe_path(handle: *mut std::ffi::c_void) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) };
    (ok != 0 && len > 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

fn handle_token_identity(handle: *mut std::ffi::c_void) -> (Option<u32>, Option<SidBytes>) {
    let mut tok = std::ptr::null_mut();
    if unsafe { OpenProcessToken(handle, TOKEN_QUERY, &mut tok) } == 0 || tok.is_null() {
        return (None, None);
    }
    let mut sess = 0u32;
    let mut slen = 0u32;
    let sess_ok = unsafe { GetTokenInformation(tok, TokenSessionId, (&mut sess as *mut u32).cast(), size_of::<u32>() as u32, &mut slen) };
    let mut buf = AlignedTokenBuf([0u8; 128]);
    let mut ulen = 0u32;
    let user_ok = unsafe { GetTokenInformation(tok, TokenUser, buf.0.as_mut_ptr().cast(), size_of::<AlignedTokenBuf>() as u32, &mut ulen) };
    let sid = (user_ok != 0 && ulen as usize >= size_of::<TOKEN_USER>()).then(|| unsafe {
        let start = buf.0.as_ptr() as usize;
        let end = start.checked_add((ulen as usize).min(size_of::<AlignedTokenBuf>()))?;
        let user = &*(buf.0.as_ptr() as *const TOKEN_USER);
        let ptr = user.User.Sid as usize;
        if ptr < start || ptr >= end { return None; }
        SidBytes::copy_from_bounded(user.User.Sid.cast(), end - ptr)
    }).flatten();
    unsafe { CloseHandle(tok) };
    ((sess_ok != 0).then_some(sess), sid)
}

/// Reads the command line directly from `handle` via `ProcessCommandLineInformation` (class 60) so all
/// identity checks refer to the exact kernel process object passed to `TerminateProcess`.
fn handle_cmdline(handle: *mut std::ffi::c_void) -> Option<String> {
    let mut buf = vec![0u64; 64]; // 8-byte aligned initial 512 B buffer
    for _ in 0..2 {
        let mut needed = 0u32;
        let bytes_cap = buf.len() * size_of::<u64>();
        let st = unsafe { NtQueryInformationProcess(handle, PROCESS_COMMAND_LINE_INFORMATION, buf.as_mut_ptr().cast(), bytes_cap as u32, &mut needed) };
        if st == 0 {
            if bytes_cap < size_of::<UnicodeString>() { return None; }
            let us = unsafe { &*(buf.as_ptr() as *const UnicodeString) };
            let len = us.length as usize;
            if !len.is_multiple_of(2) { return None; }
            let start = buf.as_ptr() as usize;
            let end = start.checked_add(bytes_cap)?;
            let ptr = us.buffer as usize;
            let slice_end = ptr.checked_add(len)?;
            if ptr < start || slice_end > end || !ptr.is_multiple_of(align_of::<u16>()) { return None; }
            let units = unsafe { std::slice::from_raw_parts(us.buffer, len / 2) };
            return Some(String::from_utf16_lossy(units));
        }
        let want = needed as usize;
        if matches!(st as u32, 0xC000_0004 | 0xC000_0023 | 0x8000_0005) && want > bytes_cap && want <= MAX_CMDLINE_BYTES {
            buf.resize(want.div_ceil(size_of::<u64>()), 0);
            continue;
        }
        return None;
    }
    None
}

pub(crate) fn read_process_identity(handle: *mut std::ffi::c_void, include_cmdline: bool) -> ProcessIdentity {
    let (session_id, user_sid) = handle_token_identity(handle);
    let exe_path = include_cmdline.then(|| handle_exe_path(handle)).flatten();
    let cmdline = include_cmdline.then(|| handle_cmdline(handle)).flatten();
    ProcessIdentity { session_id, user_sid, exe_path, cmdline }
}
