//! Lock screen wallpaper via WinRT `Windows.System.UserProfile.LockScreen`.
//! Works on Windows 10 & Windows 11 Home/Pro without admin rights or Explorer/Store Settings.

use super::image::image_kind;
use crate::*;
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
};
use windows::{
    Storage::StorageFile,
    System::UserProfile::LockScreen,
    core::HSTRING,
};

const SUPPORTED_EXTS: &[&str] = &["jpg", "jpeg", "png", "bmp", "webp", "tif", "tiff", "jfif", "gif"];
const E_ACCESSDENIED: i32 = 0x8007_0005_u32 as i32;

static BUSY: AtomicBool = AtomicBool::new(false);
static PROBED: AtomicBool = AtomicBool::new(false);
static CURRENT: Mutex<Option<PathBuf>> = Mutex::new(None);

/// One lock screen update at a time; dropping it always releases the lock.
struct Busy;

impl Busy {
    fn take() -> Option<Self> {
        (!BUSY.swap(true, SeqCst)).then_some(Self)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, SeqCst);
    }
}

/// Removes a temporary extension-tagged copy once `LockScreen::SetImageFileAsync` finishes.
struct TempCopy(PathBuf);

impl Drop for TempCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Normalizes a path for `StorageFile::GetFileFromPathAsync`: forward slashes become backslashes and any
/// extended-length `\\?\` prefix is stripped (`\\?\UNC\server\share` becomes `\\server\share`).
pub(crate) fn winrt_file_path(p: &Path) -> String {
    let normalized = p.to_string_lossy().replace('/', "\\");
    if let Some(rest) = normalized.strip_prefix(r"\\?\") {
        if rest.get(..4).is_some_and(|s| s.eq_ignore_ascii_case(r"UNC\")) {
            return format!(r"\\{}", &rest[4..]);
        }
        return rest.to_string();
    }
    normalized
}

fn is_supported_ext(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| SUPPORTED_EXTS.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

fn sniff_image_ext(path: &Path) -> Option<&'static str> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 12];
    let n = f.read(&mut head).ok()?;
    let b = &head[..n];
    if let Some(kind) = image_kind(b) {
        return Some(kind);
    }
    match b {
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => Some("webp"),
        [b'I', b'I', 0x2A, 0x00, ..] | [b'M', b'M', 0x00, 0x2A, ..] => Some("tif"),
        _ => None,
    }
}

/// Validates that `path` exists, is a regular file, and is a supported lock screen image format.
pub(crate) fn validate_lock_image_path(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() || !path.is_file() {
        return Err(tr!("rust_settings.image_file_was_not_found").into());
    }
    let supported = if path.extension().is_some() { is_supported_ext(path) } else { sniff_image_ext(path).is_some() };
    if !supported {
        return Err(tr!("rust_settings.unsupported_image_format_for_the_lock_sc").into());
    }
    Ok(())
}

/// Formats a WinRT HRESULT and message into a localized user-facing error.
fn format_winrt_error(code: i32, detail: &str) -> String {
    if code == E_ACCESSDENIED {
        return tr!("rust_settings.windows_denied_changing_the_lock_screen").into();
    }
    let msg = if detail.trim().is_empty() { format!("0x{:08X}", code as u32) } else { detail.trim().to_string() };
    trf!("rust_settings.could_not_set_lock_screen_wallpaper", msg)
}

/// Applies `path` as the current user's lock screen wallpaper through WinRT `LockScreen::SetImageFileAsync`.
pub(crate) fn apply_file(path: &Path) -> Result<(), String> {
    validate_lock_image_path(path)?;
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // Windows' TranscodedWallpaper has no file extension; copy it briefly with its detected extension so WinRT accepts it.
    let _temp = if abs.extension().is_none() {
        let ext = sniff_image_ext(&abs).unwrap_or("jpg");
        let tmp = std::env::temp_dir().join(format!("winrust-lockscreen-{}.{ext}", std::process::id()));
        std::fs::copy(&abs, &tmp).map_err(|e| format_winrt_error(0, &e.to_string()))?;
        Some(TempCopy(tmp))
    } else {
        None
    };
    let target = _temp.as_ref().map_or(abs.as_path(), |t| t.0.as_path());
    let winrt_path = winrt_file_path(target);
    crate::com::hold_mta();
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(&winrt_path))
        .and_then(|op| op.join())
        .map_err(|e| format_winrt_error(e.code().0, &e.message()))?;
    LockScreen::SetImageFileAsync(&file)
        .and_then(|op| op.join())
        .map_err(|e| format_winrt_error(e.code().0, &e.message()))?;
    Ok(())
}

