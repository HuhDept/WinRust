//! Icon lookup for packaged app extensions: icon resource locations and indirect package logos.

use std::{collections::HashMap, path::PathBuf, ptr};
use windows_sys::Win32::{
    Graphics::Gdi::{DeleteObject, HBITMAP, HGDIOBJ},
    UI::Shell::SHLoadIndirectString,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum MenuIcon {
    Location(String),
    Image(PathBuf),
}

/// Resolves an `IExplorerCommand::GetIcon` location or a package logo into a drawable icon source.
pub(super) fn resolve(location: &str) -> Option<MenuIcon> {
    let raw = location.trim();
    if raw.is_empty() { return None; }
    let resolved = if raw.starts_with('@') { indirect(raw)? } else { raw.to_string() };
    if resolved.trim().is_empty() { return None; }
    let (path, _) = split_location(&resolved);
    if path.to_ascii_lowercase().ends_with(".png") {
        return Some(MenuIcon::Image(PathBuf::from(path)));
    }
    Some(MenuIcon::Location(resolved))
}

fn indirect(source: &str) -> Option<String> {
    let wide: Vec<u16> = source.encode_utf16().chain([0]).collect();
    let mut buf = vec![0u16; 2048];
    let hr = unsafe { SHLoadIndirectString(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, ptr::null()) };
    if hr < 0 { return None; }
    let end = buf.iter().position(|&c| c == 0)?;
    Some(String::from_utf16_lossy(&buf[..end]))
}

/// Splits a shell icon location such as `path,index` or `"path with spaces",index`.
fn split_location(loc: &str) -> (&str, i32) {
    let loc = loc.trim();
    if let Some(rest) = loc.strip_prefix('"')
        && let Some(end) = rest.find('"')
    {
        let path = &rest[..end];
        let index = rest[end + 1..].trim().strip_prefix(',').and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        return (path, index);
    }
    if let Some((path, index)) = loc.rsplit_once(',')
        && let Ok(index) = index.trim().parse::<i32>()
    {
        return (path.trim().trim_matches('"'), index);
    }
    (loc.trim_matches('"'), 0)
}

/// Bitmaps made for one open menu. Dropping the cache deletes them.
#[derive(Default)]
pub(super) struct IconBitmaps {
    cache: HashMap<String, HBITMAP>,
}

impl IconBitmaps {
    pub(super) fn get(&mut self, location: &str) -> HBITMAP {
        if let Some(&bitmap) = self.cache.get(location) { return bitmap; }
        let (path, index) = split_location(location);
        let bitmap = if path.is_empty() { ptr::null_mut() } else { unsafe { crate::openwith::icon_bitmap(path, index) } };
        if !bitmap.is_null() {
            self.cache.insert(location.to_string(), bitmap);
        }
        bitmap
    }
}

impl Drop for IconBitmaps {
    fn drop(&mut self) {
        for (_, bitmap) in self.cache.drain() {
            unsafe { DeleteObject(bitmap as HGDIOBJ); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_locations_split_paths_and_indexes() {
        assert_eq!(split_location(r"C:\Windows\notepad.exe,-2"), (r"C:\Windows\notepad.exe", -2));
        assert_eq!(split_location(r"C:\Program Files\A, B\app.exe, 7"), (r"C:\Program Files\A, B\app.exe", 7));
        assert_eq!(split_location(r#""C:\Program Files\A.exe",0"#), (r"C:\Program Files\A.exe", 0));
        assert_eq!(split_location(r"C:\Windows\notepad.exe"), (r"C:\Windows\notepad.exe", 0));
        assert_eq!(split_location(r#""C:\Windows\notepad.exe""#), (r"C:\Windows\notepad.exe", 0));
    }

    #[test]
    fn plain_locations_pick_an_image_or_an_icon_resource() {
        assert_eq!(resolve("   "), None);
        assert_eq!(resolve(r"C:\apps\Logo.PNG"), Some(MenuIcon::Image(PathBuf::from(r"C:\apps\Logo.PNG"))));
        assert_eq!(resolve(r"C:\apps\app.exe,-2"), Some(MenuIcon::Location(r"C:\apps\app.exe,-2".into())));
    }
}
