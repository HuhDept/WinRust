//! Start's icons kept on disk between runs: the shell needs up to seconds for one of them, all of them together ten.
//! A kept icon is shown at once and compared with the shell's later (`appicons`).

use super::*;
pub(crate) use winrust_common::pictures::{Kept, MOST, Pictures};

const FILE: &str = "start-icons.bin";

/// A kept picture from an icon, and an icon from a kept picture.
pub(crate) trait AsIcon: Sized {
    unsafe fn of(ic: HICON, asked: i32) -> Option<Self>;
    unsafe fn icon(&self) -> HICON;
}

impl AsIcon for Kept {
    unsafe fn of(ic: HICON, asked: i32) -> Option<Kept> {
        let (w, h, px) = crate::mac::icon_pixels(ic)?;
        (w as usize <= MOST && h as usize <= MOST).then_some(Kept { asked, w, h, px })
    }

    unsafe fn icon(&self) -> HICON {
        let mask = vec![0u8; (self.w as usize).div_ceil(16) * 2 * self.h as usize];
        let mask = CreateBitmap(self.w, self.h, 1, 1, mask.as_ptr() as _);
        let color = CreateBitmap(self.w, self.h, 1, 32, self.px.as_ptr() as _);
        let ic = if mask.is_null() || color.is_null() { null_mut() } else { CreateIconIndirect(&ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color }) };
        for b in [mask, color] {
            if !b.is_null() { DeleteObject(b); }
        }
        ic
    }
}

pub(super) fn load() -> Pictures { winrust_common::pictures::load(FILE) }

/// Puts `all` on the disk, without the shortcuts that are gone.
pub(super) fn keep(mut all: Pictures) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap();
    all.retain(|p, _| { let p = crate::wstr_of(p); p.starts_with("shell:") || std::path::Path::new(&p).exists() });
    if let Some(file) = winrust_common::pictures::file(FILE).filter(|_| !cfg!(test)) { let _ = winrust_common::user_fs::run(|| winrust_common::pictures::save(&file, &all)); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_made_from_a_picture_has_its_pixels() {
        let px: Vec<u8> = (0..16 * 16).flat_map(|i| [i as u8, 90, 200, if i % 3 == 0 { 0 } else { 255 }]).collect();
        let k = Kept { asked: 16, w: 16, h: 16, px };
        unsafe {
            let ic = k.icon();
            assert!(!ic.is_null());
            assert_eq!(Kept::of(ic, 16), Some(k));
            DestroyIcon(ic);
        }
    }
}
