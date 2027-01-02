//! Async Windows Shell `IPropertyStore` media metadata reader + shared cache for the Details pane,
//! Details-view extra columns (Dimensions, Length, FPS, Bitrate, Created), and media-column sorting.
//! Never runs COM property extraction on the UI thread and skips OneDrive cloud-only files (`0x0044_0000`).

use std::{
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
};
use windows::{
    Win32::{
        Foundation::{FILETIME, PROPERTYKEY},
        System::{
            Com::{
                CoTaskMemFree,
                StructuredStorage::{
                    PROPVARIANT, PropVariantToFileTime, PropVariantToStringAlloc,
                    PropVariantToUInt32, PropVariantToUInt64,
                },
            },
            Variant::PSTF_UTC,
        },
        UI::Shell::PropertiesSystem::{
            GPS_DEFAULT, IPropertyStore, SHGetPropertyStoreFromParsingName,
        },
    },
    core::{GUID, PCWSTR},
};

mod cache;
mod format;
mod worker;
pub(crate) use cache::{created_of, get_cached, get_or_read, note_created};
pub(crate) use format::{
    format_audio_summary, format_bitrate, format_dims, format_duration, format_fps,
};
pub(crate) use worker::{drain, ensure_for_sort, request_async};

const PKEY_MEDIA_DURATION: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x64440490_4c8b_11d1_8b70_080036b11a03),
    pid: 3,
};
const PKEY_AUDIO_BITRATE: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x64440490_4c8b_11d1_8b70_080036b11a03),
    pid: 4,
};
const PKEY_AUDIO_SAMPLE_RATE: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x64440490_4c8b_11d1_8b70_080036b11a03),
    pid: 5,
};
const PKEY_AUDIO_CHANNELS: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x64440490_4c8b_11d1_8b70_080036b11a03),
    pid: 7,
};
const PKEY_VIDEO_WIDTH: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x64440491_4c8b_11d1_8b70_080036b11a03),
    pid: 3,
};
const PKEY_VIDEO_HEIGHT: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x64440491_4c8b_11d1_8b70_080036b11a03),
    pid: 4,
};
const PKEY_VIDEO_FPS: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x64440491_4c8b_11d1_8b70_080036b11a03),
    pid: 6,
};
const PKEY_VIDEO_BITRATE: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x64440491_4c8b_11d1_8b70_080036b11a03),
    pid: 8,
};
const PKEY_VIDEO_TOTAL_BITRATE: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x64440491_4c8b_11d1_8b70_080036b11a03),
    pid: 43,
};
const PKEY_IMAGE_WIDTH: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x6444048f_4c8b_11d1_8b70_080036b11a03),
    pid: 3,
};
const PKEY_IMAGE_HEIGHT: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x6444048f_4c8b_11d1_8b70_080036b11a03),
    pid: 4,
};
const PKEY_IMAGE_BIT_DEPTH: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x6444048f_4c8b_11d1_8b70_080036b11a03),
    pid: 7,
};
const PKEY_PHOTO_DATE_TAKEN: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x14b81da1_0135_4d31_96d9_6cbfc9671a99),
    pid: 36867,
};
const PKEY_MUSIC_ARTIST: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x56a3372e_ce9c_11d2_9f0e_006097c686f6),
    pid: 2,
};
const PKEY_MUSIC_ALBUM: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x56a3372e_ce9c_11d2_9f0e_006097c686f6),
    pid: 4,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct MediaMeta {
    pub(crate) duration_100ns: Option<u64>,
    pub(crate) width: Option<u32>,
    pub(crate) height: Option<u32>,
    /// Milliframes per second (e.g. `60000` = `60.00 fps`, `29970` = `29.97 fps`).
    pub(crate) fps_milli: Option<u32>,
    /// Video data rate in bits/sec.
    pub(crate) video_bitrate: Option<u32>,
    /// Total bitrate in bits/sec.
    pub(crate) total_bitrate: Option<u32>,
    /// Audio bitrate in bits/sec.
    pub(crate) audio_bitrate: Option<u32>,
    pub(crate) audio_channels: Option<u32>,
    pub(crate) audio_sample_rate: Option<u32>,
    pub(crate) bit_depth: Option<u32>,
    pub(crate) date_taken: Option<u64>,
    pub(crate) artist: Option<String>,
    pub(crate) album: Option<String>,
    /// File creation time in UTC FILETIME ticks.
    pub(crate) created: Option<u64>,
}

impl MediaMeta {
    pub(crate) fn dims(&self) -> Option<(u32, u32)> {
        match (self.width, self.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => Some((w, h)),
            _ => None,
        }
    }

    pub(crate) fn effective_total_bitrate(&self) -> Option<u32> {
        self.total_bitrate.filter(|&b| b > 0).or_else(|| {
            match (
                self.video_bitrate.filter(|&b| b > 0),
                self.audio_bitrate.filter(|&b| b > 0),
            ) {
                (Some(v), Some(a)) => Some(v.saturating_add(a)),
                (Some(v), None) => Some(v),
                (None, Some(a)) => Some(a),
                _ => None,
            }
        })
    }
}

pub(crate) fn is_video(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "mp4" | "mkv" | "mov" | "avi" | "wmv" | "webm" | "m4v" | "mpg" | "mpeg"
                | "ts" | "m2ts" | "flv" | "3gp" | "ogv" | "asf" | "vob"
        )
    })
}

pub(crate) fn is_audio(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "mp3" | "flac" | "wav" | "m4a" | "aac" | "ogg" | "opus" | "wma" | "alac" | "aiff" | "ape"
        )
    })
}

