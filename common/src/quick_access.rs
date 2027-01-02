//! The ordered Quick access list of the file manager, read by the file picker too.
use crate::tr;
use std::{env, fs, io, os::windows::ffi::OsStrExt, path::{Path, PathBuf}};
use windows_sys::Win32::{Globalization::{CSTR_EQUAL, CompareStringOrdinal}, UI::Shell::{FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos}};

pub const HEADER: &str = "# WinRust Quick access v1";

pub struct KnownFolder { pub path: PathBuf, pub label: &'static str, pub glyph: &'static str }

/// Standard Windows known folders. Paths are not probed on disk so startup never stalls on offline or cloud folders.
pub fn known_folders() -> Vec<KnownFolder> {
    [
        (&FOLDERID_Desktop, tr!("rust_explorer.desktop_2"), "\u{E7F4}"),
        (&FOLDERID_Downloads, tr!("rust_explorer.downloads_2"), "\u{E896}"),
        (&FOLDERID_Documents, tr!("rust_explorer.documents_2"), "\u{E8A5}"),
        (&FOLDERID_Pictures, tr!("rust_explorer.pictures_2"), "\u{E91B}"),
        (&FOLDERID_Music, tr!("rust_explorer.music"), "\u{E8D6}"),
        (&FOLDERID_Videos, tr!("rust_explorer.videos"), "\u{E714}"),
    ].into_iter().filter_map(|(id, label, glyph)| {
        let path = crate::launch::known_folder_opt(id).and_then(|p| normalize(Path::new(&p)))?;
        Some(KnownFolder { path, label, glyph })
    }).collect()
}

pub fn heading() -> &'static str {
    tr!("rust_explorer.quick_access")
}

/// The name a pin is shown by: a known folder's own, else the last part of the path (all of a drive or a share).
pub fn title(path: &Path, folders: &[KnownFolder]) -> String {
    match folders.iter().find(|f| same_path(&f.path, path)) {
        Some(f) => f.label.into(),
        None => path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned(),
    }
}

/// The list, one path per line below `HEADER`. Written by the file manager only.
pub fn file() -> io::Result<PathBuf> {
    env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"WinRust\rust-explorer-pins.txt"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA is not available"))
}

pub fn normalize(path: &Path) -> Option<PathBuf> {
    let text = path.to_str()?;
    if text.contains(['\r', '\n', '\0']) { return None; }
    if let Some(server) = unc_server_root(text) {
        // `\\server` (a share server's root) is not "absolute" to std::path, but is a valid pin.
        return Some(PathBuf::from(format!(r"\\{server}")));
    }
    if !path.is_absolute() { return None; }
    // Normalize without resolving the target, which may be a disconnected share.
    Some(std::path::absolute(path).ok()?.components().collect())
}

/// The server name of a bare `\\server` (or `//server`) path, if that is all the path is.
fn unc_server_root(text: &str) -> Option<&str> {
    let rest = text.strip_prefix(r"\\").or_else(|| text.strip_prefix("//"))?;
    if rest.starts_with(['?', '.', '\\', '/']) { return None; }
    let server = rest.trim_end_matches(['\\', '/']);
    if server.is_empty() || server.contains(['\\', '/']) { return None; }
    Some(server)
}

/// Compare paths that have already been normalized at input.
pub fn same_path(a: &Path, b: &Path) -> bool {
    let (a, b): (Vec<u16>, Vec<u16>) = (a.as_os_str().encode_wide().collect(), b.as_os_str().encode_wide().collect());
    unsafe { CompareStringOrdinal(a.as_ptr(), a.len() as i32, b.as_ptr(), b.len() as i32, 1) == CSTR_EQUAL }
}

fn defaults(folders: &[KnownFolder]) -> Vec<PathBuf> {
    let mut paths = Vec::<PathBuf>::new();
    for folder in folders {
        if !paths.iter().any(|p| same_path(p, &folder.path)) { paths.push(folder.path.clone()); }
    }
    paths
}

fn decode(text: &str, folders: &[KnownFolder]) -> io::Result<Vec<PathBuf>> {
    let mut lines = text.trim_start_matches('\u{feff}').lines().peekable();
    let explicit = lines.peek() == Some(&HEADER);
    let mut paths = if explicit {
        lines.next();
        Vec::new()
    } else if lines.peek().is_some_and(|line| line.starts_with("# WinRust Quick access")) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Unsupported Quick access file version"));
    } else {
        defaults(folders)
    };
    for line in lines {
        let Some(path) = normalize(Path::new(if explicit { line } else { line.trim() })) else { continue };
        if !paths.iter().any(|p| same_path(p, &path)) { paths.push(path); }
    }
    Ok(paths)
}

pub fn read(file: &Path, folders: &[KnownFolder]) -> io::Result<Vec<PathBuf>> {
    match fs::read_to_string(file) {
        Ok(text) => decode(&text, folders),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(defaults(folders)),
        Err(e) => Err(e),
    }
}

pub fn load(folders: &[KnownFolder]) -> Vec<PathBuf> {
    file().and_then(|f| read(&f, folders)).unwrap_or_else(|_| defaults(folders))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders() -> [KnownFolder; 2] {
        [KnownFolder { path: r"C:\Users\ex\Desktop".into(), label: "Desktop", glyph: "" },
            KnownFolder { path: r"D:\My Pictures".into(), label: "Pictures", glyph: "" }]
    }

    #[test]
    fn legacy_pins_keep_defaults_and_skip_duplicate_spellings() {
        let paths = decode("d:/MY PICTURES/\r\nE:\\目录\r\nE:\\目录\\.\\\r\n", &folders()).unwrap();
        assert_eq!(paths, [PathBuf::from(r"C:\Users\ex\Desktop"), r"D:\My Pictures".into(), r"E:\目录".into()]);
    }

    #[test]
    fn an_explicit_list_preserves_order_and_can_remove_all_defaults() {
        let paths = decode(&format!("\u{feff}{HEADER}\r\n\\\\server\\share\\文件夹\r\nD:\\My Pictures\r\n"), &folders()).unwrap();
        assert_eq!(paths, [PathBuf::from(r"\\server\share\文件夹"), r"D:\My Pictures".into()]);
        assert!(decode(&format!("{HEADER}\n"), &folders()).unwrap().is_empty());
        assert!(decode("# WinRust Quick access v2\n", &folders()).is_err());
    }

    #[test]
    fn a_share_server_root_is_a_valid_pin() {
        let paths = decode(&format!("{HEADER}\r\n\\\\server\r\n\\\\Server\\\r\n//server/share/Sub\r\n\\\\server\\share\r\n"), &folders()).unwrap();
        assert_eq!(paths, [PathBuf::from(r"\\server"), PathBuf::from(r"\\server\share\Sub"), PathBuf::from(r"\\server\share\")]);
        assert!(normalize(Path::new(r"\server")).is_none());
        assert!(normalize(Path::new(r"\\")).is_none());
    }
}
