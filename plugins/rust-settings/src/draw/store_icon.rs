//! The icons of Store apps, which have no file to take one from.

use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO};

/// The picture Start shows for the Store app `shell:AppsFolder\\<id>`, as an icon; 0 when Windows gives none.
pub(super) fn load(address: &str, px: i32) -> isize {
    use windows::{
        Win32::{
            Foundation::SIZE,
            Graphics::Gdi::{BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC},
            UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY, SIIGBF_RESIZETOFIT},
        },
        core::HSTRING,
    };
    crate::com::hold_mta();
    unsafe {
        let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(&HSTRING::from(address), None) else { return 0 };
        let size = SIZE { cx: px, cy: px };
        let Ok(bmp) = item.GetImage(size, SIIGBF_ICONONLY).or_else(|_| item.GetImage(size, SIIGBF_RESIZETOFIT)) else { return 0 }; // some packages have only the second
        // some packages have only smaller pictures than asked for
        let mut real = BITMAP::default();
        GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some((&raw mut real).cast()));
        let (w, h) = (real.bmWidth, real.bmHeight);
        let mut bits = if (1..=1024).contains(&w) && (1..=1024).contains(&h) { vec![0u8; (w * h * 4) as usize] } else { vec![] };
        let mut lines = 0;
        if !bits.is_empty() {
            let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let dc = GetDC(None);
            lines = GetDIBits(dc, bmp, 0, h as u32, Some(bits.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
        }
        let _ = DeleteObject(bmp.into());
        if lines != h || bits.iter().all(|&b| b == 0) {
            return 0; // an empty picture would be drawn as a black square
        }
        straight(&mut bits);
        let color = CreateBitmap(w, h, 1, 32, Some(bits.as_ptr().cast()));
        let mask = CreateBitmap(w, h, 1, 1, Some(vec![0u8; ((w + 15) / 16 * 2 * h) as usize].as_ptr().cast()));
        let icon = CreateIconIndirect(&ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask.0, hbmColor: color.0 });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon as isize
    }
}

/// The shell's pictures hold colors multiplied by their alpha; an icon wants them as they are.
fn straight(bits: &mut [u8]) {
    for p in bits.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_pictures_get_their_colors_back() {
        let mut bits = [10, 20, 64, 128, 9, 9, 9, 255, 0, 0, 0, 0, 200, 0, 0, 100];
        straight(&mut bits);
        assert_eq!(bits, [20, 40, 128, 128, 9, 9, 9, 255, 0, 0, 0, 0, 255, 0, 0, 100]);
    }

    /// Asks the shell for the icon of every Store app in Start; changes nothing.
    #[test]
    #[ignore]
    fn live_store_icons() {
        let ids: Vec<_> = winrust_common::apps::apps_folder().into_iter().filter(|(_, id)| id.contains('!')).collect();
        let bad: Vec<_> = ids.iter().filter(|(_, id)| load(&format!("{}{id}", winrust_common::apps::ROW_PREFIX), 36) == 0).collect();
        println!("{} icons, without one: {bad:?}", ids.len() - bad.len());
        assert!(!ids.is_empty() && bad.len() * 10 < ids.len());
    }
}
