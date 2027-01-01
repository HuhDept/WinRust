//! Windows registered file type names for the Type column, cached per extension.

use crate::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

const MAX_TYPE_CACHE: usize = 4096;
const MAX_CACHED_EXT_LEN: usize = 64;
const MAX_PATH_WCHARS: usize = 260;

static TYPE_CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static TYPE_CACHE_GEN: AtomicU64 = AtomicU64::new(0);

fn cache_lock() -> MutexGuard<'static, HashMap<String, String>> {
    TYPE_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|e| e.into_inner())
}

struct ComGuard(bool);

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 { unsafe { windows::Win32::System::Com::CoUninitialize(); } }
    }
}

/// Drops cached extension type names so file-association changes or F5 refreshes pick up updated names.
pub(crate) fn clear_type_cache() {
    TYPE_CACHE_GEN.fetch_add(1, Ordering::AcqRel);
    cache_lock().clear();
}

/// Queries Windows for the registered display name of `ext` (without leading dot) without touching the disk.
fn windows_type_name(ext: &str) -> Option<String> {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_TYPENAME, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW};
    if ext.is_empty() || ext.contains(['\0', '\\', '/', ':', '*', '?', '"', '<', '>', '|']) { return None; }
    let probe = format!("a.{ext}");
    let wide: Vec<u16> = probe.encode_utf16().chain([0]).collect();
    if wide.len() > MAX_PATH_WCHARS { return None; }
    // SHGetFileInfoW requires COM on the calling thread; S_OK / S_FALSE are balanced by ComGuard,
    // while RPC_E_CHANGED_MODE leaves the thread's existing apartment untouched.
    let _com = ComGuard(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok());
    let mut fi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    // SAFETY: `wide` is null-terminated UTF-16 within MAX_PATH and `fi` is a zero-initialized `SHFILEINFOW` of exact size.
    // `SHGFI_USEFILEATTRIBUTES` queries only the registered type name without touching disk or allocating an HICON.
    let ok = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            FILE_ATTRIBUTE_NORMAL,
            &mut fi,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES,
        )
    };
    if ok == 0 { return None; }
    let end = fi.szTypeName.iter().position(|&c| c == 0).unwrap_or(fi.szTypeName.len());
    let text = String::from_utf16_lossy(&fi.szTypeName[..end]);
    let trimmed = text.trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

fn cached_type_name(ext: &str) -> String {
    let key = ext.to_lowercase();
    if key.len() <= MAX_CACHED_EXT_LEN {
        if let Some(hit) = cache_lock().get(&key).cloned() {
            return hit;
        }
    }
    let epoch = TYPE_CACHE_GEN.load(Ordering::Acquire);
    let val = windows_type_name(&key).unwrap_or_else(|| trf!("rust_explorer.file", ext.to_uppercase()));
    if key.len() <= MAX_CACHED_EXT_LEN {
        let mut map = cache_lock();
        if TYPE_CACHE_GEN.load(Ordering::Acquire) == epoch {
            if map.len() >= MAX_TYPE_CACHE { map.clear(); }
            map.insert(key, val.clone());
        }
    }
    val
}

fn type_text_with(name: &str, dir: bool, lookup: impl Fn(&str) -> String) -> String {
    if dir && name.starts_with(r"\\") && unc_server(Path::new(name)).is_some() { return tr!("rust_explorer.computer").into(); }
    if dir { return tr!("rust_explorer.file_folder").into(); }
    let file = name.rsplit('\\').next().unwrap_or(name);
    match file.rsplit_once('.') {
        Some((stem, e)) if !stem.is_empty() && !e.is_empty() => lookup(e),
        _ => tr!("rust_explorer.file_2").into(),
    }
}

/// Explorer's "Type" column: folders, computers, extensionless files, or Windows' registered type name (cached per extension).
pub(crate) fn type_text(name: &str, dir: bool) -> String {
    type_text_with(name, dir, cached_type_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_text_with_handles_special_entries_and_registered_names() {
        let lookup = |e: &str| match e.to_ascii_lowercase().as_str() {
            "exe" => "Application".into(),
            "dll" => "Application extension".into(),
            other => trf!("rust_explorer.file", other.to_uppercase()),
        };
        assert_eq!(type_text_with("x", true, lookup), "Папка с файлами");
        assert_eq!(type_text_with(r"\\fileserver", true, lookup), "Компьютер");
        assert_eq!(type_text_with(".gitignore", false, lookup), "Файл");
        assert_eq!(type_text_with("Makefile", false, lookup), "Файл");
        assert_eq!(type_text_with("trailing.", false, lookup), "Файл");
        assert_eq!(type_text_with("app.exe", false, lookup), "Application");
        assert_eq!(type_text_with("APP.EXE", false, lookup), "Application");
        assert_eq!(type_text_with("library.dll", false, lookup), "Application extension");
        assert_eq!(type_text_with(r"C:\d\b.tar.gz", false, lookup), "Файл GZ");
    }

    #[test]
    fn windows_type_name_rejects_invalid_and_overlong_extensions() {
        assert_eq!(windows_type_name(""), None);
        assert_eq!(windows_type_name("a/b"), None);
        assert_eq!(windows_type_name("a:b"), None);
        assert_eq!(windows_type_name(&"x".repeat(MAX_PATH_WCHARS)), None);
    }

    #[test]
    fn windows_registered_type_names_put_apps_before_dlls_and_cache_clears() {
        let exe = type_text("app.exe", false);
        let dll = type_text("library.dll", false);
        assert!(!exe.is_empty() && !dll.is_empty());
        assert_ne!(exe, trf!("rust_explorer.file", "EXE"), ".exe should use Windows' registered type name");
        assert_eq!(exe, type_text("APP.EXE", false), "extension lookup must be case-insensitive");
        assert!(crate::listing::type_key("app.exe", false) < crate::listing::type_key("library.dll", false));
        let sentinel = "winrust_clear_test_ext";
        let _ = type_text(&format!("probe.{sentinel}"), false);
        assert!(cache_lock().contains_key(sentinel));
        let gen_before = TYPE_CACHE_GEN.load(Ordering::Acquire);
        clear_type_cache();
        assert!(TYPE_CACHE_GEN.load(Ordering::Acquire) > gen_before);
        assert!(!cache_lock().contains_key(sentinel));
    }
}