/// Display name of the current lock screen image (just its file name, or empty when unknown).
pub(crate) fn current_label(path: Option<&Path>) -> String {
    path.and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(hi), Some(lo)) = ((b[i + 1] as char).to_digit(16), (b[i + 2] as char).to_digit(16))
        {
            out.push(((hi << 4) | lo) as u8);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn uri_to_path(raw: &str) -> Option<PathBuf> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let path = if let Some(rest) = s.strip_prefix("file:///").or_else(|| s.strip_prefix("FILE:///")) {
        percent_decode(rest).replace('/', "\\")
    } else if let Some(rest) = s.strip_prefix("file://").or_else(|| s.strip_prefix("FILE://")) {
        format!(r"\\{}", percent_decode(rest).replace('/', "\\"))
    } else {
        s.replace('/', "\\")
    };
    (!path.is_empty()).then(|| PathBuf::from(path))
}

fn read_original_image_file() -> Option<PathBuf> {
    crate::com::hold_mta();
    let uri = LockScreen::OriginalImageFile().ok()?;
    let raw = uri.AbsoluteUri().or_else(|_| uri.RawUri()).ok()?.to_string();
    uri_to_path(&raw).filter(|p| !current_label(Some(p)).is_empty())
}

fn current_text() -> String {
    CURRENT.lock().ok().map(|p| current_label(p.as_deref())).unwrap_or_default()
}

/// Reads the current lock screen image path once in a background thread so opening the Wallpapers page never blocks.
pub(crate) fn refresh(done: impl FnOnce() + Send + 'static) {
    if PROBED.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        if let Some(path) = read_original_image_file() {
            let updated = CURRENT.lock().is_ok_and(|mut cur| {
                if cur.is_none() {
                    *cur = Some(path);
                    true
                } else {
                    false
                }
            });
            if updated {
                done();
            }
        }
    });
}

/// Refreshes the cached filename on the "Choose a lock screen picture…" row in place.
pub(crate) fn sync_row() {
    let text = current_text();
    APP.with_borrow_mut(|a| {
        if let Some(pg) = a.pages.get_mut(WALL_PAGE) {
            for r in &mut pg.rows {
                if let Row::Item(_, val, Cmd::LockWallpaper) = r {
                    *val = text.clone();
                }
            }
        }
    });
}

/// Rows for the Lock screen section on the Wallpapers page.
pub(crate) fn rows() -> Vec<Row> {
    vec![
        Row::Header(tr!("rust_settings.lock_screen").into()),
        Row::Item(tr!("rust_settings.choose_a_lock_screen_picture").into(), current_text(), Cmd::LockWallpaper),
        Row::Item(tr!("rust_settings.use_current_desktop_wallpaper").into(), String::new(), Cmd::LockFromDesktop),
    ]
}

/// Opens the picture picker and applies the chosen image to the lock screen on a background thread.
pub(crate) fn choose(hwnd: HWND) {
    if let Some(file) = sys::pick_file(hwnd, &backdrop::image_filter()) {
        set_from_path(PathBuf::from(file));
    }
}

/// Applies `path` to the lock screen on a background thread and posts a localized confirmation or error to the bottom bar.
pub(crate) fn set_from_path(path: PathBuf) {
    let Some(busy) = Busy::take() else { return };
    std::thread::spawn(move || {
        let done = apply_file(&path);
        drop(busy);
        let msg = match done {
            Ok(()) => {
                if let Ok(mut cur) = CURRENT.lock() {
                    *cur = Some(path.clone());
                }
                let name = current_label(Some(&path));
                trf!("rust_settings.lock_screen_wallpaper_changed", name)
            }
            Err(e) => e,
        };
        note(msg);
    });
}

