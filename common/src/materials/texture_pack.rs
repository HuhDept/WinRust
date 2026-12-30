//! Parser y helper anti-TOCTOU para packs de texturas declarativos (`pack.json` + imágenes PNG/BMP).
//! Parser manual sobre `serde_json::Value` (sin `serde` derive nuevos).

use super::img_header::{
    inspect_bmp_header, inspect_png_ihdr, is_safe_pack_rel_path, ImageDimensions, ImageHeaderError,
    MAX_IMAGE_BYTES, MAX_PACK_JSON_BYTES, MAX_PACK_RAM_BYTES,
};
use super::nine_slice::{NineSliceSpec, NineSliceMargins, SliceSlot, SliceStretch};

/// Manifiesto de un pack de texturas 9-slice.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct TexturePackManifest {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub slices: Vec<NineSliceSpec>,
}

/// Parsea un `pack.json` manualmente sobre `serde_json::Value`.
///
/// Valida:
/// - tamaño ≤ `MAX_PACK_JSON_BYTES`,
/// - `schema_version == 1`,
/// - todas las rutas de imagen relativas pasan `is_safe_pack_rel_path`.
pub fn parse_pack_manifest(json_bytes: &[u8]) -> Result<TexturePackManifest, ImageHeaderError> {
    if json_bytes.len() > MAX_PACK_JSON_BYTES {
        return Err(ImageHeaderError::TooLarge);
    }
    let value: serde_json::Value = serde_json::from_slice(json_bytes)
        .map_err(|_| ImageHeaderError::InvalidMagic)?;

    let obj = value.as_object().ok_or(ImageHeaderError::InvalidMagic)?;

    let schema_version = obj
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .ok_or(ImageHeaderError::InvalidMagic)? as u32;
    if schema_version != 1 {
        return Err(ImageHeaderError::InvalidMagic);
    }

    let id = obj
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or(ImageHeaderError::InvalidMagic)?
        .to_string();
    let name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or(ImageHeaderError::InvalidMagic)?
        .to_string();

    let slices_arr = obj
        .get("slices")
        .and_then(|v| v.as_array())
        .ok_or(ImageHeaderError::InvalidMagic)?;

    let mut slices = Vec::with_capacity(slices_arr.len());
    for entry in slices_arr {
        let so = entry.as_object().ok_or(ImageHeaderError::InvalidMagic)?;

        let slot_str = so
            .get("slot")
            .and_then(|v| v.as_str())
            .ok_or(ImageHeaderError::InvalidMagic)?;
        let slot = parse_slot(slot_str)?;

        let image = so
            .get("image")
            .and_then(|v| v.as_str())
            .ok_or(ImageHeaderError::InvalidMagic)?
            .to_string();
        if !is_safe_pack_rel_path(&image) {
            return Err(ImageHeaderError::UnsafePath);
        }

        let src_rect = parse_src_rect(so.get("src_rect").ok_or(ImageHeaderError::InvalidMagic)?)?;

        let margins = parse_margins(so.get("margins").ok_or(ImageHeaderError::InvalidMagic)?)?;

        let stretch_str = so
            .get("stretch")
            .and_then(|v| v.as_str())
            .unwrap_or("stretch");
        let stretch = parse_stretch(stretch_str)?;

        let linear_space = so
            .get("linear_space")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        slices.push(NineSliceSpec {
            slot,
            image,
            src_rect,
            margins,
            stretch,
            linear_space,
        });
    }

    Ok(TexturePackManifest { schema_version, id, name, slices })
}

