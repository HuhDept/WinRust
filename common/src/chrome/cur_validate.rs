//! Zero-trust pre-validator for cursor (.cur/.ani) and sound (.wav) media.
//! Pure, std-only: no Win32 symbol is touched here. Callers validate before LoadCursorFromFileW/PlaySoundW.

/// Max size for a cursor file (512 KiB).
pub const MAX_CURSOR_BYTES: usize = 512 * 1024;
/// Max cursor width/height in pixels.
pub const MAX_CURSOR_DIM: u32 = 128;
/// Max animated-cursor frames.
pub const MAX_ANI_FRAMES: u32 = 64;
/// Max size for a WAV file (2 MiB).
pub const MAX_WAV_BYTES: usize = 2 * 1024 * 1024;

/// Validation errors for media files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaValidationError {
    TooLarge,
    InvalidMagic,
    MalformedChunks,
    DimensionsExceeded,
    TooManyFrames,
    UnsupportedFormat,
    UnsafePath,
    ReparsePoint,
}

const ICONDIR_SIZE: usize = 6;
const ICONDIRENTRY_SIZE: usize = 16;

fn le_u16(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}
fn le_u32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Validates a `.cur` blob: ICONDIR type 2, count >= 1, each entry <= 128x128, offsets within `data`.
pub fn validate_cur_bytes(data: &[u8]) -> Result<(), MediaValidationError> {
    if data.len() > MAX_CURSOR_BYTES {
        return Err(MediaValidationError::TooLarge);
    }
    if data.len() < ICONDIR_SIZE {
        return Err(MediaValidationError::InvalidMagic);
    }
    if le_u16(&data[0..2]) != 0 {
        return Err(MediaValidationError::InvalidMagic);
    }
    if le_u16(&data[2..4]) != 2 {
        return Err(MediaValidationError::InvalidMagic);
    }
    let count = le_u16(&data[4..6]) as usize;
    if count == 0 {
        return Err(MediaValidationError::InvalidMagic);
    }
    let needed = ICONDIR_SIZE + count * ICONDIRENTRY_SIZE;
    if data.len() < needed {
        return Err(MediaValidationError::MalformedChunks);
    }
    let mut max_end = 0usize;
    for i in 0..count {
        let base = ICONDIR_SIZE + i * ICONDIRENTRY_SIZE;
        let e = &data[base..base + ICONDIRENTRY_SIZE];
        let w = e[0] as u32;
        let h = e[1] as u32;
        if w == 0 || h == 0 || w > MAX_CURSOR_DIM || h > MAX_CURSOR_DIM {
            return Err(MediaValidationError::DimensionsExceeded);
        }
        let offset = le_u32(&e[12..16]) as usize;
        let bytes_in_res = le_u32(&e[8..12]) as usize;
        if offset > data.len() || bytes_in_res > data.len() - offset {
            return Err(MediaValidationError::MalformedChunks);
        }
        max_end = max_end.max(offset + bytes_in_res);
    }
    if max_end > data.len() {
        return Err(MediaValidationError::MalformedChunks);
    }
    Ok(())
}

/// Validates an `.ani` blob: `RIFF` + size + `ACON`, strict chunk bounds, `anih` cFrames <= 64.
pub fn validate_ani_bytes(data: &[u8]) -> Result<(), MediaValidationError> {
    if data.len() > MAX_CURSOR_BYTES {
        return Err(MediaValidationError::TooLarge);
    }
    if data.len() < 12 {
        return Err(MediaValidationError::InvalidMagic);
    }
    if &data[0..4] != b"RIFF" || &data[8..12] != b"ACON" {
        return Err(MediaValidationError::InvalidMagic);
    }
    let riff_size = le_u32(&data[4..8]) as usize;
    if riff_size > data.len().saturating_sub(8) {
        return Err(MediaValidationError::MalformedChunks);
    }
    let end = (8 + riff_size).min(data.len());
    let mut pos = 12usize;
    let mut found_anih = false;
    while pos + 8 <= end {
        let id = &data[pos..pos + 4];
        let chunk_size = le_u32(&data[pos + 4..pos + 8]) as usize;
        let ds = pos + 8;
        if ds > data.len() || chunk_size > data.len() - ds {
            return Err(MediaValidationError::MalformedChunks);
        }
        if id == b"anih" {
            found_anih = true;
            if chunk_size < 36 {
                return Err(MediaValidationError::MalformedChunks);
            }
            let cframes = le_u32(&data[ds + 4..ds + 8]);
            if cframes == 0 || cframes > MAX_ANI_FRAMES {
                return Err(MediaValidationError::TooManyFrames);
            }
        }
        pos += 8 + chunk_size + (chunk_size & 1);
    }
    if !found_anih {
        return Err(MediaValidationError::UnsupportedFormat);
    }
    Ok(())
}

/// Validates a `.wav` blob: `RIFF` + `WAVE`, `fmt ` PCM(1)/IEEE_FLOAT(3), `data` within bounds, <= 2 MiB.
pub fn validate_wav_bytes(data: &[u8]) -> Result<(), MediaValidationError> {
    if data.len() > MAX_WAV_BYTES {
        return Err(MediaValidationError::TooLarge);
    }
    if data.len() < 12 {
        return Err(MediaValidationError::InvalidMagic);
    }
    if &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err(MediaValidationError::InvalidMagic);
    }
    let riff_size = le_u32(&data[4..8]) as usize;
    if riff_size > data.len().saturating_sub(8) {
        return Err(MediaValidationError::MalformedChunks);
    }
    let end = (8 + riff_size).min(data.len());
    let mut pos = 12usize;
    let mut found_fmt = false;
    let mut found_data = false;
    while pos + 8 <= end {
        let id = &data[pos..pos + 4];
        let chunk_size = le_u32(&data[pos + 4..pos + 8]) as usize;
        let ds = pos + 8;
        if ds > data.len() || chunk_size > data.len() - ds {
            return Err(MediaValidationError::MalformedChunks);
        }
        match id {
            b"fmt " => {
                found_fmt = true;
                if chunk_size < 16 {
                    return Err(MediaValidationError::MalformedChunks);
                }
                let fmt = le_u16(&data[ds..ds + 2]);
                if fmt != 1 && fmt != 3 {
                    return Err(MediaValidationError::UnsupportedFormat);
                }
            }
            b"data" => {
                found_data = true;
            }
            _ => {}
        }
        pos += 8 + chunk_size + (chunk_size & 1);
    }
    if !found_fmt || !found_data {
        return Err(MediaValidationError::MalformedChunks);
    }
    Ok(())
}

