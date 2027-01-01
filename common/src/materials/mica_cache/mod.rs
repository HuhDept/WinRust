//! Generational Mica wallpaper cache (`mica_v1.<gen>.bin`): versioned binary codec, cache key,
//! and multi-monitor UV sampling with negative physical coordinates.
//!
//! Mapped cache files are immutable and never overwritten or truncated in place.

mod blur;
mod io;

pub use blur::blur_and_dither_bgra_opaque;
pub use io::{
    MICA_CHANGED_MSG, MICA_GEN_VALUE, MICA_REG_KEY, MICA_WRITER_MUTEX, MappedMicaCache,
    cache_file_name, gc_old_generations, publish_mica_cache, publish_mica_cache_in_dir,
};

use crate::style::color::ColorRef;
use crate::ui_metrics::{PhysPoint, PhysRect};

pub const MICA_MAGIC: [u8; 4] = *b"WRMC";
pub const MICA_VERSION: u16 = 1;
pub const MICA_DEFAULT_WIDTH: u16 = 320;
pub const MICA_DEFAULT_HEIGHT: u16 = 180;

pub(crate) const HEADER_BYTES: usize = 28;
const RECORD_BYTES: usize = 36;

/// Cache invalidation key based on per-monitor device names and physical rectangles (never `HMONITOR`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MicaCacheKey {
    pub per_monitor_wallpaper_stamps: Vec<(String, u64)>,
    pub fit_mode: u32,
    pub desktop_solid_bg: ColorRef,
    pub virtual_desktop_id: Option<u64>,
    pub monitor_rects: Vec<(String, PhysRect)>,
}

impl MicaCacheKey {
    /// Computes a deterministic 64-bit FNV-1a hash of the full cache key.
    pub fn key_hash(&self) -> u64 {
        let mut h: u64 = 0xCBF2_9CE4_8422_2325;
        let mix = |h: &mut u64, bytes: &[u8]| {
            for &b in bytes {
                *h ^= b as u64;
                *h = h.wrapping_mul(0x0100_0000_01B3);
            }
        };
        mix(&mut h, &self.fit_mode.to_le_bytes());
        mix(&mut h, &self.desktop_solid_bg.raw().to_le_bytes());
        match self.virtual_desktop_id {
            Some(id) => {
                mix(&mut h, &[1]);
                mix(&mut h, &id.to_le_bytes());
            }
            None => mix(&mut h, &[0]),
        }
        mix(&mut h, &(self.per_monitor_wallpaper_stamps.len() as u32).to_le_bytes());
        for (name, stamp) in &self.per_monitor_wallpaper_stamps {
            mix(&mut h, name.as_bytes());
            mix(&mut h, &[0]);
            mix(&mut h, &stamp.to_le_bytes());
        }
        mix(&mut h, &(self.monitor_rects.len() as u32).to_le_bytes());
        for (name, r) in &self.monitor_rects {
            mix(&mut h, name.as_bytes());
            mix(&mut h, &[0]);
            for v in [r.left, r.top, r.right, r.bottom] {
                mix(&mut h, &v.to_le_bytes());
            }
        }
        h
    }
}

/// Deterministic 64-bit FNV-1a hash for monitor device names.
pub fn device_name_hash(device_name: &str) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in device_name.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01B3);
    }
    h
}

fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for &b in bytes {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Validation errors returned when encoding or decoding a generational Mica cache file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MicaCacheError {
    Truncated,
    BadMagic,
    UnsupportedVersion(u16),
    ChecksumMismatch,
    InvalidMonitorRecord,
    PixelBufferMismatch,
}

/// One monitor slice to encode into `mica_v1.<gen>.bin`.
#[derive(Clone, Copy, Debug)]
pub struct MicaMonitorEntry<'a> {
    pub device_name_hash: u64,
    pub rect: PhysRect,
    pub width: u16,
    pub height: u16,
    pub bgra_opaque: &'a [u8],
}

/// Decoded monitor metadata from a validated `mica_v1.<gen>.bin` buffer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MicaMonitorRecord {
    pub device_name_hash: u64,
    pub rect: PhysRect,
    pub width: u16,
    pub height: u16,
    pub data_offset: u32,
    pub data_len: u32,
}

