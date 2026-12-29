//! Cache the real shell thumbnail, never a file-type icon, blank placeholder or decorated list cell.
use super::{Store, Preview, keyed_entry, load, save};
use std::{os::windows::fs::MetadataExt, path::{Path, PathBuf}};
use windows::{core::{Error, HSTRING}, Win32::{Foundation::SIZE, Graphics::Gdi::HBITMAP, UI::Shell::*}};
use windows_sys::Win32::Graphics::Gdi::DeleteObject;

pub(crate) fn is_media(path: &Path) -> bool {
    crate::is_pic(path) || path.extension().and_then(|e| e.to_str()).is_some_and(|ext| matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpe" | "heif" | "ico" | "svg" | "jxl" | "dng" | "cr2" | "cr3" | "nef" | "arw" | "orf" | "rw2" |
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "m4v" | "mpg" | "mpeg" | "ts" | "mts" | "m2ts" |
        "3gp" | "3g2" | "flv" | "ogv" | "vob" | "asf" | "m2v" | "mxf"
    ))
}

fn stamp(path: &Path) -> Option<(u64, u64)> {
    let m = path.metadata().ok()?;
    crate::preview::local_file(&m).then_some((m.last_write_time(), m.len()))
}

pub(crate) struct Media<'a> {
    path: &'a Path,
    px: i32,
    version: (u64, u64),
    entry: PathBuf,
}

impl<'a> Media<'a> {
    /// Called on a thumbnail worker. Let Windows handle directories and cloud-only items as before.
    pub(crate) fn open(path: &'a Path, px: i32) -> Option<Self> {
        if !is_media(path) { return None; }
        Self::at(path, px, &Store::Media.directory()?)
    }

    fn at(path: &'a Path, px: i32, dir: &Path) -> Option<Self> {
        if !(1..=1024).contains(&px) { return None; }
        let version = stamp(path)?;
        let entry = keyed_entry(dir, path, version.0, version.1, &px.to_le_bytes());
        Some(Self { path, px, version, entry })
    }

    pub(crate) fn cached(&self) -> Option<HBITMAP> {
        let pic = load(&self.entry)?;
        if pic.w.max(pic.h) > self.px as u32 { return None; }
        pic.native()
    }

    /// Probe WinRust first. The grid's cheap pass may also hit the Windows cache, but must never
    /// initiate decoding. Only the second pass or a direct preview may ask the shell to make one.
    pub(crate) fn image(&self, cache_only: bool, fallback: impl FnOnce(&IShellItemImageFactory, Error) -> Option<HBITMAP>) -> Option<HBITMAP> {
        if let Some(hit) = self.cached() { return Some(hit); }
        let path = self.path.to_string_lossy().replace('/', "\\");
        unsafe {
            let factory = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(&HSTRING::from(path), None).ok()?;
            let mut flags = SIIGBF_RESIZETOFIT | SIIGBF_THUMBNAILONLY;
            if cache_only { flags |= SIIGBF_INCACHEONLY; }
            let size = SIZE { cx: self.px, cy: self.px };
            match factory.GetImage(size, flags) {
                Ok(bmp) => self.remember(bmp, cache_only),
                Err(_) if cache_only => None,
                Err(e) => fallback(&factory, e),
            }
        }
    }

    pub(crate) fn remember(&self, bmp: HBITMAP, cache_only: bool) -> Option<HBITMAP> {
        let px = self.px as u32;
        let pic = Preview::capture(bmp, px);
        // Windows can offer a smaller cached tile from a previous view. Ask for the right size
        // on the make pass, which can also tell us if the original really is this small.
        if cache_only && pic.as_ref().is_none_or(|p| p.w.max(p.h) != px) {
            unsafe { DeleteObject(bmp.0); }
            return None;
        }
        if let Some(pic) = pic {
            if stamp(self.path) == Some(self.version) {
                let _ = save(&self.entry, &pic);
            }
        }
        Some(bmp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn media_has_no_overlap_with_models_or_documents() {
        for name in ["frame.PNG", "image.JpG", "photo.heic", "shot.webp", "film.MP4", "clip.mkv", "video.mov", "take.webm"] {
            assert!(is_media(Path::new(name)), "{name}");
        }
        for name in ["scene.blend", "file.obj", "image.jpg.lnk", "text.txt", "mp4"] {
            assert!(!is_media(Path::new(name)), "{name}");
        }
    }

    fn tile() -> Preview {
        // Asymmetric, bottom-up, including partial alpha. A flip or lost alpha must fail the test.
        Preview { w: 2, h: 3, pixels: vec![
            1, 2, 3, 255, 4, 5, 6, 128, 7, 8, 9, 255, 0, 0, 0, 0, 1, 2, 3, 64, 8, 7, 6, 255,
        ] }
    }

    #[test]
    fn fresh_request_reuses_pixels_without_the_shell_and_respects_view_size() {
        let dir = std::env::temp_dir().join(format!("rx-media-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("clip.mp4");
        fs::write(&path, b"sample").unwrap();
        let open = |px| Media::at(&path, px, &dir).unwrap();
        let first = open(96);
        let source = tile();
        assert!(first.remember(source.native().unwrap(), true).is_none(), "undersized Windows cache hit");
        assert!(!first.entry.exists());
        let bmp = first.remember(source.native().unwrap(), false).unwrap();
        unsafe { DeleteObject(bmp.0); }
        assert!(open(400).cached().is_none());
        let second = open(96);
        fs::remove_file(&path).unwrap();
        let hit = second.image(true, |_, _| panic!("unexpected shell fallback")).unwrap();
        let actual = Preview::capture(hit, 96).unwrap();
        unsafe { DeleteObject(hit.0); }
        assert_eq!((actual.w, actual.h, actual.pixels), (2, 3, source.pixels));
        fs::remove_file(&first.entry).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn replaced_or_corrupt_media_cannot_poison_the_cache() {
        let dir = std::env::temp_dir().join(format!("rx-media-changed-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("sample.png");
        fs::write(&path, b"one").unwrap();
        let open = || Media::at(&path, 3, &dir).unwrap();
        let old = open();
        fs::write(&path, b"updated").unwrap();
        let new = open();
        assert_ne!(old.entry, new.entry);
        let bmp = old.remember(tile().native().unwrap(), false).unwrap();
        unsafe { DeleteObject(bmp.0); }
        assert!(!old.entry.exists());
        fs::write(&new.entry, b"broken").unwrap();
        assert!(new.cached().is_none());
        let bmp = new.remember(tile().native().unwrap(), true).unwrap();
        unsafe { DeleteObject(bmp.0); }
        let bmp = new.cached().unwrap();
        unsafe { DeleteObject(bmp.0); }
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(std::time::UNIX_EPOCH).unwrap();
        drop(file);
        assert!(open().cached().is_none(), "same size, changed timestamp");
        fs::remove_file(&path).unwrap();
        fs::remove_file(&new.entry).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
