//! Read-only, bounded folder-size queries to the running Everything client.
//! Wire format: Everything_IPC.h, https://www.voidtools.com/support/everything/sdk/ipc/
use std::{collections::HashMap, path::{Path, PathBuf}, ptr::{null, null_mut},
    sync::{OnceLock, atomic::{AtomicU32, Ordering::Relaxed}}, time::{Duration, Instant}};
use windows_sys::{
    Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Win32::System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
    Win32::UI::WindowsAndMessaging::*,
    w,
};

const QUERY2W: usize = 18;
const REQUEST: u32 = 0x04 | 0x10; // Full UTF-16 path and size, in this order.
const LIMIT: usize = 4096;
const MAX_REPLY_BYTES: usize = 4 * 1024 * 1024;
const WAIT: Duration = Duration::from_millis(200);
const CLASS: windows_sys::core::PCWSTR = w!("WinRustEverythingFolderSizes");

struct Reply {
    id: usize,
    sizes: Option<HashMap<PathBuf, u64>>,
}

unsafe extern "system" fn receive(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_COPYDATA && lp != 0 {
        let reply = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Reply };
        let data = unsafe { &*(lp as *const COPYDATASTRUCT) };
        if !reply.is_null() && data.dwData == unsafe { (*reply).id }
            && !data.lpData.is_null() && data.cbData as usize <= MAX_REPLY_BYTES
        {
            let bytes = unsafe { std::slice::from_raw_parts(data.lpData.cast(), data.cbData as usize) };
            unsafe { (*reply).sizes = Some(parse(bytes).unwrap_or_default()); }
            return 1;
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn parse(bytes: &[u8]) -> Option<HashMap<PathBuf, u64>> {
    let dword = |offset| bytes.get(offset..offset + 4)
        .map(|word: &[u8]| u32::from_le_bytes(word.try_into().unwrap()));
    let count = dword(4)? as usize;
    if count > LIMIT || dword(12)? != REQUEST { return None; }
    let header_end = 20 + count * 8;
    if bytes.len() < header_end { return None; }
    let mut sizes = HashMap::with_capacity(count);
    for item in (20..header_end).step_by(8) {
        if dword(item)? & 3 != 1 { continue; } // folders only, no drive entries
        let offset = dword(item + 4)? as usize;
        if offset < header_end { return None; }
        let len = (dword(offset)? as usize).checked_mul(2)?;
        let start = offset.checked_add(4)?;
        let end = start.checked_add(len)?;
        if bytes.get(end..end + 2)? != [0, 0] { return None; }
        let size = u64::from_le_bytes(bytes.get(end + 2..end + 10)?.try_into().ok()?);
        if size == u64::MAX { continue; } // unknown, distinct from an empty folder
        let units: Vec<_> = bytes.get(start..end)?.chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let path = String::from_utf16(&units).ok()?;
        sizes.insert(PathBuf::from(path), size);
    }
    Some(sizes)
}

/// One query for the current directory's immediate children. Timeouts and misses leave the walker available.
pub(super) fn query(dir: &Path, cancelled: impl Fn() -> bool) -> Option<HashMap<PathBuf, u64>> {
    let parent = dir.to_str()?.strip_prefix(r"\\?\").unwrap_or(dir.to_str()?);
    if parent.contains(['"', '\r', '\n']) || parent.len() > 32767 || cancelled() { return None; }
    let search = format!("folder: parent:\"{parent}\"");
    unsafe {
        let deadline = Instant::now() + WAIT;
        let server = [w!("EVERYTHING_TASKBAR_NOTIFICATION"), w!("EVERYTHING_TASKBAR_NOTIFICATION_(1.5a)")]
            .into_iter().map(|class| FindWindowW(class, null())).find(|hwnd| !hwnd.is_null())?;
        // Is folder size indexed? Without this check Everything could do the expensive work itself.
        let mut indexed = 0;
        if SendMessageTimeoutW(server, WM_USER, 411, 2, SMTO_ABORTIFHUNG, 50, &mut indexed) == 0
            || indexed == 0 || cancelled() { return None; }
        let instance = GetModuleHandleW(null());
        static REGISTERED: OnceLock<bool> = OnceLock::new();
        if !*REGISTERED.get_or_init(|| RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(receive), hInstance: instance, lpszClassName: CLASS, ..Default::default()
        }) != 0) { return None; }
        // Everything 1.4 expects a top-level reply window. This one is never shown.
        let hwnd = CreateWindowExW(0, CLASS, null(), 0, 0, 0, 0, 0, null_mut(), null_mut(), instance, null());
        if hwnd.is_null() { return None; }
        static SEQUENCE: AtomicU32 = AtomicU32::new(1);
        let id = SEQUENCE.fetch_add(1, Relaxed);
        let mut payload: Vec<u8> = [hwnd as usize as u32, id, 0, 0, LIMIT as u32, REQUEST, 1]
            .into_iter().flat_map(u32::to_le_bytes).collect();
        payload.extend(search.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        let mut reply = Reply { id: id as usize, sizes: None };
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut reply as *mut Reply as isize);
        let data = COPYDATASTRUCT { dwData: QUERY2W, cbData: payload.len() as u32, lpData: payload.as_mut_ptr().cast() };
        let mut accepted = 0;
        let left = || deadline.saturating_duration_since(Instant::now()).as_millis() as u32;
        if SendMessageTimeoutW(server, WM_COPYDATA, hwnd as usize, &data as *const _ as isize,
            SMTO_ABORTIFHUNG, left().max(1), &mut accepted) != 0 && accepted != 0
        {
            while reply.sizes.is_none() && left() > 0 && !cancelled() {
                let mut message = MSG::default();
                // PeekMessage also dispatches pending sent WM_COPYDATA messages.
                if PeekMessageW(&mut message, hwnd, 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&message);
                }
                if reply.sizes.is_none() {
                    MsgWaitForMultipleObjects(0, null(), 0, left().min(20), QS_ALLINPUT);
                }
            }
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        DestroyWindow(hwnd);
        reply.sizes
    }
}

#[test]
fn keeps_zero_but_rejects_unknown_and_truncated_sizes() {
    let mut reply: Vec<u8> = [1u32, 1, 0, REQUEST, 1, 1, 28, 1]
        .into_iter().flat_map(u32::to_le_bytes).collect();
    reply.extend([b'x', 0, 0, 0]);
    reply.extend(0u64.to_le_bytes());
    assert_eq!(parse(&reply).unwrap()[Path::new("x")], 0);
    let end = reply.len();
    reply[end - 8..].fill(255);
    assert!(parse(&reply).unwrap().is_empty());
    reply.pop();
    assert!(parse(&reply).is_none());
}
