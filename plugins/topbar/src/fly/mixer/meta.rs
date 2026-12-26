//! Process image path, friendly app name cache, indirect display names, and off-thread icon loading.

use super::MixerApp;
use std::collections::{HashMap, HashSet};
use std::mem::{size_of, zeroed};
use std::sync::Mutex;
use windows::{Win32::UI::Shell::SHLoadIndirectString, core::PCWSTR};

static EXE_NAME_CACHE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

pub(super) fn process_image(pid: u32) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

pub(super) fn resolve_display_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with('@') {
        let src: Vec<u16> = trimmed.encode_utf16().chain([0]).collect();
        let mut out = [0u16; 256];
        if unsafe { SHLoadIndirectString(PCWSTR(src.as_ptr()), &mut out, None) }.is_ok() {
            let end = out.iter().position(|&c| c == 0).unwrap_or(out.len());
            let loaded = String::from_utf16_lossy(&out[..end]).trim().to_string();
            if !loaded.is_empty() && !loaded.starts_with('@') {
                return loaded;
            }
        }
        return String::new();
    }
    trimmed.to_string()
}

fn system_sounds_label() -> &'static str {
    t!(
        "Системные звуки", "System sounds",
        ja: "システム サウンド", pt: "Sons do sistema", zh: "系统声音", cs: "Systémové zvuky",
        es: "Sonidos del sistema", de: "Systemklänge", fr: "Sons système", tr: "Sistem sesleri",
        tw: "系統音效", ko: "시스템 소리", uk: "Системні звуки", pl: "Dźwięki systemowe"
    )
}

fn cached_exe_name(exe: &str) -> String {
    let key = exe.to_lowercase();
    if let Ok(guard) = EXE_NAME_CACHE.lock() {
        if let Some(name) = guard.as_ref().and_then(|m| m.get(&key)) {
            return name.clone();
        }
    }
    let resolved = unsafe { crate::apps::version_strings(exe) }
        .into_iter()
        .next()
        .or_else(|| std::path::Path::new(exe).file_stem().and_then(|s| s.to_str()).filter(|s| !s.is_empty()).map(str::to_string))
        .unwrap_or_default();
    if let Ok(mut guard) = EXE_NAME_CACHE.lock() {
        let map = guard.get_or_insert_with(HashMap::new);
        if map.len() >= 256 {
            map.clear();
        }
        map.insert(key, resolved.clone());
    }
    resolved
}

pub(super) fn friendly_name(pid: u32, display: &str, exe: &str) -> String {
    if pid == 0 {
        return system_sounds_label().to_string();
    }
    if !display.is_empty() {
        return display.to_string();
    }
    if !exe.is_empty() {
        let name = cached_exe_name(exe);
        if !name.is_empty() {
            return name;
        }
    }
    format!("PID {pid}")
}

/// Loads `HICON`s for exe paths not yet cached on the UI thread (keys normalized lowercase; safe on a worker thread).
pub(super) fn load_missing_icons(apps: &[MixerApp], known: &HashSet<String>) -> Vec<(String, isize)> {
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for app in apps {
        if app.exe.is_empty() {
            continue;
        }
        let key = app.exe.to_lowercase();
        if known.contains(&key) || !seen.insert(key.clone()) {
            continue;
        }
        let mut sfi: SHFILEINFOW = unsafe { zeroed() };
        let w = crate::wide(&app.exe);
        let ok = unsafe { SHGetFileInfoW(w.as_ptr(), 0, &mut sfi, size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON) } != 0;
        out.push((key, if ok { sfi.hIcon as isize } else { 0 }));
    }
    out
}
