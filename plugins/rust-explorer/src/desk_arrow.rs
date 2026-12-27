//! The shell's shortcut arrow overlay: %SystemRoot%\System32\imageres.dll icon 163 (the blue arrow in a
//! white rounded square that Explorer puts at the bottom-left of .lnk and .url icons), cached per icon size.
//! Windows' own setting for another arrow, or none (a blank icon), comes first: "Shell Icons" value 29 (#3778).
#![allow(unsafe_op_in_unsafe_fn)]
use std::{cell::RefCell, collections::HashMap, ptr};
use windows_sys::Win32::{Foundation::*, Graphics::{Gdi::HDC, GdiPlus::*}, System::LibraryLoader::*, UI::{Shell::SHDefExtractIconW, WindowsAndMessaging::*}};
use crate::{desk_icons, w};

struct CachedArrow { gp: *mut GpBitmap, _buf: Box<[u32]> }
impl Drop for CachedArrow {
    fn drop(&mut self) { if !self.gp.is_null() { unsafe { GdipDisposeImage(self.gp as *mut GpImage); } } }
}

thread_local! {
    static ARROW: RefCell<HashMap<i32, CachedArrow>> = RefCell::new(HashMap::new());
}

/// True for the file types Windows draws the shortcut arrow on.
pub(crate) fn is_shortcut_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".lnk") || lower.ends_with(".url")
}

/// "file,index" as the registry holds it; the index may be missing or negative (a resource id).
fn icon_location(text: &str) -> Option<(String, i32)> {
    let (file, index) = text.rsplit_once(',').and_then(|(f, i)| Some((f, i.trim().parse().ok()?))).unwrap_or((text, 0));
    let file = crate::newfile::expand_env(file.trim().trim_matches('"'));
    (!file.is_empty()).then_some((file, index))
}

/// The icon Windows is told to use instead of its arrow, scaled to `px`; None when nothing is set or it cannot be read.
unsafe fn load_custom(px: i32) -> Option<(Box<[u32]>, *mut GpBitmap)> {
    let text = winrust_common::reg::get_text(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons", "29")?;
    let (file, index) = icon_location(&text)?;
    load_file(&file, index, px)
}

unsafe fn load_file(file: &str, index: i32, px: i32) -> Option<(Box<[u32]>, *mut GpBitmap)> {
    let mut hi: HICON = ptr::null_mut();
    if SHDefExtractIconW(w(file).as_ptr(), index, 0, &mut hi, ptr::null_mut(), px as u32 & 0xFFFF) != 0 || hi.is_null() { return None; }
    let ext = desk_icons::hicon_pixels(hi);
    DestroyIcon(hi);
    let (sw, sh, src) = ext?;
    desk_icons::scale_to_px(sw, sh, src, px)
}

/// Loads the arrow from imageres.dll (RT_GROUP_ICON 163, its largest RT_ICON = 256 px) and scales it to `px`.
unsafe fn load_arrow(px: i32) -> Option<(Box<[u32]>, *mut GpBitmap)> {
    let root = std::env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), std::path::PathBuf::from);
    let dll = root.join(r"System32\imageres.dll");
    let hmod = LoadLibraryExW(w(&dll.to_string_lossy()).as_ptr(), ptr::null_mut(), LOAD_LIBRARY_AS_DATAFILE);
    if hmod.is_null() { return None; }
    let hi = (|| {
        let (rt_group, rt_icon) = (14usize as *const u16, 3usize as *const u16); // RT_GROUP_ICON, RT_ICON
        let grp = FindResourceW(hmod, 163usize as *const u16, rt_group);
        if grp.is_null() { return None; }
        let g = LockResource(LoadResource(hmod, grp)) as *const u8;
        if g.is_null() { return None; }
        let count = *(g.add(4) as *const u16) as usize;
        let (mut best_w, mut best_id) = (0u16, 0u16);
        for i in 0..count {
            let e = g.add(6 + i * 14);
            let width = if *e == 0 { 256 } else { *e as u16 };
            if width > best_w { best_w = width; best_id = *(e.add(12) as *const u16); }
        }
        if best_id == 0 { return None; }
        let res = FindResourceW(hmod, best_id as usize as *const u16, rt_icon);
        if res.is_null() { return None; }
        let size = SizeofResource(hmod, res);
        let bits = LockResource(LoadResource(hmod, res));
        if bits.is_null() || size == 0 { return None; }
        let hicon = CreateIconFromResourceEx(bits as *const u8, size, 1, 0x0003_0000, 0, 0, 0);
        if hicon.is_null() { None } else { Some(hicon) }
    })();
    FreeLibrary(hmod);
    let hi = hi?;
    let ext = desk_icons::hicon_pixels(hi);
    DestroyIcon(hi);
    let (sw, sh, src) = ext?;
    desk_icons::scale_to_px(sw, sh, src, px)
}

