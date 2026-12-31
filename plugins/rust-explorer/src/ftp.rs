//! FTP servers opened in Rust Explorer through Windows Shell's FTP folder.
//! The URL is the virtual path (`ftp://host/path`); listing and opening use the shell's `msieftp` namespace.

use std::{ffi::c_void, net::{TcpStream, ToSocketAddrs}, path::{Path, PathBuf}, time::Duration};
use windows::{core::{w, Error, GUID, Interface, PCWSTR}, Win32::{Foundation::*, System::{Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED, CoUninitialize, IBindCtx}, DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData}, Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE}, Ole::OleGetClipboard, SystemServices::SFGAO_FOLDER}, UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL}}};

pub(crate) struct Entry { pub name: String, pub dir: bool, pub size: Option<u64>, pub time: u64, pub icon: i32 }

fn hex(b: u8) -> Option<u8> {
    match b { b'0'..=b'9' => Some(b - b'0'), b'a'..=b'f' => Some(b - b'a' + 10), b'A'..=b'F' => Some(b - b'A' + 10), _ => None }
}

fn decode(raw: &str) -> String {
    let b = raw.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn encode(segment: &str) -> String {
    let mut out = String::new();
    for b in segment.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') { out.push(b as char); }
        else { out.push_str(&format!("%{b:02X}")); }
    }
    out
}

fn split_path(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in raw.split('/') {
        let s = decode(part);
        match s.as_str() {
            "" | "." => {}
            ".." => { out.pop(); }
            _ => out.push(encode(&s)),
        }
    }
    out
}

/// Canonical `ftp://host[:port]/path` for an address typed or parsed by the shell; None for other text.
pub(crate) fn normalize(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if !raw.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("ftp:")) || raw.chars().any(char::is_control) { return None; }
    let rest = raw[4..].replace('\\', "/");
    let rest = rest.trim_start_matches('/');
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    if authority.is_empty() || authority.chars().any(char::is_whitespace) { return None; }
    let path = split_path(path).join("/");
    Some(if path.is_empty() { format!("ftp://{authority}") } else { format!("ftp://{authority}/{path}") })
}

pub(crate) fn is_ftp(p: &Path) -> bool { p.to_string_lossy().get(..6).is_some_and(|s| s.eq_ignore_ascii_case("ftp://")) }

fn authority_and_path(p: &Path) -> Option<(String, String)> {
    let s = p.to_string_lossy();
    let rest = s.get(..6).filter(|s| s.eq_ignore_ascii_case("ftp://")).map(|_| &s[6..])?;
    let (a, path) = rest.split_once('/').unwrap_or((rest, ""));
    (!a.is_empty()).then(|| (a.to_string(), path.to_string()))
}

pub(crate) struct Target { pub host: String, pub port: u16, pub user: String, pub pass: String, pub path: String }

/// Connection details and decoded remote path of an FTP URL.
pub(crate) fn target(p: &Path) -> Option<Target> {
    let (authority, path) = authority_and_path(p)?;
    let (userinfo, hostport) = authority.rsplit_once('@').map_or((None, authority.as_str()), |(u, h)| (Some(u), h));
    let (user, pass) = match userinfo {
        Some(u) => {
            let (u, p) = u.split_once(':').unwrap_or((u, "anonymous@"));
            (decode(u), decode(p))
        }
        None => ("anonymous".into(), "anonymous@".into()),
    };
    let (host, port) = host_port(hostport)?;
    let segs: Vec<String> = path.split('/').filter(|s| !s.is_empty()).map(decode).collect();
    let path = if segs.is_empty() { "/".into() } else { format!("/{}", segs.join("/")) };
    if [&user, &pass, &path].iter().any(|s| s.chars().any(|c| c == '\r' || c == '\n')) { return None; }
    Some(Target { host, port, user, pass, path })
}

/// The final decoded name of an FTP URL, or None for the server root.
pub(crate) fn file_name(p: &Path) -> Option<String> {
    let (_, path) = authority_and_path(p)?;
    path.rsplit('/').next().filter(|s| !s.is_empty()).map(decode)
}

fn with_item<T>(url: &str, f: impl FnOnce(&IShellItem) -> Option<T>) -> Option<T> {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let result = item(url).and_then(|it| f(&it));
    if com { unsafe { CoUninitialize() }; }
    result
}

