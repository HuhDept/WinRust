//! Off-thread WIC image rotation for the Explorer quick context menu.

use std::{
    collections::HashSet,
    fs::{File, OpenOptions},
    io::Read,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    ptr,
    sync::{
        atomic::{AtomicU64, Ordering},
        LazyLock, Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    core::{w, Error, Interface, HSTRING, PCWSTR},
    Win32::{
        Foundation::{E_FAIL, E_OUTOFMEMORY, GENERIC_WRITE},
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_ContainerFormatBmp, GUID_ContainerFormatJpeg,
            GUID_ContainerFormatPng, GUID_ContainerFormatTiff, IWICBitmapSource,
            IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
            WICBitmapPaletteTypeCustom, WICBitmapTransformOptions, WICDecodeMetadataCacheOnLoad,
        },
        Storage::FileSystem::{
            MoveFileExW, ReplaceFileW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
            REPLACEFILE_WRITE_THROUGH,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, StructuredStorage::PROPVARIANT,
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
        },
        UI::Shell::{SHChangeNotify, SHCNE_UPDATEITEM, SHCNF_PATHW},
    },
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
    FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT,
};

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_PIXELS: u64 = 100_000_000;
const SKIP_ATTRS: u32 = FILE_ATTRIBUTE_READONLY
    | FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
    | FILE_ATTRIBUTE_RECALL_ON_OPEN;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);
static IN_FLIGHT: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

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

struct PathLock(PathBuf);
impl PathLock {
    fn try_acquire(path: &Path) -> Option<Self> {
        let mut set = IN_FLIGHT.lock().ok()?;
        let key = path.to_path_buf();
        set.insert(key.clone()).then_some(Self(key))
    }
}
impl Drop for PathLock {
    fn drop(&mut self) {
        if let Ok(mut set) = IN_FLIGHT.lock() {
            set.remove(&self.0);
        }
    }
}

fn create_temp_sibling(path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    let pid = std::process::id();
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    for _ in 0..64 {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let cand = parent.join(format!(".winrust-rotate-{pid}-{nanos:08x}-{seq}.tmp"));
        match OpenOptions::new().write(true).create_new(true).open(&cand) {
            Ok(_) => return Some(cand),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

fn rotate_one(factory: &IWICImagingFactory, path: &Path, clockwise: bool) -> windows::core::Result<()> {
    let _guard = PathLock::try_acquire(path).ok_or_else(|| Error::from_hresult(E_FAIL))?;
    let container = container_guid(path).ok_or_else(|| Error::from_hresult(E_FAIL))?;

    let file = File::open(path).map_err(|_| Error::from_hresult(E_FAIL))?;
    let meta = file.metadata().map_err(|_| Error::from_hresult(E_FAIL))?;
    if meta.file_attributes() & SKIP_ATTRS != 0 {
        return Err(Error::from_hresult(E_FAIL));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(Error::from_hresult(E_OUTOFMEMORY));
    }
    let mut bytes = Vec::with_capacity((meta.len() as usize).min(MAX_FILE_BYTES as usize));
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::from_hresult(E_FAIL))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(Error::from_hresult(E_OUTOFMEMORY));
    }

    let tmp = create_temp_sibling(path).ok_or_else(|| Error::from_hresult(E_FAIL))?;

    // `bytes` outlives the closure and every WIC stream/decoder created from it.
    let write_res = (|| -> windows::core::Result<()> {
        unsafe {
            let in_stream = factory.CreateStream()?;
            in_stream.InitializeFromMemory(&bytes)?;
            let dec = factory.CreateDecoderFromStream(&in_stream, ptr::null(), WICDecodeMetadataCacheOnLoad)?;
            if dec.GetFrameCount()? > 1 {
                return Err(Error::from_hresult(E_FAIL));
            }
            let frame = dec.GetFrame(0)?;

            let (mut w_px, mut h_px) = (0u32, 0u32);
            frame.GetSize(&mut w_px, &mut h_px)?;
            if w_px as u64 * h_px as u64 > MAX_PIXELS {
                return Err(Error::from_hresult(E_OUTOFMEMORY));
            }

            let (mut dpi_x, mut dpi_y) = (0.0f64, 0.0f64);
            let has_dpi = frame.GetResolution(&mut dpi_x, &mut dpi_y).is_ok() && dpi_x > 0.0 && dpi_y > 0.0;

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
            if has_dpi {
                let _ = frame_enc.SetResolution(dpi_x, dpi_y);
            }
            let src_fmt = final_src.GetPixelFormat()?;
            let mut enc_fmt = src_fmt;
            frame_enc.SetPixelFormat(&mut enc_fmt)?;
            let write_src: IWICBitmapSource = if enc_fmt != src_fmt {
                let conv = factory.CreateFormatConverter()?;
                conv.Initialize(
                    &final_src,
                    &enc_fmt,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )?;
                conv.cast()?
            } else {
                final_src
            };
            frame_enc.WriteSource(&write_src, ptr::null())?;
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
    let replaced = unsafe {
        ReplaceFileW(
            PCWSTR(dst_h.as_ptr()),
            PCWSTR(tmp_h.as_ptr()),
            PCWSTR::null(),
            REPLACEFILE_WRITE_THROUGH,
            None,
            None,
        )
        .or_else(|_| {
            MoveFileExW(
                PCWSTR(tmp_h.as_ptr()),
                PCWSTR(dst_h.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        })
    };
    if let Err(e) = replaced {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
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