/// Zero-copy validated view over an encoded or memory-mapped Mica cache file.
#[derive(Clone, Debug)]
pub struct MicaCacheView<'a> {
    pub generation: u64,
    pub key_hash: u64,
    pub monitors: Vec<MicaMonitorRecord>,
    data: &'a [u8],
}

impl<'a> MicaCacheView<'a> {
    /// Returns the validated opaque BGRA pixel slice for monitor index `idx`.
    pub fn pixels(&self, idx: usize) -> Option<&'a [u8]> {
        let rec = self.monitors.get(idx)?;
        let start = rec.data_offset as usize;
        let end = start.checked_add(rec.data_len as usize)?;
        self.data.get(start..end)
    }

    /// Samples the opaque BGRA pixel corresponding to physical screen coordinate `pt`.
    /// Handles negative multi-monitor coordinates (`x < 0`, `y < 0`) with safe UV clamping.
    pub fn sample_bgra_at(&self, pt: PhysPoint) -> Option<[u8; 4]> {
        let idx = self.monitors.iter().position(|m| m.rect.contains(pt)).or_else(|| {
            self.monitors.iter().enumerate().min_by_key(|(_, m)| {
                let cx = pt.x.clamp(m.rect.left, m.rect.right.saturating_sub(1));
                let cy = pt.y.clamp(m.rect.top, m.rect.bottom.saturating_sub(1));
                (pt.x as i64 - cx as i64).abs() + (pt.y as i64 - cy as i64).abs()
            }).map(|(i, _)| i)
        })?;
        let rec = self.monitors[idx];
        let pixels = self.pixels(idx)?;
        let rw = rec.rect.width().max(1) as f32;
        let rh = rec.rect.height().max(1) as f32;
        let u = ((pt.x as f32 - rec.rect.left as f32) / rw).clamp(0.0, 1.0);
        let v = ((pt.y as f32 - rec.rect.top as f32) / rh).clamp(0.0, 1.0);
        let px = ((u * (rec.width.saturating_sub(1)) as f32).round() as usize).min(rec.width as usize - 1);
        let py = ((v * (rec.height.saturating_sub(1)) as f32).round() as usize).min(rec.height as usize - 1);
        let off = (py * rec.width as usize + px) * 4;
        let p = pixels.get(off..off + 4)?;
        Some([p[0], p[1], p[2], 255])
    }
}