pub(crate) fn is_dir(p: &Path) -> Option<bool> {
    with_item(&p.to_string_lossy(), |it| unsafe { it.GetAttributes(SFGAO_FOLDER) }.ok().map(|a| a.0 & SFGAO_FOLDER.0 != 0))
}

fn with_clipboard<T>(f: impl FnOnce() -> Option<T>) -> Option<T> {
    let mut tries = 0;
    loop {
        if unsafe { OpenClipboard(None) }.is_ok() { break; }
        tries += 1;
        if tries == 10 { return None; }
        std::thread::sleep(Duration::from_millis(20));
    }
    let result = f();
    let _ = unsafe { CloseClipboard() };
    result
}

/// Puts FTP URLs on the clipboard in Rust Explorer's own format; pasting downloads them with the Rust FTP client.
pub(crate) fn clip_set(h: *mut c_void, paths: &[PathBuf]) -> bool {
    let text = paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n");
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(Some(HWND(h))).is_err() { return false; }
        let put = (|| {
            EmptyClipboard().ok()?;
            let hg = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).ok()?;
            let p = GlobalLock(hg) as *mut u16;
            if p.is_null() { let _ = windows::Win32::Foundation::GlobalFree(Some(hg)); return None; }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
            let _ = GlobalUnlock(hg);
            let fmt = RegisterClipboardFormatW(w!("WinRustFtpPaths")) as u32;
            if SetClipboardData(fmt, Some(HANDLE(hg.0))).is_err() {
                let _ = windows::Win32::Foundation::GlobalFree(Some(hg));
                return None;
            }
            Some(())
        })();
        let _ = CloseClipboard();
        put.is_some()
    }
}

/// Whether Rust Explorer's own FTP clipboard format is on the clipboard.
pub(crate) fn clip_available() -> bool {
    unsafe { IsClipboardFormatAvailable(RegisterClipboardFormatW(w!("WinRustFtpPaths")) as u32).is_ok() }
}

/// FTP URLs copied in Rust Explorer, if they are still on the clipboard.
pub(crate) fn clip_get() -> Option<Vec<PathBuf>> {
    unsafe {
        let fmt = RegisterClipboardFormatW(w!("WinRustFtpPaths")) as u32;
        if IsClipboardFormatAvailable(fmt).is_err() { return None; }
    }
    with_clipboard(|| unsafe {
        let fmt = RegisterClipboardFormatW(w!("WinRustFtpPaths")) as u32;
        let data = GetClipboardData(fmt).ok()?;
        let hg = HGLOBAL(data.0);
        let p = GlobalLock(hg) as *const u16;
        if p.is_null() { return None; }
        let units = std::slice::from_raw_parts(p, GlobalSize(hg) / 2);
        let text = units.split(|&c| c == 0).next().map(String::from_utf16_lossy)?;
        let _ = GlobalUnlock(hg);
        let paths: Vec<PathBuf> = text.lines().filter_map(normalize).map(PathBuf::from).collect();
        (!paths.is_empty()).then_some(paths)
    })
}

/// Shell items on the clipboard when they are FTP items (e.g. copy from the Shell menu), for Rust transfer instead.
pub(crate) fn clipboard_ftp_items() -> Option<Vec<PathBuf>> {
    unsafe {
        let data = OleGetClipboard().ok()?;
        let items: IShellItemArray = SHCreateShellItemArrayFromDataObject(&data).ok()?;
        let n = items.GetCount().ok()?;
        if n == 0 { return None; }
        let mut out = Vec::with_capacity(n as usize);
        for i in 0..n {
            let it = items.GetItemAt(i).ok()?;
            let raw = crate::sh::name_of(&it, SIGDN_DESKTOPABSOLUTEPARSING)?;
            out.push(PathBuf::from(normalize(&raw)?));
        }
        Some(out)
    }
}

/// Canonical virtual path for `name` inside `dir`.
pub(crate) fn join(dir: &Path, name: &str) -> PathBuf {
    PathBuf::from(format!("{}/{}", dir.to_string_lossy().trim_end_matches('/'), encode(name)))
}