/// Video and audio extensions whose Windows Shell property store can expose duration / bitrate.
pub(crate) fn is_duration_media(path: &Path) -> bool {
    is_video(path) || is_audio(path)
}

pub(crate) fn is_media_file(path: &Path) -> bool {
    is_duration_media(path)
        || crate::is_pic(path)
        || path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("ico"))
}

/// True when `path` is a dehydrated cloud placeholder (`FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS`).
pub(crate) fn is_cloud_placeholder(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| (m.file_attributes() & 0x0044_0000) != 0)
}

/// Encodes an absolute local path to NUL-terminated UTF-16 without lossy replacement; rejects interior NULs.
pub(crate) fn path_wide(path: &Path) -> Option<Vec<u16>> {
    if !path.is_absolute() {
        return None;
    }
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return None;
    }
    wide.push(0);
    Some(wide)
}

fn pv_u32(pv: &PROPVARIANT) -> Option<u32> {
    let v = unsafe { PropVariantToUInt32(pv).ok()? };
    (v > 0).then_some(v)
}

fn pv_u64(pv: &PROPVARIANT) -> Option<u64> {
    let v = unsafe { PropVariantToUInt64(pv).ok()? };
    (v > 0).then_some(v)
}

fn pv_filetime(pv: &PROPVARIANT) -> Option<u64> {
    let ft: FILETIME = unsafe { PropVariantToFileTime(pv, PSTF_UTC).ok()? };
    let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
    (ticks > 0).then_some(ticks)
}

fn pv_string(pv: &PROPVARIANT) -> Option<String> {
    unsafe {
        let p = PropVariantToStringAlloc(pv).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
}

fn get_val(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<PROPVARIANT> {
    let pv = unsafe { store.GetValue(key).ok()? };
    if pv.is_empty() { None } else { Some(pv) }
}

/// Reads Windows Shell properties + creation time for `path` (blocking; call on worker threads only).
/// Skips OneDrive online-only files (`FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS`).
/// Uses `GPS_DEFAULT` rather than `GPS_FASTPROPERTIESONLY` because container media properties
/// (duration, dimensions, frame rate, bitrates, audio channels/sample rate) require the Shell property
/// handler to inspect the file's media headers; `GPS_FASTPROPERTIESONLY` skips handler reads.
pub(crate) fn read_media_meta(path: &Path) -> MediaMeta {
    let mut meta = MediaMeta::default();
    let Ok(md) = std::fs::metadata(path) else { return meta };
    let c = md.creation_time();
    if c > 0 { meta.created = Some(c); }
    if md.is_dir() || (md.file_attributes() & 0x0044_0000) != 0 { return meta; }
    if !is_media_file(path) { return meta; }

    let Some(wide) = path_wide(path) else { return meta };
    let store: Option<IPropertyStore> = unsafe {
        SHGetPropertyStoreFromParsingName(PCWSTR(wide.as_ptr()), None, GPS_DEFAULT).ok()
    };
    let Some(store) = store else { return meta };

    if is_video(path) {
        meta.duration_100ns = get_val(&store, &PKEY_MEDIA_DURATION).as_ref().and_then(pv_u64);
        meta.width = get_val(&store, &PKEY_VIDEO_WIDTH).as_ref().and_then(pv_u32);
        meta.height = get_val(&store, &PKEY_VIDEO_HEIGHT).as_ref().and_then(pv_u32);
        meta.fps_milli = get_val(&store, &PKEY_VIDEO_FPS).as_ref().and_then(pv_u32);
        meta.video_bitrate = get_val(&store, &PKEY_VIDEO_BITRATE).as_ref().and_then(pv_u32);
        meta.total_bitrate = get_val(&store, &PKEY_VIDEO_TOTAL_BITRATE).as_ref().and_then(pv_u32);
        meta.audio_bitrate = get_val(&store, &PKEY_AUDIO_BITRATE).as_ref().and_then(pv_u32);
        meta.audio_channels = get_val(&store, &PKEY_AUDIO_CHANNELS).as_ref().and_then(pv_u32);
        meta.audio_sample_rate = get_val(&store, &PKEY_AUDIO_SAMPLE_RATE).as_ref().and_then(pv_u32);
    } else if is_audio(path) {
        meta.duration_100ns = get_val(&store, &PKEY_MEDIA_DURATION).as_ref().and_then(pv_u64);
        meta.audio_bitrate = get_val(&store, &PKEY_AUDIO_BITRATE).as_ref().and_then(pv_u32);
        meta.audio_channels = get_val(&store, &PKEY_AUDIO_CHANNELS).as_ref().and_then(pv_u32);
        meta.audio_sample_rate = get_val(&store, &PKEY_AUDIO_SAMPLE_RATE).as_ref().and_then(pv_u32);
        meta.artist = get_val(&store, &PKEY_MUSIC_ARTIST).as_ref().and_then(pv_string);
        meta.album = get_val(&store, &PKEY_MUSIC_ALBUM).as_ref().and_then(pv_string);
    } else {
        meta.width = get_val(&store, &PKEY_IMAGE_WIDTH).as_ref().and_then(pv_u32);
        meta.height = get_val(&store, &PKEY_IMAGE_HEIGHT).as_ref().and_then(pv_u32);
        meta.bit_depth = get_val(&store, &PKEY_IMAGE_BIT_DEPTH).as_ref().and_then(pv_u32);
        meta.date_taken = get_val(&store, &PKEY_PHOTO_DATE_TAKEN).as_ref().and_then(pv_filetime);
    }
    meta
}
