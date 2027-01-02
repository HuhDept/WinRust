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
        Foundation::{E_FAIL, GENERIC_WRITE},
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_ContainerFormatBmp, GUID_ContainerFormatJpeg,
            GUID_ContainerFormatPng, GUID_ContainerFormatTiff, IWICBitmapFrameDecode,
            IWICBitmapFrameEncode, IWICBitmapSource, IWICImagingFactory, IWICMetadataBlockReader,
            IWICMetadataBlockWriter, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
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
    FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_READONLY,
    FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    FILE_ATTRIBUTE_REPARSE_POINT,
};
use winrust_common::tr;

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_PIXELS: u64 = 100_000_000;
const OFFLINE_ATTRS: u32 = FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
    | FILE_ATTRIBUTE_RECALL_ON_OPEN;
const UNSUPPORTED_ATTRS: u32 = FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_ENCRYPTED;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);
static IN_FLIGHT: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

#[derive(Debug)]
enum RotateError {
    ReadOnly,
    Offline,
    Unsupported,
    TooLarge,
    MultiFrame,
    Io(std::io::Error),
    Wic(Error),
}

impl From<std::io::Error> for RotateError {
    fn from(e: std::io::Error) -> Self { Self::Io(e) }
}

impl From<Error> for RotateError {
    fn from(e: Error) -> Self { Self::Wic(e) }
}

impl RotateError {
    fn message(&self) -> String {
        match self {
            Self::ReadOnly => tr!("rust_explorer.rotate_read_only").to_string(),
            Self::Offline => tr!("rust_explorer.rotate_offline").to_string(),
            Self::Unsupported => tr!("rust_explorer.rotate_unsupported").to_string(),
            Self::TooLarge => tr!("rust_explorer.rotate_too_large").to_string(),
            Self::MultiFrame => tr!("rust_explorer.rotate_multi_frame").to_string(),
            Self::Io(e) => e.to_string(),
            Self::Wic(e) => {
                let msg = e.message();
                if msg.trim().is_empty() { format!("0x{:08X}", e.code().0 as u32) } else { msg }
            }
        }
    }
}

fn attr_error(attrs: u32) -> Option<RotateError> {
    if attrs & FILE_ATTRIBUTE_READONLY != 0 {
        Some(RotateError::ReadOnly)
    } else if attrs & OFFLINE_ATTRS != 0 {
        Some(RotateError::Offline)
    } else if attrs & UNSUPPORTED_ATTRS != 0 {
        Some(RotateError::Unsupported)
    } else {
        None
    }
}

/// Extensions that WIC can reliably decode and re-encode in place.
pub(super) fn is_rotatable_ext(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "bmp" | "tif" | "tiff")
}