/// URL of the folder above `p`; None at the server root.
pub(crate) fn parent(p: &Path) -> Option<PathBuf> {
    let (authority, path) = authority_and_path(p)?;
    if path.is_empty() { return None; }
    let up = path.rsplit_once('/').map_or("", |(up, _)| up);
    Some(PathBuf::from(if up.is_empty() { format!("ftp://{authority}") } else { format!("ftp://{authority}/{up}") }))
}

pub(crate) fn label(p: &Path) -> String {
    let Some((authority, path)) = authority_and_path(p) else { return p.to_string_lossy().into_owned() };
    let host = authority.rsplit('@').next().unwrap_or(&authority);
    match path.rsplit('/').next().filter(|s| !s.is_empty()) {
        Some(last) => decode(last),
        None => host.to_string(),
    }
}

fn child_name(c: &IShellItem) -> Option<String> {
    let raw = unsafe { crate::sh::name_of(c, SIGDN_DESKTOPABSOLUTEPARSING) }?;
    let url = normalize(&raw)?;
    let (_, path) = authority_and_path(Path::new(&url))?;
    path.rsplit('/').next().filter(|s| !s.is_empty()).map(decode)
}

pub(crate) fn crumbs(p: &Path) -> Option<Vec<(String, PathBuf)>> {
    let (authority, path) = authority_and_path(p)?;
    let host = authority.rsplit('@').next().unwrap_or(&authority).to_string();
    let mut out = vec![(host, PathBuf::from(format!("ftp://{authority}")))];
    let mut url = format!("ftp://{authority}");
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        url.push('/');
        url.push_str(seg);
        out.push((decode(seg), PathBuf::from(&url)));
    }
    Some(out)
}

fn item(url: &str) -> Option<IShellItem> {
    let wide: Vec<u16> = url.encode_utf16().chain([0]).collect();
    unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None::<&IBindCtx>) }.ok()
}

const PKEY_DATE_MODIFIED: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac), pid: 14 };

unsafe fn item_time(it: &IShellItem) -> u64 {
    let Ok(it2) = it.cast::<IShellItem2>() else { return 0 };
    let Ok(ft) = (unsafe { it2.GetFileTime(&PKEY_DATE_MODIFIED) }) else { return 0 };
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

fn host_port(authority: &str) -> Option<(String, u16)> {
    let host = authority.rsplit('@').next().unwrap_or(authority);
    if let Some(rest) = host.strip_prefix('[') {
        let (h, tail) = rest.split_once(']')?;
        let port = tail.strip_prefix(':').and_then(|p| p.parse().ok()).unwrap_or(21);
        return (!h.is_empty()).then(|| (h.to_string(), port));
    }
    match host.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => {
            let port = p.parse().ok()?;
            (!h.is_empty()).then(|| (h.to_string(), port))
        }
        _ => (!host.is_empty()).then(|| (host.to_string(), 21)),
    }
}

/// Fail before Shell waits on a dead host: a local TCP check gives a useful error instead of an empty folder.
fn reachable(dir: &Path) -> std::result::Result<(), Option<i32>> {
    let (authority, _) = authority_and_path(dir).ok_or(None)?;
    let (host, port) = host_port(&authority).ok_or(Some(10060))?;
    let addrs = (host.as_str(), port).to_socket_addrs().map_err(|e| Some(e.raw_os_error().unwrap_or(11001)))?;
    let mut last = 10060;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, Duration::from_secs(3)) {
            Ok(_) => return Ok(()),
            Err(e) => last = e.raw_os_error().unwrap_or(last),
        }
    }
    Err(Some(last))
}

/// Rows of an FTP folder; COM is initialized on this worker thread for the Shell FTP namespace.
pub(crate) fn rows(dir: &Path) -> std::result::Result<Vec<Entry>, Option<i32>> {
    reachable(dir)?;
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let result = (|| {
        let it = item(&dir.to_string_lossy()).ok_or(None)?;
        let kids = unsafe { crate::sh::children(&it) }.ok_or(None)?;
        Ok(kids.iter().filter_map(|c| {
            let name = child_name(c).or_else(|| unsafe { crate::sh::name_of(c, SIGDN_NORMALDISPLAY) })?;
            let is_dir = unsafe { c.GetAttributes(SFGAO_FOLDER) }.is_ok_and(|a| a.0 & SFGAO_FOLDER.0 != 0);
            let size = if is_dir { None } else { unsafe { crate::sh::item_size(c) } };
            let time = unsafe { item_time(c) };
            let icon = unsafe { crate::sh::item_icon(c) };
            Some(Entry { name, dir: is_dir, size, time, icon })
        }).collect())
    })();
    if com { unsafe { CoUninitialize() }; }
    result
}