/// Cache-only lookup: callers holding a surface borrow call `ensure` before painting.
pub(crate) fn get(px: i32) -> *mut GpBitmap {
    ARROW.with_borrow(|m| m.get(&px).map_or(ptr::null_mut(), |c| c.gp))
}

/// The arrow bitmap for `px`, built once (never call inside a `SURFACE` borrow).
pub(crate) unsafe fn ensure(px: i32) -> *mut GpBitmap {
    if px <= 0 { return ptr::null_mut(); }
    let hit = get(px);
    if !hit.is_null() { return hit; }
    let Some((buf, gp)) = load_custom(px).or_else(|| load_arrow(px)) else { return ptr::null_mut(); };
    ARROW.with_borrow_mut(|m| { m.insert(px, CachedArrow { gp, _buf: buf }); });
    gp
}

/// Draws the arrow over the square icon area at `(x, y, px)` on a GDI DC (details rows, file windows).
pub(crate) unsafe fn draw_overlay(dc: HDC, x: i32, y: i32, px: i32) {
    if px <= 0 { return; }
    let gp = ensure(px);
    if gp.is_null() { return; }
    let mut g: *mut GpGraphics = ptr::null_mut();
    if GdipCreateFromHDC(dc, &mut g) == 0 && !g.is_null() {
        GdipDrawImageRectI(g, gp as *mut GpImage, x, y, px, px);
        GdipDeleteGraphics(g);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_extensions_are_recognized_case_insensitively() {
        assert!(is_shortcut_name("Chrome.LNK"));
        assert!(is_shortcut_name(r"C:\Users\Public\Desktop\video.url"));
        assert!(!is_shortcut_name("notes.txt"));
        assert!(!is_shortcut_name("shortcut.lnk.txt"));
    }

    #[test]
    fn the_registry_names_a_file_and_an_icon_in_it() {
        let windir = std::env::var("windir").unwrap();
        assert_eq!(icon_location(r"%windir%\System32\shell32.dll,-50"), Some((format!(r"{windir}\System32\shell32.dll"), -50)));
        assert_eq!(icon_location(r#""C:\a, b\blank.ico", 0"#), Some((r"C:\a, b\blank.ico".into(), 0)));
        assert_eq!(icon_location(r"C:\a, b\blank.ico"), Some((r"C:\a, b\blank.ico".into(), 0)));
        assert_eq!(icon_location(" "), None);
    }

    /// The usual way to hide the arrow: it must draw nothing, not fall back to the stock arrow or a black square.
    #[test]
    fn a_blank_icon_draws_nothing() {
        let mut ico: Vec<u8> = vec![0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0];
        for v in [40u32 + 1024 + 64, 22, 40, 16, 32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] { ico.extend(v.to_le_bytes()); }
        ico.extend([0; 1024]); // clear pixels
        ico.extend([0xFF; 64]); // and a mask that hides all of them
        let file = std::env::temp_dir().join(format!("rx-blank-{}.ico", std::process::id()));
        std::fs::write(&file, ico).unwrap();
        unsafe {
            let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
            inp.GdiplusVersion = 1;
            assert_eq!(GdiplusStartup(&mut tok, &inp, ptr::null_mut()), 0);
            let loaded = load_file(&file.to_string_lossy(), 0, 48).map(|(buf, gp)| { GdipDisposeImage(gp as *mut GpImage); buf });
            GdiplusShutdown(tok);
            let _ = std::fs::remove_file(&file);
            assert!(loaded.expect("the icon loads").iter().all(|&p| p == 0));
        }
    }

    #[test]
    fn arrow_loads_from_imageres_and_sits_in_the_bottom_left() {
        unsafe {
            let (mut tok, mut inp): (usize, windows_sys::Win32::Graphics::GdiPlus::GdiplusStartupInput) = (0, std::mem::zeroed());
            inp.GdiplusVersion = 1;
            assert_eq!(windows_sys::Win32::Graphics::GdiPlus::GdiplusStartup(&mut tok, &inp, ptr::null_mut()), 0);
            let _ = ensure(48);
            let ok = ARROW.with_borrow(|m| {
                let Some(c) = m.get(&48) else { return false; };
                if c._buf.len() != 48 * 48 { return false; }
                let (mut top, mut bottom_right, mut any) = (0usize, 0usize, 0usize);
                for y in 0..48 { for x in 0..48 {
                    if c._buf[y * 48 + x] >> 24 > 8 { any += 1; if y < 24 { top += 1; } else if x >= 24 { bottom_right += 1; } }
                }}
                any > 100 && top == 0 && bottom_right == 0
            });
            windows_sys::Win32::Graphics::GdiPlus::GdiplusShutdown(tok);
            assert!(ok, "the arrow should be opaque only in the bottom-left quadrant");
        }
    }
}