fn desktop_wallpaper_path() -> Option<PathBuf> {
    if backdrop::chosen().is_none() {
        let solid = winrust_common::reg::get_dword(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers", "BackgroundType") == Some(1);
        let reg_val = sys::string_long(HKEY_CURRENT_USER, r"Control Panel\Desktop", "WallPaper").filter(|s| !s.trim().is_empty());
        if solid && reg_val.is_none() {
            return None;
        }
    }
    backdrop::still().0.filter(|p| p.is_file() && super::color_of(p).is_none())
}

/// Applies the current desktop wallpaper picture to the lock screen, or reports when the desktop has no picture.
pub(crate) fn set_from_desktop() {
    match desktop_wallpaper_path() {
        Some(path) => set_from_path(path),
        None => note(tr!("rust_settings.no_desktop_wallpaper_picture_is_currentl").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winrt_file_path_strips_extended_prefixes_and_normalizes_slashes() {
        assert_eq!(winrt_file_path(Path::new(r"C:\Users\me\wall.jpg")), r"C:\Users\me\wall.jpg");
        assert_eq!(winrt_file_path(Path::new("C:/Users/me/wall.png")), r"C:\Users\me\wall.png");
        assert_eq!(winrt_file_path(Path::new(r"\\?\C:\Users\me\wall.jpg")), r"C:\Users\me\wall.jpg");
        assert_eq!(winrt_file_path(Path::new("//?/C:/Users/me/wall.jpg")), r"C:\Users\me\wall.jpg");
        assert_eq!(winrt_file_path(Path::new(r"\\?\UNC\server\share\img.jpg")), r"\\server\share\img.jpg");
        assert_eq!(winrt_file_path(Path::new(r"\\?\unc\server\share\img.jpg")), r"\\server\share\img.jpg");
        assert_eq!(winrt_file_path(Path::new(r"\\server\share\img.jpg")), r"\\server\share\img.jpg");
        assert_eq!(winrt_file_path(Path::new(r"\\?\D:\Обои\1.jpg")), r"D:\Обои\1.jpg");
        assert_eq!(winrt_file_path(Path::new(r"\\?\D:\壁紙.png")), r"D:\壁紙.png");
    }

    #[test]
    fn validate_lock_image_path_checks_existence_and_extensions() {
        let dir = std::env::temp_dir().join(format!("winrust-lock-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        assert!(validate_lock_image_path(Path::new("")).is_err());
        assert!(validate_lock_image_path(&dir).is_err());
        assert!(validate_lock_image_path(&dir.join("missing.jpg")).is_err());

        for bad in ["notes.txt", "run.exe", "script.rs", "noext"] {
            let p = dir.join(bad);
            std::fs::write(&p, b"not an image").unwrap();
            assert!(validate_lock_image_path(&p).is_err(), "{bad} should be rejected");
        }

        for good in ["a.jpg", "b.JPEG", "c.png", "d.bmp", "e.webp", "f.tif", "g.tiff", "h.jfif", "i.gif"] {
            let p = dir.join(good);
            std::fs::write(&p, b"placeholder").unwrap();
            assert!(validate_lock_image_path(&p).is_ok(), "{good} should be accepted");
        }

        let transcoded = dir.join("TranscodedWallpaper");
        std::fs::write(&transcoded, b"\xFF\xD8\xFF\xE0\x00\x10JFIF").unwrap();
        assert!(validate_lock_image_path(&transcoded).is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn current_label_and_uri_helpers_extract_filenames() {
        assert_eq!(current_label(None), "");
        assert_eq!(current_label(Some(Path::new(""))), "");
        assert_eq!(current_label(Some(Path::new(r"C:\"))), "");
        assert_eq!(current_label(Some(Path::new(r"C:\Users\me\Pictures\sunset.jpg"))), "sunset.jpg");
        assert_eq!(uri_to_path("file:///C:/Users/me/My%20Photo.jpg"), Some(PathBuf::from(r"C:\Users\me\My Photo.jpg")));
        assert_eq!(uri_to_path("file://server/share/img.png"), Some(PathBuf::from(r"\\server\share\img.png")));
        assert_eq!(uri_to_path(""), None);
    }

    #[test]
    fn format_winrt_error_distinguishes_access_denied() {
        let denied = format_winrt_error(E_ACCESSDENIED, "Access is denied.");
        assert!(denied.contains("запретила") || denied.contains("denied"), "{denied}");
        let other = format_winrt_error(0x8007_0057_u32 as i32, "invalid arg");
        assert!(other.contains("invalid arg"), "{other}");
        let empty = format_winrt_error(0x8007_0057_u32 as i32, "   ");
        assert!(empty.contains("0x80070057"), "{empty}");
    }

    #[test]
    fn lock_screen_rows_expose_both_actions_and_are_searchable() {
        let lock_rows = rows();
        assert_eq!(lock_rows.len(), 3);
        assert!(matches!(&lock_rows[0], Row::Header(_)));
        assert!(matches!(&lock_rows[1], Row::Item(_, _, Cmd::LockWallpaper)));
        assert!(matches!(&lock_rows[2], Row::Item(_, _, Cmd::LockFromDesktop)));

        let mut fake: Vec<Page> = (0..PAGE_KEYS.len()).map(|i| Page { title: format!("Page{i}"), rows: vec![] }).collect();
        fake[WALL_PAGE].rows = lock_rows;
        assert!(find::hits_with(&fake, "lockscreen", |_| true).iter().any(|h| h.page == WALL_PAGE));
        assert!(find::hits_with(&fake, "блокировки", |_| true).iter().any(|h| h.page == WALL_PAGE && !h.name.is_empty()));
    }
}
