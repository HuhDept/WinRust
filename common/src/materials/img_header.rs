//! Validador zero-trust de cabeceras de imagen PNG y BMP *antes* de alocar el buffer de píxeles.
//! Toda validación es pura sobre `&[u8]`; nunca se aloca por el tamaño declarado en la cabecera.
//!
//! No parsea `.msstyles` (PEs). Solo packs clean-room declarativos `pack.json` + imágenes PNG/BMP.

/// Límite de ancho/alto en píxeles para cualquier imagen de un pack.
pub const MAX_IMAGE_DIM: u32 = 1024;

/// Límite de bytes totales de una sola imagen (protege contra zips de descompresión exponencial).
pub const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;

/// Límite de bytes del `pack.json` de un pack de texturas.
pub const MAX_PACK_JSON_BYTES: usize = 256 * 1024;

/// Presupuesto acumulado de RAM de un pack (imágenes + JSON).
pub const MAX_PACK_RAM_BYTES: usize = 16 * 1024 * 1024;

/// Errores de inspección de cabeceras de imagen.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum ImageHeaderError {
    /// La imagen supera `MAX_IMAGE_BYTES` o sus dimensiones declaran más de `MAX_IMAGE_DIM`.
    TooLarge,
    /// Firma/magic número no reconocido o campo inválido.
    InvalidMagic,
    /// Los datos son más cortos que lo que la cabecera declara.
    Truncated,
    /// width o height fuera de `1..=MAX_IMAGE_DIM`.
    DimensionsExceeded,
    /// Formato de imagen no soportado (solo PNG y BMP).
    UnsupportedFormat,
    /// Ruta relativa del pack no es segura (contiene `..`, absoluta, `:`, `\` o nulos).
    UnsafePath,
    /// El archivo es un punto de reparse (vínculo simbólico/junction) en Windows.
    ReparsePoint,
    /// El pack excedería `MAX_PACK_RAM_BYTES`.
    RamBudgetExceeded,
}

/// Dimensiones de una imagen y tamaño del buffer RGBA descomprimido.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct ImageDimensions {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` sin overflow (verificado contra `usize::MAX`).
    pub rgba_bytes: usize,
}