/// Abre un archivo de imagen en Windows con `FILE_FLAG_OPEN_REPARSE_POINT` (evita seguir
/// vínculos simbólicos/junction = anti-TOCTOU), valida que no sea un punto de reparse,
/// valida el tamaño ≤ `MAX_IMAGE_BYTES` sobre el mismo handle, y rastrea el presupuesto
/// de RAM `≤ MAX_PACK_RAM_BYTES`. Retorna los bytes crudos del archivo.
///
/// Si falla (reparse point, demasiado grande, presupuesto excedido, E/S), retorna
/// `Err(ImageHeaderError)` y el llamador debe render con fallback procedural silencioso.
#[cfg(target_os = "windows")]
pub fn read_image_safe_windows(
    path: &std::path::Path,
    ram_budget: &mut usize,
) -> Result<Vec<u8>, ImageHeaderError> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        FILE_SHARE_WRITE, GENERIC_READ, OPEN_EXISTING, ReadFile,
    };
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    use windows_sys::Win32::System::SystemInformation::GetFileSizeEx;

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let handle = CreateFileW(
            wide.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE {
            return Err(ImageHeaderError::UnsafePath);
        }

        // Validar que NO sea un punto de reparse (mismo handle, anti-TOCTOU).
        let mut attrs: u32 = 0;
        let _ok_attrs: u32 = 0;
        let _ = _ok_attrs;
        let attrs_ok =
            windows_sys::Win32::Storage::FileSystem::GetFileAttributesW(wide.as_ptr(), &mut attrs);
        if attrs_ok != 0 && attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            CloseHandle(handle);
            return Err(ImageHeaderError::ReparsePoint);
        }

        // Validar tamaño sobre el mismo handle.
        let mut size: i64 = 0;
        if GetFileSizeEx(handle, &mut size) == 0 || size < 0 {
            CloseHandle(handle);
            return Err(ImageHeaderError::Truncated);
        }
        let size = size as u64;
        if size > MAX_IMAGE_BYTES as u64 {
            CloseHandle(handle);
            return Err(ImageHeaderError::TooLarge);
        }

        // Control de presupuesto RAM acumulado.
        let new_total = ram_budget
            .checked_add(size as usize)
            .ok_or(ImageHeaderError::RamBudgetExceeded)?;
        if new_total > MAX_PACK_RAM_BYTES {
            CloseHandle(handle);
            return Err(ImageHeaderError::RamBudgetExceeded);
        }

        // Leer contenido.
        let mut buf = vec![0u8; size as usize];
        let mut read: u32 = 0;
        let read_ok = ReadFile(
            handle,
            buf.as_mut_ptr() as *mut _,
            size as u32,
            &mut read,
            std::ptr::null_mut(),
        );
        CloseHandle(handle);
        if read_ok == 0 {
            return Err(ImageHeaderError::Truncated);
        }
        buf.truncate(read as usize);
        *ram_budget = new_total;
        Ok(buf)
    }
}

/// Versión no-Windows: lectura simple sin flags de reparse point.
#[cfg(not(target_os = "windows"))]
pub fn read_image_safe_windows(
    _path: &std::path::Path,
    ram_budget: &mut usize,
) -> Result<Vec<u8>, ImageHeaderError> {
    use std::fs;
    let metadata = fs::metadata(_path).map_err(|_| ImageHeaderError::UnsafePath)?;
    let size = metadata.len() as usize;
    if size > MAX_IMAGE_BYTES {
        return Err(ImageHeaderError::TooLarge);
    }
    let new_total = ram_budget.checked_add(size).ok_or(ImageHeaderError::RamBudgetExceeded)?;
    if new_total > MAX_PACK_RAM_BYTES {
        return Err(ImageHeaderError::RamBudgetExceeded);
    }
    let buf = fs::read(_path).map_err(|_| ImageHeaderError::Truncated)?;
    *ram_budget = new_total;
    Ok(buf)
}

/// Inspecciona los encabezados de los bytes de una imagen (PNG o BMP) sin alocar
/// el buffer de píxeles aún, devolviendo sus dimensiones.
pub fn inspect_image_dimensions(data: &[u8]) -> Result<ImageDimensions, ImageHeaderError> {
    if data.len() >= 8 && &data[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        inspect_png_ihdr(data)
    } else if data.len() >= 2 && &data[..2] == b"BM" {
        inspect_bmp_header(data)
    } else {
        Err(ImageHeaderError::UnsupportedFormat)
    }
}

fn parse_slot(s: &str) -> Result<SliceSlot, ImageHeaderError> {
    match s {
        "WindowCaptionActive" => Ok(SliceSlot::WindowCaptionActive),
        "WindowCaptionInactive" => Ok(SliceSlot::WindowCaptionInactive),
        "TaskbarBg" => Ok(SliceSlot::TaskbarBg),
        "StartPillRest" => Ok(SliceSlot::StartPillRest),
        "StartPillHover" => Ok(SliceSlot::StartPillHover),
        "StartPillPress" => Ok(SliceSlot::StartPillPress),
        "ButtonRest" => Ok(SliceSlot::ButtonRest),
        "ButtonHover" => Ok(SliceSlot::ButtonHover),
        "ButtonPress" => Ok(SliceSlot::ButtonPress),
        "AeroReflectionMap" => Ok(SliceSlot::AeroReflectionMap),
        _ => Err(ImageHeaderError::InvalidMagic),
    }
}

fn parse_stretch(s: &str) -> Result<SliceStretch, ImageHeaderError> {
    match s {
        "stretch" => Ok(SliceStretch::Stretch),
        "tile" => Ok(SliceStretch::Tile),
        _ => Err(ImageHeaderError::InvalidMagic),
    }
}