/// Encodes monitor slices into the versioned `mica_v1.<gen>.bin` binary format.
pub fn encode_mica_cache(
    generation: u64,
    key_hash: u64,
    monitors: &[MicaMonitorEntry<'_>],
) -> Result<Vec<u8>, MicaCacheError> {
    let count = u16::try_from(monitors.len()).map_err(|_| MicaCacheError::InvalidMonitorRecord)?;
    let table_len = monitors.len() * RECORD_BYTES;
    let mut data_offset = HEADER_BYTES + table_len;
    let mut payload = Vec::with_capacity(table_len);
    let mut pixel_bytes = Vec::new();

    for m in monitors {
        if m.width == 0 || m.height == 0 || m.rect.is_empty() {
            return Err(MicaCacheError::InvalidMonitorRecord);
        }
        let expected = m.width as usize * m.height as usize * 4;
        if m.bgra_opaque.len() != expected {
            return Err(MicaCacheError::PixelBufferMismatch);
        }
        let off_u32 = u32::try_from(data_offset).map_err(|_| MicaCacheError::InvalidMonitorRecord)?;
        let len_u32 = u32::try_from(expected).map_err(|_| MicaCacheError::InvalidMonitorRecord)?;
        payload.extend_from_slice(&m.device_name_hash.to_le_bytes());
        for v in [m.rect.left, m.rect.top, m.rect.right, m.rect.bottom] {
            payload.extend_from_slice(&v.to_le_bytes());
        }
        payload.extend_from_slice(&m.width.to_le_bytes());
        payload.extend_from_slice(&m.height.to_le_bytes());
        payload.extend_from_slice(&off_u32.to_le_bytes());
        payload.extend_from_slice(&len_u32.to_le_bytes());
        for px in m.bgra_opaque.chunks_exact(4) {
            pixel_bytes.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        data_offset = data_offset.checked_add(expected).ok_or(MicaCacheError::InvalidMonitorRecord)?;
    }

    payload.extend_from_slice(&pixel_bytes);
    let checksum = fnv1a_32(&payload);
    let mut out = Vec::with_capacity(HEADER_BYTES + payload.len());
    out.extend_from_slice(&MICA_MAGIC);
    out.extend_from_slice(&MICA_VERSION.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&generation.to_le_bytes());
    out.extend_from_slice(&key_hash.to_le_bytes());
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Strictly validates header, version, FNV-1a checksum, and all monitor offsets/lengths.
pub fn decode_mica_cache(bytes: &[u8]) -> Result<MicaCacheView<'_>, MicaCacheError> {
    if bytes.len() < HEADER_BYTES {
        return Err(MicaCacheError::Truncated);
    }
    if bytes[0..4] != MICA_MAGIC {
        return Err(MicaCacheError::BadMagic);
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != MICA_VERSION {
        return Err(MicaCacheError::UnsupportedVersion(version));
    }
    let count = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
    let generation = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
    let key_hash = u64::from_le_bytes(bytes[16..24].try_into().unwrap());
    let expected_crc = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
    if fnv1a_32(&bytes[HEADER_BYTES..]) != expected_crc {
        return Err(MicaCacheError::ChecksumMismatch);
    }
    let table_end = HEADER_BYTES.checked_add(count * RECORD_BYTES).ok_or(MicaCacheError::Truncated)?;
    if bytes.len() < table_end {
        return Err(MicaCacheError::Truncated);
    }
    let mut monitors = Vec::with_capacity(count);
    for i in 0..count {
        let base = HEADER_BYTES + i * RECORD_BYTES;
        let rec = &bytes[base..base + RECORD_BYTES];
        let rect = PhysRect {
            left: i32::from_le_bytes(rec[8..12].try_into().unwrap()),
            top: i32::from_le_bytes(rec[12..16].try_into().unwrap()),
            right: i32::from_le_bytes(rec[16..20].try_into().unwrap()),
            bottom: i32::from_le_bytes(rec[20..24].try_into().unwrap()),
        };
        let width = u16::from_le_bytes([rec[24], rec[25]]);
        let height = u16::from_le_bytes([rec[26], rec[27]]);
        let data_offset = u32::from_le_bytes(rec[28..32].try_into().unwrap());
        let data_len = u32::from_le_bytes(rec[32..36].try_into().unwrap());
        let expected_len = (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4));
        if width == 0 || height == 0 || rect.is_empty() || expected_len != Some(data_len as usize) {
            return Err(MicaCacheError::InvalidMonitorRecord);
        }
        let end = (data_offset as usize).checked_add(data_len as usize).ok_or(MicaCacheError::InvalidMonitorRecord)?;
        if (data_offset as usize) < table_end || end > bytes.len() {
            return Err(MicaCacheError::InvalidMonitorRecord);
        }
        monitors.push(MicaMonitorRecord {
            device_name_hash: u64::from_le_bytes(rec[0..8].try_into().unwrap()),
            rect,
            width,
            height,
            data_offset,
            data_len,
        });
    }
    Ok(MicaCacheView { generation, key_hash, monitors, data: bytes })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_solid_bgra(w: u16, h: u16, bgr: [u8; 3]) -> Vec<u8> {
        let mut v = Vec::with_capacity(w as usize * h as usize * 4);
        for _ in 0..(w as usize * h as usize) {
            v.extend_from_slice(&[bgr[0], bgr[1], bgr[2], 255]);
        }
        v
    }

    #[test]
    fn encode_decode_roundtrip_and_negative_monitor_uv_sampling() {
        let left_rect = PhysRect { left: -1920, top: -200, right: 0, bottom: 1000 };
        let main_rect = PhysRect { left: 0, top: 0, right: 1920, bottom: 1080 };
        let mut left_px = make_solid_bgra(4, 4, [10, 20, 30]);
        // Center pixel of 4x4 left monitor: u=0.5 -> px=2, v=0.5 -> py=2 -> index 10
        left_px[10 * 4..10 * 4 + 4].copy_from_slice(&[0xAA, 0xBB, 0xCC, 255]);
        let main_px = make_solid_bgra(4, 4, [40, 50, 60]);

        let entries = [
            MicaMonitorEntry {
                device_name_hash: device_name_hash(r"\\.\DISPLAY2"),
                rect: left_rect,
                width: 4,
                height: 4,
                bgra_opaque: &left_px,
            },
            MicaMonitorEntry {
                device_name_hash: device_name_hash(r"\\.\DISPLAY1"),
                rect: main_rect,
                width: 4,
                height: 4,
                bgra_opaque: &main_px,
            },
        ];

        let encoded = encode_mica_cache(7, 0x1234_5678, &entries).expect("encode");
        let view = decode_mica_cache(&encoded).expect("decode");
        assert_eq!(view.generation, 7);
        assert_eq!(view.key_hash, 0x1234_5678);
        assert_eq!(view.monitors.len(), 2);
        assert_eq!(view.monitors[0].rect, left_rect);

        // (-960, 400) is the exact center of left_rect (-1920..0, -200..1000)
        assert_eq!(view.sample_bgra_at(PhysPoint { x: -960, y: 400 }), Some([0xAA, 0xBB, 0xCC, 255]));
        assert_eq!(view.sample_bgra_at(PhysPoint { x: 500, y: 500 }), Some([40, 50, 60, 255]));
    }

    #[test]
    fn decode_rejects_bad_magic_version_checksum_and_truncation() {
        let px = make_solid_bgra(2, 2, [1, 2, 3]);
        let encoded = encode_mica_cache(
            1,
            99,
            &[MicaMonitorEntry {
                device_name_hash: 1,
                rect: PhysRect { left: 0, top: 0, right: 100, bottom: 100 },
                width: 2,
                height: 2,
                bgra_opaque: &px,
            }],
        )
        .unwrap();

        let mut bad_magic = encoded.clone();
        bad_magic[0] = b'X';
        assert_eq!(decode_mica_cache(&bad_magic).unwrap_err(), MicaCacheError::BadMagic);

        let mut bad_ver = encoded.clone();
        bad_ver[4] = 99;
        assert_eq!(decode_mica_cache(&bad_ver).unwrap_err(), MicaCacheError::UnsupportedVersion(99));

        let mut bad_crc = encoded.clone();
        *bad_crc.last_mut().unwrap() ^= 0xFF;
        assert_eq!(decode_mica_cache(&bad_crc).unwrap_err(), MicaCacheError::ChecksumMismatch);

        assert_eq!(decode_mica_cache(&encoded[..12]).unwrap_err(), MicaCacheError::Truncated);
    }

    #[test]
    fn cache_key_changes_when_fit_bg_virtual_desktop_or_monitor_rect_changes() {
        let base = MicaCacheKey {
            per_monitor_wallpaper_stamps: vec![(r"\\.\DISPLAY1".into(), 100)],
            fit_mode: 1,
            desktop_solid_bg: ColorRef::from_rgb(10, 20, 30),
            virtual_desktop_id: Some(1),
            monitor_rects: vec![(r"\\.\DISPLAY1".into(), PhysRect { left: 0, top: 0, right: 1920, bottom: 1080 })],
        };
        let mut diff_fit = base.clone();
        diff_fit.fit_mode = 2;
        let mut diff_bg = base.clone();
        diff_bg.desktop_solid_bg = ColorRef::from_rgb(11, 20, 30);
        let mut diff_vd = base.clone();
        diff_vd.virtual_desktop_id = Some(2);
        let mut diff_rect = base.clone();
        diff_rect.monitor_rects[0].1.left = -1920;

        let h0 = base.key_hash();
        assert_ne!(h0, diff_fit.key_hash());
        assert_ne!(h0, diff_bg.key_hash());
        assert_ne!(h0, diff_vd.key_hash());
        assert_ne!(h0, diff_rect.key_hash());
    }
}
