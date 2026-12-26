//! Favorite apps: a small local list (%LOCALAPPDATA%\WinRust\desktop-widgets\apps.txt) with native shell icons.

use std::path::Path;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits};
use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};
use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};
use winrust_common::widgets::Kind;
use super::{lock, notify};

pub const MAX_APPS: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub struct IconBits {
    pub w: i32,
    pub h: i32,
    pub bits: Vec<u8>,
}

#[derive(Clone)]
pub struct AppEntry {
    pub path: String,
    pub name: String,
    pub icon: Option<Arc<IconBits>>,
}

#[derive(Clone, Default)]
pub struct Snap {
    pub entries: Vec<AppEntry>,
}

static SNAP: Mutex<Snap> = Mutex::new(Snap { entries: Vec::new() });
static GEN: AtomicU64 = AtomicU64::new(0);

pub fn snapshot() -> Snap {
    lock(&SNAP).clone()
}

fn file_path() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join(r"WinRust\desktop-widgets\apps.txt"))
}

fn read_paths() -> Vec<String> {
    file_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| t.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).take(MAX_APPS).collect())
        .unwrap_or_default()
}

fn write_paths(paths: &[String]) -> Result<(), String> {
    let p = file_path().ok_or_else(|| "LOCALAPPDATA?".to_string())?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let mut text = String::new();
    for p in paths {
        text.push_str(p);
        text.push('\n');
    }
    std::fs::write(&p, text).map_err(|e| e.to_string())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn name_of(path: &str) -> String {
    Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
}

/// Reads the path list and extracts shell icons on a worker thread.
pub fn reload() {
    let token = GEN.fetch_add(1, Relaxed) + 1;
    let _ = std::thread::Builder::new().name("widgets-apps".into()).spawn(move || {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let mut entries = Vec::new();
        for path in read_paths() {
            if !Path::new(&path).is_file() {
                continue;
            }
            let icon = unsafe { extract_icon(&path) }.map(Arc::new);
            entries.push(AppEntry { name: name_of(&path), path, icon });
        }
        if GEN.load(Relaxed) == token {
            *lock(&SNAP) = Snap { entries };
            notify(Kind::Apps);
        }
    });
}

unsafe fn extract_icon(path: &str) -> Option<IconBits> {
    unsafe {
        let wp = wide(path);
        let mut sfi: SHFILEINFOW = std::mem::zeroed();
        if SHGetFileInfoW(wp.as_ptr(), 0, &mut sfi, std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON) == 0 || sfi.hIcon.is_null() {
            return None;
        }
        let mut ii: ICONINFO = std::mem::zeroed();
        if GetIconInfo(sfi.hIcon, &mut ii) == 0 || ii.hbmColor.is_null() {
            if !ii.hbmColor.is_null() {
                DeleteObject(ii.hbmColor);
            }
            if !ii.hbmMask.is_null() {
                DeleteObject(ii.hbmMask);
            }
            DestroyIcon(sfi.hIcon);
            return None;
        }
        let (w, h) = (32i32, 32i32);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0,
            ..std::mem::zeroed()
        };
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = vec![0u8; (w * h * 4) as usize];
        let got = if dc.is_null() { 0 } else { GetDIBits(dc, ii.hbmColor, 0, h as u32, bits.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS) };
        if !dc.is_null() {
            DeleteDC(dc);
        }
        DeleteObject(ii.hbmColor);
        if !ii.hbmMask.is_null() {
            DeleteObject(ii.hbmMask);
        }
        DestroyIcon(sfi.hIcon);
        if got == 0 {
            return None;
        }
        // Some icons come without an alpha channel: make the non-black pixels opaque.
        if bits.chunks_exact(4).all(|p| p[3] == 0) {
            for p in bits.chunks_exact_mut(4) {
                if p[0] | p[1] | p[2] != 0 {
                    p[3] = 255;
                }
            }
        }
        Some(IconBits { w, h, bits })
    }
}

fn valid_target(path: &str) -> bool {
    let p = Path::new(path);
    p.is_file() && p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "exe" | "lnk" | "bat" | "cmd"))
}

/// Adds dropped or picked paths to the list (deduplicated, capped).
pub fn add_paths(paths: Vec<String>) {
    let mut list = read_paths();
    let mut changed = false;
    for p in paths {
        let p = p.trim().trim_matches('"').to_string();
        if !valid_target(&p) || list.iter().any(|x| x.eq_ignore_ascii_case(&p)) {
            continue;
        }
        if list.len() >= MAX_APPS {
            break;
        }
        list.push(p);
        changed = true;
    }
    if changed && write_paths(&list).is_ok() {
        reload();
    }
}

pub fn remove(index: usize) {
    let mut list = read_paths();
    if index < list.len() {
        list.remove(index);
        if write_paths(&list).is_ok() {
            reload();
        }
    }
}

pub fn launch(index: usize) {
    let Some(entry) = lock(&SNAP).entries.get(index).cloned() else { return };
    let _ = std::thread::Builder::new().name("widgets-app-launch".into()).spawn(move || {
        let p = Path::new(&entry.path);
        if p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
            let _ = winrust_common::launch::executable_args(p, &[]);
        } else {
            let _ = winrust_common::launch::program(&entry.path);
        }
    });
}

/// Native Open dialog for adding one program or shortcut (runs on the UI thread; the dialog is modal by design).
pub fn pick_and_add(owner: HWND) {
    unsafe {
        let mut file = [0u16; 1024];
        let filter: Vec<u16> = "Programs\0*.exe;*.lnk;*.bat;*.cmd\0All files\0*.*\0\0".encode_utf16().collect();
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = file.len() as u32;
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) != 0 {
            let end = file.iter().position(|&c| c == 0).unwrap_or(0);
            let path = String::from_utf16_lossy(&file[..end]);
            add_paths(vec![path]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_extensions_are_checked() {
        assert_eq!(name_of(r"C:\Tools\Notepad.exe"), "Notepad");
        assert!(!valid_target(r"C:\does-not-exist.exe"));
        assert!(!valid_target(""));
    }
}