/// Firma PNG de 8 bytes: `\x89PNG\r\n\x1a\n`.
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Inspecciona la cabecera IHDR de un PNG sin alocar píxeles.
///
/// Valida: firma PNG, presencia del chunk `IHDR`, ancho y alto en `1..=MAX_IMAGE_DIM`,
/// y calcula `rgba_bytes = width * height * 4` de forma libre de overflow.
pub fn inspect_png_ihdr(data: &[u8]) -> Result<ImageDimensions, ImageHeaderError> {
    if data.len() < 8 {
        return Err(ImageHeaderError::Truncated);
    }
    if data[..8] != PNG_SIGNATURE {
        return Err(ImageHeaderError::InvalidMagic);
    }
    // PNG: después de la firma de 8 bytes viene length(4) + type(4) + data...
    if data.len() < 16 {
        return Err(ImageHeaderError::Truncated);
    }
    let chunk_type = &data[12..16];
    if chunk_type != b"IHDR" {
        return Err(ImageHeaderError::InvalidMagic);
    }
    // IHDR data: width(4) + height(4) + bit_depth(1) + color_type(1) + ...
    if data.len() < 24 {
        return Err(ImageHeaderError::Truncated);
    }
    let width = u32::from_be_bytes(data[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(data[20..24].try_into().unwrap());
    if width == 0 || width > MAX_IMAGE_DIM || height == 0 || height > MAX_IMAGE_DIM {
        return Err(ImageHeaderError::DimensionsExceeded);
    }
    let rgba_bytes = checked_rgba_bytes(width, height)?;
    Ok(ImageDimensions { width, height, rgba_bytes })
}

/// Inspecciona la cabecera de un BMP sin alocar píxeles.
///
/// Valida: magic `"BM"`, `BITMAPINFOHEADER` (tamaño de cabecera >= 40),
/// `abs(height)` en `1..=MAX_IMAGE_DIM`, `width` en `1..=MAX_IMAGE_DIM`,
/// y `bpp` en `{24, 32}`.
pub fn inspect_bmp_header(data: &[u8]) -> Result<ImageDimensions, ImageHeaderError> {
    if data.len() < 14 {
        return Err(ImageHeaderError::Truncated);
    }
    if &data[0..2] != b"BM" {
        return Err(ImageHeaderError::InvalidMagic);
    }
    // Offset del píxel (4 bytes en 10..14) no se usa aquí; solo validamos la cabecera DIB.
    if data.len() < 14 + 40 {
        return Err(ImageHeaderError::Truncated);
    }
    let dib_size = u32::from_le_bytes(data[14..18].try_into().unwrap());
    if dib_size < 40 {
        return Err(ImageHeaderError::InvalidMagic);
    }
    let width = i32::from_le_bytes(data[18..22].try_into().unwrap());
    let height = i32::from_le_bytes(data[22..26].try_into().unwrap());
    let bpp = u16::from_le_bytes(data[28..30].try_into().unwrap());
    if width == 0 || width.abs() > MAX_IMAGE_DIM as i32 {
        return Err(ImageHeaderError::DimensionsExceeded);
    }
    let h_abs = height.abs();
    if h_abs == 0 || h_abs > MAX_IMAGE_DIM as i32 {
        return Err(ImageHeaderError::DimensionsExceeded);
    }
    if bpp != 24 && bpp != 32 {
        return Err(ImageHeaderError::UnsupportedFormat);
    }
    let w_u = width as u32;
    let h_u = h_abs as u32;
    let rgba_bytes = checked_rgba_bytes(w_u, h_u)?;
    Ok(ImageDimensions { width: w_u, height: h_u, rgba_bytes })
}

/// Multiplica por alfa en su lugar un buffer BGRA para `GdiAlphaBlend(AC_SRC_ALPHA)`
/// sin producir halos blancos: `c' = (c * a + 127) / 255`.
///
/// `bgra` debe tener longitud múltiplo de 4 (orden B, G, R, A).
pub fn premultiply_bgra_in_place(bgra: &mut [u8]) {
    let mut i = 0;
    while i + 3 < bgra.len() {
        let a = bgra[i + 3] as u32;
        bgra[i]     = (((bgra[i]     as u32) * a + 127) / 255) as u8; // B
        bgra[i + 1] = (((bgra[i + 1] as u32) * a + 127) / 255) as u8; // G
        bgra[i + 2] = (((bgra[i + 2] as u32) * a + 127) / 255) as u8; // R
        // A se deja tal cual.
        i += 4;
    }
}

/// Valida que una ruta relativa de pack sea segura: rechaza `..`, rutas absolutas,
/// `:`, `\` y bytes nulos. Solo nombres de archivo simples o rutas con `/` dentro
/// del directorio del pack.
pub fn is_safe_pack_rel_path(path: &str) -> bool {
    if path.is_empty() || path.contains('\0') {
        return false;
    }
    // Rechaza rutas absolutas Windows (letra de unidad + :\ )
    if path.len() >= 2 && path.as_bytes()[1] == b':' {
        return false;
    }
    // Rechaza barra invertida (separador Windows) y punto-punto.
    if path.contains('\\') || path.contains("..") {
        return false;
    }
    // Rechaza dos puntos en cualquier segmento (evita ADS como `x.txt:y`).
    if path.contains(':') {
        return false;
    }
    true
}

/// `width * height * 4` libre de overflow, limitada a `usize::MAX`.
fn checked_rgba_bytes(width: u32, height: u32) -> Result<usize, ImageHeaderError> {
    let w = width as u64;
    let h = height as u64;
    let bytes = w.checked_mul(h).and_then(|wh| wh.checked_mul(4)).ok_or(ImageHeaderError::TooLarge)?;
    if bytes > usize::MAX as u64 {
        return Err(ImageHeaderError::TooLarge);
    }
    Ok(bytes as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    // PNG IHDR válido: 100x50, bit_depth 8, color_type 2 (RGB), sin compresión, sin filtro, sin entrelazado.
    fn valid_png_ihdr(width: u32, height: u32) -> Vec<u8> {
        let mut sig = PNG_SIGNATURE.to_vec();
        // length = 13 (IHDR data length)
        sig.extend_from_slice(&13u32.to_be_bytes());
        sig.extend_from_slice(b"IHDR");
        sig.extend_from_slice(&width.to_be_bytes());
        sig.extend_from_slice(&height.to_be_bytes());
        sig.extend_from_slice(&[8, 2, 0, 0, 0]); // bit_depth, color_type, compression, filter, interlace
        sig
    }

    #[test]
    fn png_ihdr_valido_devuelve_dimensiones() {
        let data = valid_png_ihdr(100, 50);
        let dims = inspect_png_ihdr(&data).unwrap();
        assert_eq!(dims.width, 100);
        assert_eq!(dims.height, 50);
        assert_eq!(dims.rgba_bytes, 100 * 50 * 4);
    }

    #[test]
    fn png_ihdr_firma_invalida() {
        let mut data = valid_png_ihdr(10, 10);
        data[0] = 0x00;
        assert_eq!(inspect_png_ihdr(&data), Err(ImageHeaderError::InvalidMagic));
    }

    #[test]
    fn png_ihdr_truncado() {
        let data = valid_png_ihdr(10, 10);
        assert_eq!(inspect_png_ihdr(&data[..5]), Err(ImageHeaderError::Truncated));
    }

    #[test]
    fn png_ihdr_chunk_no_es_ihdr() {
        let mut data = valid_png_ihdr(10, 10);
        data[12..16].copy_from_slice(b"XXXX");
        assert_eq!(inspect_png_ihdr(&data), Err(ImageHeaderError::InvalidMagic));
    }

    #[test]
    fn png_ihdr_anti_zip_bomb_sin_alocar() {
        // 65535x65535 declarado: las dimensiones superan MAX_IMAGE_DIM (1024).
        let data = valid_png_ihdr(65535, 65535);
        assert_eq!(
            inspect_png_ihdr(&data),
            Err(ImageHeaderError::DimensionsExceeded)
        );
    }

    #[test]
    fn png_ihdr_dimensiones_excedidas() {
        let data = valid_png_ihdr(2048, 100);
        assert_eq!(
            inspect_png_ihdr(&data),
            Err(ImageHeaderError::DimensionsExceeded)
        );
    }

    #[test]
    fn png_ihdr_cero_ancho_rechazado() {
        let data = valid_png_ihdr(0, 10);
        assert_eq!(
            inspect_png_ihdr(&data),
            Err(ImageHeaderError::DimensionsExceeded)
        );
    }

    // BMP válido: 80x60, BITMAPINFOHEADER (40 bytes), 32 bpp.
    fn valid_bmp(width: i32, height: i32, bpp: u16) -> Vec<u8> {
        let mut data = vec![0u8; 14 + 40];
        data[0..2].copy_from_slice(b"BM");
        // tamaño de archivo (ignorado aquí), reservados, offset (placeholder)
        data[10..14].copy_from_slice(&54u32.to_le_bytes());
        data[14..18].copy_from_slice(&40u32.to_le_bytes()); // dib size
        data[18..22].copy_from_slice(&width.to_le_bytes());
        data[22..26].copy_from_slice(&height.to_le_bytes());
        data[26..28].copy_from_slice(&1u16.to_le_bytes()); // planes
        data[28..30].copy_from_slice(&bpp.to_le_bytes());
        data
    }

    #[test]
    fn bmp_valido_devuelve_dimensiones() {
        let data = valid_bmp(80, 60, 32);
        let dims = inspect_bmp_header(&data).unwrap();
        assert_eq!(dims.width, 80);
        assert_eq!(dims.height, 60);
        assert_eq!(dims.rgba_bytes, 80 * 60 * 4);
    }

    #[test]
    fn bmp_altura_negativa_valida_top_down() {
        let data = valid_bmp(80, -60, 24);
        let dims = inspect_bmp_header(&data).unwrap();
        assert_eq!(dims.width, 80);
        assert_eq!(dims.height, 60);
    }

    #[test]
    fn bmp_magic_invalido() {
        let mut data = valid_bmp(10, 10, 32);
        data[0] = b'X';
        assert_eq!(inspect_bmp_header(&data), Err(ImageHeaderError::InvalidMagic));
    }

    #[test]
    fn bmp_bpp_no_soportado() {
        let data = valid_bmp(10, 10, 16);
        assert_eq!(
            inspect_bmp_header(&data),
            Err(ImageHeaderError::UnsupportedFormat)
        );
    }

    #[test]
    fn bmp_dimensiones_excedidas() {
        let data = valid_bmp(2048, 10, 32);
        assert_eq!(
            inspect_bmp_header(&data),
            Err(ImageHeaderError::DimensionsExceeded)
        );
    }

    #[test]
    fn bmp_truncado() {
        let data = valid_bmp(10, 10, 32);
        assert_eq!(inspect_bmp_header(&data[..10]), Err(ImageHeaderError::Truncated));
    }

    #[test]
    fn is_safe_pack_rel_path_acepta_relativas() {
        assert!(is_safe_pack_rel_path("image.png"));
        assert!(is_safe_pack_rel_path("slices/caption.png"));
    }

    #[test]
    fn is_safe_pack_rel_path_rechaza_peligrosas() {
        assert!(!is_safe_pack_rel_path("../secret.png"));
        assert!(!is_safe_pack_rel_path("C:\\x.png"));
        assert!(!is_safe_pack_rel_path("C:/x.png"));
        assert!(!is_safe_pack_rel_path("dir\\file.png"));
        assert!(!is_safe_pack_rel_path("file.txt:ads"));
        assert!(!is_safe_pack_rel_path(""));
        assert!(!is_safe_pack_rel_path("a\0b.png"));
    }

    #[test]
    fn premultiply_bgra_in_place_sin_halos() {
        let mut px = [255u8, 0, 0, 128]; // rojo puro, alfa 50%
        premultiply_bgra_in_place(&mut px);
        // c' = (255*128 + 127) / 255 = (32640+127)/255 = 32767/255 = 128
        assert_eq!(px, [128, 0, 0, 128]);
    }

    #[test]
    fn premultiply_bgra_in_place_alfa_cero() {
        let mut px = [255u8, 255, 255, 0];
        premultiply_bgra_in_place(&mut px);
        assert_eq!(px, [0, 0, 0, 0]);
    }

    #[test]
    fn premultiply_bgra_in_place_alfa_total() {
        let mut px = [10u8, 20, 30, 255];
        premultiply_bgra_in_place(&mut px);
        // c' = (c*255+127)/255 = c para c<=255
        assert_eq!(px, [10, 20, 30, 255]);
    }
}