/// Whether `path` is an existing image file supported by in-place rotation.
pub(super) fn is_rotatable_image(path: &Path) -> bool {
    if !path.extension().and_then(|e| e.to_str()).is_some_and(is_rotatable_ext) {
        return false;
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else { return false };
    meta.file_type().is_file() && attr_error(meta.file_attributes()).is_none()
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

fn create_temp_sibling(path: &Path) -> std::io::Result<PathBuf> {
    let parent = path.parent().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no folder"))?;
    let pid = std::process::id();
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    for _ in 0..64 {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let cand = parent.join(format!(".winrust-rotate-{pid}-{nanos:08x}-{seq}.tmp"));
        match OpenOptions::new().write(true).create_new(true).open(&cand) {
            Ok(_) => return Ok(cand),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "no free temporary name"))
}

fn copy_metadata(src: &IWICBitmapFrameDecode, dst: &IWICBitmapFrameEncode) -> bool {
    unsafe {
        let (Ok(reader), Ok(writer)) = (
            src.cast::<IWICMetadataBlockReader>(),
            dst.cast::<IWICMetadataBlockWriter>(),
        ) else {
            return false;
        };
        writer.InitializeFromBlockReader(&reader).is_ok()
    }
}

fn rotate_one(factory: &IWICImagingFactory, path: &Path, clockwise: bool) -> Result<(), RotateError> {
    let _guard = PathLock::try_acquire(path)
        .ok_or_else(|| RotateError::Io(std::io::Error::from_raw_os_error(32)))?;
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.file_type().is_file() {
        return Err(RotateError::Unsupported);
    }
    if let Some(e) = attr_error(meta.file_attributes()) {
        return Err(e);
    }
    let container = container_guid(path).ok_or(RotateError::Unsupported)?;

    let file = File::open(path)?;
    let meta = file.metadata()?;
    if let Some(e) = attr_error(meta.file_attributes()) {
        return Err(e);
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(RotateError::TooLarge);
    }
    let mut bytes = Vec::with_capacity((meta.len() as usize).min(MAX_FILE_BYTES as usize));
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(RotateError::TooLarge);
    }

    let tmp = create_temp_sibling(path)?;

    // `bytes` outlives the closure and every WIC stream/decoder created from it.
    let write_res = (|| -> Result<(), RotateError> {
        unsafe {
            let in_stream = factory.CreateStream()?;
            in_stream.InitializeFromMemory(&bytes)?;
            let dec = factory.CreateDecoderFromStream(&in_stream, ptr::null(), WICDecodeMetadataCacheOnLoad)?;
            if dec.GetFrameCount()? > 1 {
                return Err(RotateError::MultiFrame);
            }
            let frame = dec.GetFrame(0)?;

            let (mut w_px, mut h_px) = (0u32, 0u32);
            frame.GetSize(&mut w_px, &mut h_px)?;
            if w_px as u64 * h_px as u64 > MAX_PIXELS {
                return Err(RotateError::TooLarge);
            }

            let (mut dpi_x, mut dpi_y) = (0.0f64, 0.0f64);
            let has_dpi = frame.GetResolution(&mut dpi_x, &mut dpi_y).is_ok() && dpi_x > 0.0 && dpi_y > 0.0;

            let tiff = dec.GetContainerFormat()? == GUID_ContainerFormatTiff;
            let orientation_name: PCWSTR =
                if tiff { w!("/ifd/{ushort=274}") } else { w!("/app1/ifd/{ushort=274}") };
            let orientation_info = frame.GetMetadataQueryReader().ok().and_then(|q| {
                let mut v = PROPVARIANT::default();
                q.GetMetadataByName(orientation_name, &mut v).ok()?;
                Some((true, u16::try_from(&v).unwrap_or(1)))
            });
            let (has_orientation, orientation) = orientation_info.unwrap_or((false, 1));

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
            let frame_enc = frame_enc.ok_or(Error::from_hresult(E_FAIL))?;
            frame_enc.Initialize(None)?;
            let metadata_copied = copy_metadata(&frame, &frame_enc);
            if metadata_copied && has_orientation {
                let writer = frame_enc.GetMetadataQueryWriter()?;
                let one = PROPVARIANT::from(1u16);
                if writer.SetMetadataByName(orientation_name, &one).is_err() {
                    writer.RemoveMetadataByName(orientation_name)?;
                }
            }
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
        return Err(RotateError::Wic(e));
    }
    unsafe {
        SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(dst_h.as_ptr() as *const _), None);
    }
    Ok(())
}

/// Rotates all rotatable images in `paths` by 90 degrees clockwise or counter-clockwise on a worker thread.
pub(super) fn rotate_images(h: windows_sys::Win32::Foundation::HWND, paths: Vec<PathBuf>, clockwise: bool) {
    if paths.is_empty() {
        return;
    }
    let hwnd = h as isize;
    std::thread::spawn(move || {
        let _com = ComGuard(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() });
        let factory = unsafe {
            CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
        };
        let mut failures: Vec<(PathBuf, String)> = Vec::new();
        match factory {
            Ok(factory) => {
                for path in paths {
                    if let Err(e) = rotate_one(&factory, &path, clockwise) {
                        failures.push((path, e.message()));
                    }
                }
            }
            Err(e) => {
                let reason = RotateError::Wic(e).message();
                for path in paths {
                    failures.push((path, reason.clone()));
                }
            }
        }
        if !failures.is_empty() {
            let _ = crate::wm::ROTATE.post(hwnd, failures);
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

    #[test]
    fn read_only_offline_and_cloud_files_offer_no_rotation() {
        assert!(matches!(attr_error(FILE_ATTRIBUTE_READONLY), Some(RotateError::ReadOnly)));
        for attr in [FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN] {
            assert!(matches!(attr_error(attr), Some(RotateError::Offline)), "attr {attr:#x}");
        }
        assert!(matches!(attr_error(FILE_ATTRIBUTE_REPARSE_POINT), Some(RotateError::Unsupported)));
        assert!(matches!(attr_error(FILE_ATTRIBUTE_ENCRYPTED), Some(RotateError::Unsupported)));
        assert!(attr_error(0).is_none());
    }
}
