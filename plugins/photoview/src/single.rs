//! Optional single-instance forwarding over WM_COPYDATA.
use crate::wide;
use std::{path::Path, ptr::null};
use windows_sys::Win32::{
    Foundation::*,
    System::DataExchange::COPYDATASTRUCT,
    UI::{Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::*},
};

const COPYDATA_MAGIC: usize = 0x5752_5056; // "WRPV"
const MAX_PAYLOAD_BYTES: usize = 1024 * 1024; // 1 MiB cap for path + folder order

/// Encodes an optional target path and optional folder order list into a NUL-separated UTF-8 buffer.
pub(crate) fn encode_payload(path: Option<&Path>, order: Option<&[String]>) -> Vec<u8> {
    let Some(p) = path else { return Vec::new() };
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let mut out = abs.to_string_lossy().into_owned().into_bytes();
    if let Some(names) = order {
        for name in names {
            if out.len() + 1 + name.len() > MAX_PAYLOAD_BYTES {
                break;
            }
            out.push(0);
            out.extend_from_slice(name.as_bytes());
        }
    }
    out
}

/// Decodes a NUL-separated UTF-8 payload back into `(path, order)`.
pub(crate) fn decode_payload(bytes: &[u8]) -> Option<(String, Option<Vec<String>>)> {
    if bytes.is_empty() {
        return Some((String::new(), None));
    }
    if bytes.len() > MAX_PAYLOAD_BYTES {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let mut parts = text.split('\0');
    let path = parts.next()?.to_string();
    let rest: Vec<String> = parts.filter(|s| !s.is_empty()).map(str::to_string).collect();
    let order = (!rest.is_empty()).then_some(rest);
    Some((path, order))
}

/// If single-instance mode is enabled and a PhotoView window is already open, forwards the request and returns true.
pub(crate) fn forward_if_running(path: Option<&Path>, order: Option<&[String]>) -> bool {
    if !crate::prefs::single_instance() {
        return false;
    }
    let class = wide("WinRustPhoto");
    let existing = unsafe { FindWindowW(class.as_ptr(), null()) };
    if existing.is_null() {
        return false;
    }
    let mut payload = encode_payload(path, order);
    if payload.len() > MAX_PAYLOAD_BYTES {
        return false;
    }
    let cds = COPYDATASTRUCT {
        dwData: COPYDATA_MAGIC,
        cbData: payload.len() as u32,
        lpData: if payload.is_empty() { std::ptr::null_mut() } else { payload.as_mut_ptr().cast() },
    };
    let mut pid = 0u32;
    let mut handled = 0usize;
    let ok = unsafe {
        GetWindowThreadProcessId(existing, &mut pid);
        if pid != 0 {
            AllowSetForegroundWindow(pid);
        }
        SendMessageTimeoutW(
            existing,
            WM_COPYDATA,
            0,
            (&raw const cds) as LPARAM,
            SMTO_ABORTIFHUNG | SMTO_NORMAL,
            2000,
            &mut handled,
        )
    };
    ok != 0 && handled != 0
}

/// Handles an incoming WM_COPYDATA from a newly launched PhotoView process.
pub(crate) unsafe fn handle_copydata(hwnd: HWND, lp: LPARAM) -> LRESULT {
    if lp == 0 || unsafe { IsWindowEnabled(hwnd) } == 0 {
        return 0;
    }
    let cds = unsafe { std::ptr::read_unaligned(lp as *const COPYDATASTRUCT) };
    if cds.dwData != COPYDATA_MAGIC {
        return 0;
    }
    let len = cds.cbData as usize;
    if len > MAX_PAYLOAD_BYTES || (len > 0 && cds.lpData.is_null()) {
        return 0;
    }
    let bytes = if len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(cds.lpData.cast::<u8>(), len) }
    };
    let Some((path, order)) = decode_payload(bytes) else {
        return 0;
    };
    if !path.is_empty() {
        crate::open_with_order(hwnd, Path::new(&path), order.as_deref());
    }
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_round_trips_path_and_order() {
        let order = vec!["a.png".to_string(), "b.jpg".to_string()];
        let encoded = encode_payload(Some(Path::new(r"C:\pics\a.png")), Some(&order));
        let (path, decoded_order) = decode_payload(&encoded).expect("valid payload");
        assert!(path.ends_with("a.png"));
        assert_eq!(decoded_order, Some(order));
    }

    #[test]
    fn payload_handles_empty_and_oversized_inputs() {
        assert_eq!(decode_payload(&[]), Some((String::new(), None)));
        let big = vec![b'a'; MAX_PAYLOAD_BYTES + 1];
        assert_eq!(decode_payload(&big), None);
        assert_eq!(decode_payload(&[0xFF, 0xFE]), None);
    }
}
