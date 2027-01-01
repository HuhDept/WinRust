//! Lossless-free WIC image rotation for the Explorer quick context menu (runs off the UI thread).

use std::{
    path::{Path, PathBuf},
    ptr,
    sync::atomic::{AtomicU64, Ordering},
};
use windows::{
    core::{w, Error, Interface, HSTRING, PCWSTR},
    Win32::{
        Foundation::{E_FAIL, E_OUTOFMEMORY, GENERIC_WRITE},
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_ContainerFormatBmp, GUID_ContainerFormatJpeg,
            GUID_ContainerFormatPng, GUID_ContainerFormatTiff, IWICBitmapSource,
            IWICImagingFactory, WICBitmapEncoderNoCache, WICBitmapTransformOptions,
            WICDecodeMetadataCacheOnLoad,
        },
        Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH},
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, StructuredStorage::PROPVARIANT,
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
        },
        UI::Shell::{SHChangeNotify, SHCNE_UPDATEITEM, SHCNF_PATHW},
    },
};

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_PIXELS: u64 = 100_000_000;
static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Extensions that WIC can reliably decode and re-encode in place.
pub(super) fn is_rotatable_ext(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "bmp" | "tif" | "tiff")
}

/// Whether `path` is an existing image file supported by in-place rotation.
pub(super) fn is_rotatable_image(path: &Path) -> bool {
    path.is_file() && path.extension().and_then(|e| e.to_str()).is_some_and(is_rotatable_ext)
}

fn container_guid(path: &Path) -> Option<windows::core::GUID> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => Some(GUID_ContainerFormatJpeg),
        "png" => Some(GUID_ContainerFormatPng),
        "bmp" => Some(GUID_ContainerFormatBmp),
        "tif" | "tiff" => Some(GUID_ContainerFormatTiff),
        _ => None,
    }
}

/// EXIF orientation (1..8) -> WIC transform that normalizes the image upright before applying the user's rotation.
fn exif_transform(orientation: u16) -> i32 {
    match orientation {
        2 => 8,      // FlipHorizontal
        3 => 2,      // Rotate180
        4 => 16,     // FlipVertical
        5 => 3 | 8,  // Rotate270 | FlipHorizontal
        6 => 1,      // Rotate90
        7 => 1 | 8,  // Rotate90 | FlipHorizontal
        8 => 3,      // Rotate270
        _ => 0,
    }
}

struct ComGuard(bool);
impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn temp_sibling(path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    Some(parent.join(format!(".winrust-rotate-{pid}-{seq}.tmp")))
}

fn rotate_one(factory: &IWICImagingFactory, path: &Path, clockwise: bool) -> windows::core::Result<()> {
    let container = container_guid(path).ok_or_else(|| Error::from_hresult(E_FAIL))?;
    let meta = std::fs::metadata(path).map_err(|_| Error::from_hresult(E_FAIL))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(Error::from_hresult(E_OUTOFMEMORY));
    }
    let bytes = std::fs::read(path).map_err(|_| Error::from_hresult(E_FAIL))?;
    let tmp = temp_sibling(path).ok_or_else(|| Error::from_hresult(E_FAIL))?;

    let write_res = (|| -> windows::core::Result<()> {
        unsafe {
            let in_stream = factory.CreateStream()?;
            in_stream.InitializeFromMemory(&bytes)?;
            let dec = factory.CreateDecoderFromStream(&in_stream, ptr::null(), WICDecodeMetadataCacheOnLoad)?;
            let frame = dec.GetFrame(0)?;

            let (mut w_px, mut h_px) = (0u32, 0u32);
            frame.GetSize(&mut w_px, &mut h_px)?;
            if w_px as u64 * h_px as u64 > MAX_PIXELS {
                return Err(Error::from_hresult(E_OUTOFMEMORY));
            }

            let orientation = frame
                .GetMetadataQueryReader()
                .and_then(|q| {
                    let mut v = PROPVARIANT::default();
                    let tiff = dec.GetContainerFormat()? == GUID_ContainerFormatTiff;
                    q.GetMetadataByName(
                        if tiff { w!("/ifd/{ushort=274}") } else { w!("/app1/ifd/{ushort=274}") },
                        &mut v,
                    )?;
                    u16::try_from(&v)
                })
                .unwrap_or(1);

            let mut src: IWICBitmapSource = frame.cast()?;
            let norm = exif_transform(orientation);
            if norm != 0 {
                let r = factory.CreateBitmapFlipRotator()?;
                r.Initialize(&src, WICBitmapTransformOptions(norm))?;
                src = r.cast()?;
            }
            let rot = factory.CreateBitmapFlipRotator()?;
            // WICBitmapTransformRotate90 (1) = clockwise, WICBitmapTransformRotate270 (3) = counter-clockwise
            rot.Initialize(&src, WICBitmapTransformOptions(if clockwise { 1 } else { 3 }))?;
            let final_src: IWICBitmapSource = rot.cast()?;

            let out_stream = factory.CreateStream()?;
            out_stream.InitializeFromFilename(&HSTRING::from(tmp.as_os_str()), GENERIC_WRITE.0)?;
            let enc = factory.CreateEncoder(&container, ptr::null())?;
            enc.Initialize(&out_stream, WICBitmapEncoderNoCache)?;
            let mut frame_enc = None;
            enc.CreateNewFrame(&mut frame_enc, ptr::null_mut())?;
            let frame_enc = frame_enc.ok_or_else(|| Error::from_hresult(E_FAIL))?;
            frame_enc.Initialize(None)?;
            frame_enc.WriteSource(&final_src, ptr::null())?;
            frame_enc.Commit()?;
            enc.Commit()?;
        }
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    let tmp_h = HSTRING::from(tmp.as_os_str());
    let dst_h = HSTRING::from(path.as_os_str());
    let moved = unsafe {
        MoveFileExW(
            PCWSTR(tmp_h.as_ptr()),
            PCWSTR(dst_h.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if moved.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::from_win32());
    }
    unsafe {
        SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(dst_h.as_ptr() as *const _), None);
    }
    Ok(())
}

/// Rotates all rotatable images in `paths` by 90 degrees clockwise or counter-clockwise on a worker thread.
pub(super) fn rotate_images(paths: Vec<PathBuf>, clockwise: bool) {
    let targets: Vec<PathBuf> = paths.into_iter().filter(|p| is_rotatable_image(p)).collect();
    if targets.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let _com = ComGuard(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() });
        let Ok(factory) = (unsafe {
            CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
        }) else {
            return;
        };
        for path in targets {
            let _ = rotate_one(&factory, &path, clockwise);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotatable_extensions_match_wic_encoders() {
        for ext in ["jpg", "JPG", "jpeg", "png", "bmp", "tif", "tiff"] {
            assert!(is_rotatable_ext(ext), "expected {ext} to be rotatable");
        }
        for ext in ["gif", "webp", "svg", "ico", "pdf", "txt", ""] {
            assert!(!is_rotatable_ext(ext), "expected {ext} not to be rotatable");
        }
    }

    #[test]
    fn exif_orientation_transforms_cover_all_standard_values() {
        assert_eq!(exif_transform(1), 0);
        assert_eq!(exif_transform(3), 2);
        assert_eq!(exif_transform(6), 1);
        assert_eq!(exif_transform(8), 3);
        assert_eq!(exif_transform(99), 0);
    }
}