/// Rejects `..`, `:`, `\`, `/`, NULs and empty/dot names in a relative media name.
pub fn is_safe_relative_name(name: &str) -> bool {
    if name.is_empty() || name == "." || name == ".." {
        return false;
    }
    !name.contains("..")
        && !name.contains(':')
        && !name.contains('\\')
        && !name.contains('/')
        && !name.contains('\0')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_cur() -> Vec<u8> {
        // ICONDIR: reserved=0, type=2, count=1  +  one 16-byte entry (1x1, offset=22, bytes_in_res=0)
        let mut d = vec![0u8, 0u8, 2u8, 0u8, 1u8, 0u8];
        d.extend_from_slice(&[1u8, 1u8, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0, 22, 0, 0, 0]);
        d
    }

    fn valid_wav() -> Vec<u8> {
        // RIFF + WAVE + fmt (PCM 1ch 22050Hz 16bit) + data (2 bytes)
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(4 + 4 + 8 + 16 + 8 + 2u32).to_le_bytes());
        v.extend_from_slice(b"WAVE");
        v.extend_from_slice(b"fmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&22050u32.to_le_bytes());
        v.extend_from_slice(&44100u32.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&2u32.to_le_bytes());
        v.extend_from_slice(&[0x7f, 0x7f]);
        v
    }

    #[test]
    fn valid_cur_passes() {
        assert!(validate_cur_bytes(&valid_cur()).is_ok());
    }

    #[test]
    fn cur_wrong_type_fails() {
        let mut d = valid_cur();
        d[2] = 1; // icon, not cursor
        assert_eq!(validate_cur_bytes(&d), Err(MediaValidationError::InvalidMagic));
    }

    #[test]
    fn cur_truncated_fails() {
        assert_eq!(validate_cur_bytes(&[0u8; 3]), Err(MediaValidationError::InvalidMagic));
    }

    #[test]
    fn cur_oversized_fails() {
        assert_eq!(
            validate_cur_bytes(&vec![0u8; MAX_CURSOR_BYTES + 1]),
            Err(MediaValidationError::TooLarge)
        );
    }

    #[test]
    fn cur_dim_exceeded_fails() {
        let mut d = valid_cur();
        d[6] = 129; // width 129 > 128
        assert_eq!(
            validate_cur_bytes(&d),
            Err(MediaValidationError::DimensionsExceeded)
        );
    }

    fn valid_ani() -> Vec<u8> {
        let mut riff = Vec::new();
        riff.extend_from_slice(b"RIFF");
        let acon_and_anih = 4 + 8 + 36; // "ACON" + anih chunk
        riff.extend_from_slice(&(acon_and_anih as u32).to_le_bytes());
        riff.extend_from_slice(b"ACON");
        riff.extend_from_slice(b"anih");
        riff.extend_from_slice(&(36u32).to_le_bytes()); // chunk size
        let mut anih = vec![0u8; 36];
        anih[0..4].copy_from_slice(&36u32.to_le_bytes()); // cbSize
        anih[4..8].copy_from_slice(&1u32.to_le_bytes()); // cFrames
        riff.extend_from_slice(&anih);
        riff
    }

    #[test]
    fn valid_ani_passes() {
        assert!(validate_ani_bytes(&valid_ani()).is_ok());
    }

    #[test]
    fn ani_bad_magic_fails() {
        let mut d = valid_ani();
        d[0] = b'X';
        assert_eq!(validate_ani_bytes(&d), Err(MediaValidationError::InvalidMagic));
    }

    #[test]
    fn ani_too_many_frames_fails() {
        let mut d = valid_ani();
        d[16..20].copy_from_slice(&(MAX_ANI_FRAMES + 1).to_le_bytes());
        assert_eq!(
            validate_ani_bytes(&d),
            Err(MediaValidationError::TooManyFrames)
        );
    }

    #[test]
    fn valid_wav_passes() {
        assert!(validate_wav_bytes(&valid_wav()).is_ok());
    }

    #[test]
    fn wav_bad_magic_fails() {
        let mut d = valid_wav();
        d[0] = b'X';
        assert_eq!(validate_wav_bytes(&d), Err(MediaValidationError::InvalidMagic));
    }

    #[test]
    fn wav_oversized_fails() {
        assert_eq!(
            validate_wav_bytes(&vec![0u8; MAX_WAV_BYTES + 1]),
            Err(MediaValidationError::TooLarge)
        );
    }

    #[test]
    fn safe_names() {
        assert!(is_safe_relative_name("arrow.cur"));
        assert!(is_safe_relative_name("a.b"));
        assert!(!is_safe_relative_name("../x"));
        assert!(!is_safe_relative_name("a:b"));
        assert!(!is_safe_relative_name("a\\b"));
        assert!(!is_safe_relative_name("a/b"));
        assert!(!is_safe_relative_name("a\0b"));
        assert!(!is_safe_relative_name(""));
        assert!(!is_safe_relative_name(".."));
    }
}
