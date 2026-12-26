//! Minimal WinHTTP GET client for the Weather widget (blocking; never call on the UI thread).

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Blocking HTTPS GET, max 64 KB, 12 s total. Must not run on the UI thread.
pub fn http_get(url: &str) -> Result<String, ()> {
    let rest = url.strip_prefix("https://").ok_or(())?;
    let (host, path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (rest, "/".to_string()),
    };
    if host.is_empty() {
        return Err(());
    }
    unsafe {
        let session = Handle(WinHttpOpen(wide("WinRustWidgets/1.0").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0));
        if session.0.is_null() {
            return Err(());
        }
        WinHttpSetTimeouts(session.0, 6000, 6000, 6000, 12000);
        let protocols: u32 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
        WinHttpSetOption(session.0, WINHTTP_OPTION_SECURE_PROTOCOLS, (&protocols as *const u32).cast(), 4);
        let conn = Handle(WinHttpConnect(session.0, wide(host).as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0));
        if conn.0.is_null() {
            return Err(());
        }
        let req = Handle(WinHttpOpenRequest(conn.0, wide("GET").as_ptr(), wide(&path).as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE));
        if req.0.is_null() {
            return Err(());
        }
        if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(req.0, null_mut()) == 0 {
            return Err(());
        }
        let mut code: u32 = 0;
        let mut len = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(req.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&mut code as *mut u32).cast(), &mut len, null_mut()) == 0
            || code != 200
        {
            return Err(());
        }
        let mut out: Vec<u8> = Vec::with_capacity(4096);
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(req.0, &mut avail) == 0 || avail == 0 {
                break;
            }
            let take = avail.min(16 * 1024) as usize;
            let mut buf = vec![0u8; take];
            let mut read: u32 = 0;
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), take as u32, &mut read) == 0 || read == 0 {
                break;
            }
            out.extend_from_slice(&buf[..read as usize]);
            if out.len() > 64 * 1024 {
                return Err(());
            }
        }
        String::from_utf8(out).map_err(|_| ())
    }
}
