//! Обложка из локального кэша Dotify: если в каталоге Apple трека нет, берём картинку, которую Dotify уже скачал.
use crate::cover;
use sha2::{Digest, Sha256};
use std::{
    ffi::{c_char, c_int, c_uchar, c_void, CStr, CString},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows::{core::*, Win32::{Foundation::*, System::LibraryLoader::*}};

type Db = c_void;
type Stmt = c_void;
type OpenFn = unsafe extern "C" fn(*const c_char, *mut *mut Db, c_int, *const c_char) -> c_int;
type CloseFn = unsafe extern "C" fn(*mut Db) -> c_int;
type BusyFn = unsafe extern "C" fn(*mut Db, c_int) -> c_int;
type PrepareFn = unsafe extern "C" fn(*mut Db, *const c_char, c_int, *mut *mut Stmt, *mut *const c_char) -> c_int;
type BindFn = unsafe extern "C" fn(*mut Stmt, c_int, *const c_char, c_int, *const c_void) -> c_int;
type StepFn = unsafe extern "C" fn(*mut Stmt) -> c_int;
type ColTextFn = unsafe extern "C" fn(*mut Stmt, c_int) -> *const c_uchar;
type FinalizeFn = unsafe extern "C" fn(*mut Stmt) -> c_int;

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_OPEN_READONLY: c_int = 1;
const MAX_PIC: u64 = 16 << 20;

fn base() -> Option<PathBuf> { std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".dotify")) }

/// Имя файла в кэше Dotify: первые 16 байт SHA-256 от адреса картинки, hex.
pub fn picture_name(url: &str) -> String {
    let d = Sha256::digest(url.as_bytes());
    d[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Обложка из кэша Dotify для этой песни: адрес из dotify.db (только чтение) и картинка из pictures.
pub fn cover(title: &str, artist: &str, size: u32) -> Option<cover::Pic> {
    let base = base()?;
    let urls = unsafe { lookup(&base.join("dotify.db"), title, artist) }?;
    let pics = base.join("pictures");
    for url in urls {
        let name = picture_name(&url);
        // Сначала большая картинка; 160 px хватает для виджета, если большая ещё не скачана.
        for suf in ["-640", "-160"] {
            let path = pics.join(format!("{name}{suf}"));
            let Ok(meta) = std::fs::metadata(&path) else { continue };
            if meta.len() == 0 || meta.len() > MAX_PIC { continue }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            if let Ok(pic) = cover::Pic::decode(&bytes, size) { return Some(pic) }
        }
    }
    None
}

unsafe fn lookup(db_path: &Path, title: &str, artist: &str) -> Option<Vec<String>> {
    unsafe {
        let lib = LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let got = query(lib, db_path, title, artist);
        let _ = FreeLibrary(lib);
        got
    }
}

unsafe fn sym<T: Copy>(lib: HMODULE, name: &[u8]) -> Option<T> {
    let f = unsafe { GetProcAddress(lib, PCSTR(name.as_ptr()))? };
    Some(unsafe { std::mem::transmute_copy(&f) })
}

unsafe fn query(lib: HMODULE, db_path: &Path, title: &str, artist: &str) -> Option<Vec<String>> {
    unsafe {
        let open: OpenFn = sym(lib, b"sqlite3_open_v2\0")?;
        let close: CloseFn = sym(lib, b"sqlite3_close_v2\0")?;
        let busy: BusyFn = sym(lib, b"sqlite3_busy_timeout\0")?;
        let prepare: PrepareFn = sym(lib, b"sqlite3_prepare_v2\0")?;
        let bind: BindFn = sym(lib, b"sqlite3_bind_text\0")?;
        let step: StepFn = sym(lib, b"sqlite3_step\0")?;
        let text: ColTextFn = sym(lib, b"sqlite3_column_text\0")?;
        let finalize: FinalizeFn = sym(lib, b"sqlite3_finalize\0")?;
        let cpath = CString::new(db_path.to_string_lossy().as_bytes()).ok()?;
        let mut db: *mut Db = null_mut();
        if open(cpath.as_ptr(), &mut db, SQLITE_OPEN_READONLY, null()) != SQLITE_OK {
            if !db.is_null() { let _ = close(db); }
            return None;
        }
        let _ = busy(db, 500);
        let urls = (|| {
            let sql = c"SELECT cover_art FROM tracks WHERE title = ?1 COLLATE NOCASE AND artist = ?2 COLLATE NOCASE AND cover_art IS NOT NULL AND cover_art <> '' ORDER BY rowid DESC LIMIT 8";
            let mut stmt: *mut Stmt = null_mut();
            if prepare(db, sql.as_ptr(), -1, &mut stmt, null_mut()) != SQLITE_OK { return None }
            let (tb, ab) = (title.as_bytes(), artist.as_bytes());
            let ok = bind(stmt, 1, tb.as_ptr().cast(), tb.len() as c_int, null()) == SQLITE_OK
                && bind(stmt, 2, ab.as_ptr().cast(), ab.len() as c_int, null()) == SQLITE_OK;
            let mut urls = Vec::new();
            if ok {
                while step(stmt) == SQLITE_ROW {
                    let p = text(stmt, 0);
                    if !p.is_null() && let Ok(s) = CStr::from_ptr(p.cast()).to_str() { urls.push(s.to_string()) }
                }
            }
            let _ = finalize(stmt);
            Some(urls)
        })();
        let _ = close(db);
        urls
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_name_is_the_first_half_of_the_sha256() {
        assert_eq!(picture_name("https://i.scdn.co/image/ab67616d00001e022bd10048454552ce14f671fe"), "22b980cb2a6ce383c1be1050aa821c5c");
        assert_eq!(picture_name("https://i1.sndcdn.com/artworks-IYiQd5RvlQhbLsuY-nMG7gA-t500x500.jpg"), "be0cb2dcb4bb860b241207f675565de9");
    }

    #[test]
    #[ignore]
    fn the_real_cache_answers() {
        let pic = cover("vintage vuitton", "earfzilla", 192).expect("cover from Dotify cache");
        assert_eq!(pic.w, pic.h);
        assert!(pic.w >= 96);
    }
}