/// Opens an FTP file through its Shell item, as Explorer does (the shell copies it out first).
pub(crate) fn open_item(h: *mut c_void, p: &Path) -> windows::core::Result<()> {
    let it = item(&p.to_string_lossy()).ok_or_else(|| Error::from(E_FAIL))?;
    unsafe {
        let pidl = SHGetIDListFromObject(&it)?;
        let mut ei = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_IDLIST, hwnd: HWND(h), lpIDList: pidl as *mut c_void, nShow: SW_SHOWNORMAL.0, ..Default::default() };
        let r = ShellExecuteExW(&mut ei);
        CoTaskMemFree(Some(pidl as *const c_void));
        r
    }
}

pub(crate) fn properties(h: *mut c_void, p: &Path) -> windows::core::Result<()> {
    let it = item(&p.to_string_lossy()).ok_or_else(|| Error::from(E_FAIL))?;
    unsafe {
        let pidl = SHGetIDListFromObject(&it)?;
        let mut ei = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_INVOKEIDLIST, hwnd: HWND(h), lpVerb: w!("properties"), lpIDList: pidl as *mut c_void, nShow: SW_SHOWNORMAL.0, ..Default::default() };
        let r = ShellExecuteExW(&mut ei);
        CoTaskMemFree(Some(pidl as *const c_void));
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ftp_addresses_are_canonical_virtual_paths() {
        for (raw, url) in [
            (r"ftp:\\192.168.88.1", "ftp://192.168.88.1"),
            (r"FTP:\192.168.88.1:2121\Download", "ftp://192.168.88.1:2121/Download"),
            ("ftp://user:pass@192.168.88.1/", "ftp://user:pass@192.168.88.1"),
            ("ftp://host/My Folder/../DCIM/", "ftp://host/DCIM"),
            ("ftp://host/My Folder/File Name", "ftp://host/My%20Folder/File%20Name"),
        ] { assert_eq!(normalize(raw).as_deref(), Some(url), "{raw}"); }
        for raw in ["ftp:", r"ftp:\\", "ftp://host name", "ftps://host", "ftp.txt", r"C:\ftp", "ftp://host/a\nb"] {
            assert_eq!(normalize(raw), None, "{raw}");
        }
    }

    #[test]
    fn ftp_target_decodes_credentials_and_path() {
        let t = target(Path::new("ftp://user:p%40ss@host:2121/My%20Folder/a.bin")).unwrap();
        assert_eq!((t.host.as_str(), t.port, t.user.as_str(), t.pass.as_str(), t.path.as_str()), ("host", 2121, "user", "p@ss", "/My Folder/a.bin"));
        assert_eq!(file_name(Path::new("ftp://host/My%20Folder/a.bin")).as_deref(), Some("a.bin"));
        assert_eq!(file_name(Path::new("ftp://host")), None);
    }

    #[test]
    fn ftp_host_and_port_parse_from_the_authority() {
        assert_eq!(host_port("192.168.88.1"), Some(("192.168.88.1".into(), 21)));
        assert_eq!(host_port("user:pass@192.168.88.1:2121"), Some(("192.168.88.1".into(), 2121)));
        assert_eq!(host_port("[::1]:2221"), Some(("::1".into(), 2221)));
        assert_eq!(host_port(""), None);
    }

    #[test]
    fn ftp_paths_join_and_go_up() {
        let root = Path::new("ftp://host:2121");
        let child = join(root, "My Folder");
        assert_eq!(child, PathBuf::from("ftp://host:2121/My%20Folder"));
        assert_eq!(join(&child, "a.bin"), PathBuf::from("ftp://host:2121/My%20Folder/a.bin"));
        assert_eq!(parent(&child), Some(root.into()));
        assert_eq!(parent(root), None);
        assert_eq!(label(&child), "My Folder");
        assert_eq!(crumbs(&child), Some(vec![
            ("host:2121".into(), root.into()),
            ("My Folder".into(), child.clone()),
        ]));
    }
}