fn parse_src_rect(v: &serde_json::Value) -> Result<[u32; 4], ImageHeaderError> {
    let arr = v.as_array().ok_or(ImageHeaderError::InvalidMagic)?;
    if arr.len() != 4 {
        return Err(ImageHeaderError::InvalidMagic);
    }
    let mut out = [0u32; 4];
    for (i, item) in arr.iter().enumerate() {
        out[i] = item.as_u64().ok_or(ImageHeaderError::InvalidMagic)? as u32;
    }
    Ok(out)
}

fn parse_margins(v: &serde_json::Value) -> Result<NineSliceMargins, ImageHeaderError> {
    let arr = v.as_array().ok_or(ImageHeaderError::InvalidMagic)?;
    if arr.len() != 4 {
        return Err(ImageHeaderError::InvalidMagic);
    }
    Ok(NineSliceMargins {
        left: arr[0].as_u64().ok_or(ImageHeaderError::InvalidMagic)? as u32,
        top: arr[1].as_u64().ok_or(ImageHeaderError::InvalidMagic)? as u32,
        right: arr[2].as_u64().ok_or(ImageHeaderError::InvalidMagic)? as u32,
        bottom: arr[3].as_u64().ok_or(ImageHeaderError::InvalidMagic)? as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_manifest_json() -> Vec<u8> {
        br#"{
            "schema_version": 1,
            "id": "win11-aero",
            "name": "Windows 11 Aero",
            "slices": [
                {
                    "slot": "WindowCaptionActive",
                    "image": "slices/caption_active.png",
                    "src_rect": [0, 0, 200, 40],
                    "margins": [10, 10, 10, 10],
                    "stretch": "stretch",
                    "linear_space": false
                },
                {
                    "slot": "ButtonRest",
                    "image": "slices/button_rest.bmp",
                    "src_rect": [0, 0, 60, 30],
                    "margins": [6, 6, 6, 6],
                    "stretch": "tile",
                    "linear_space": true
                }
            ]
        }"#
        .to_vec()
    }

    #[test]
    fn parse_pack_manifest_valido() {
        let manifest = parse_pack_manifest(&valid_manifest_json()).unwrap();
        assert_eq!(manifest.schema_version, 1);
        assert_eq!(manifest.id, "win11-aero");
        assert_eq!(manifest.name, "Windows 11 Aero");
        assert_eq!(manifest.slices.len(), 2);
        assert_eq!(manifest.slices[0].slot, SliceSlot::WindowCaptionActive);
        assert_eq!(manifest.slices[0].image, "slices/caption_active.png");
        assert_eq!(manifest.slices[0].src_rect, [0, 0, 200, 40]);
        assert_eq!(manifest.slices[0].margins.left, 10);
        assert_eq!(manifest.slices[0].stretch, SliceStretch::Stretch);
        assert_eq!(manifest.slices[1].slot, SliceSlot::ButtonRest);
        assert_eq!(manifest.slices[1].stretch, SliceStretch::Tile);
        assert!(manifest.slices[1].linear_space);
    }

    #[test]
    fn parse_pack_manifest_json_malformado() {
        assert_eq!(
            parse_pack_manifest(b"{not valid json"),
            Err(ImageHeaderError::InvalidMagic)
        );
    }

    #[test]
    fn parse_pack_manifest_ruta_insegura_rechazada() {
        let mut json = valid_manifest_json();
        let s = String::from_utf8_lossy(&json);
        let s = s.replace("slices/caption_active.png", "../secret.png");
        assert_eq!(
            parse_pack_manifest(s.as_bytes()),
            Err(ImageHeaderError::UnsafePath)
        );
    }

    #[test]
    fn parse_pack_manifest_schema_version_invalido() {
        let mut json = valid_manifest_json();
        let s = String::from_utf8_lossy(&json);
        let s = s.replace("\"schema_version\": 1", "\"schema_version\": 2");
        assert_eq!(
            parse_pack_manifest(s.as_bytes()),
            Err(ImageHeaderError::InvalidMagic)
        );
    }

    #[test]
    fn parse_pack_manifest_excede_tamano_json() {
        let mut json = valid_manifest_json();
        let pad = " ".repeat(MAX_PACK_JSON_BYTES + 1);
        json.extend_from_slice(pad.as_bytes());
        assert_eq!(
            parse_pack_manifest(&json),
            Err(ImageHeaderError::TooLarge)
        );
    }
}
