//! Human-readable formatting helpers for `MediaMeta` values (all units localized via catalogs).

use winrust_common::{tr, trf};

use super::MediaMeta;

pub(crate) fn format_duration(ticks_100ns: u64) -> String {
    let total_secs = (ticks_100ns + 5_000_000) / 10_000_000;
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

pub(crate) fn format_fps(fps_milli: u32) -> String {
    let fps = fps_milli as f64 / 1000.0;
    trf!("rust_explorer.media_fps", fps)
}

pub(crate) fn format_bitrate(bps: u32) -> String {
    let kbps = (bps as u64).div_ceil(1000);
    trf!("rust_explorer.media_bitrate", kbps)
}

pub(crate) fn format_dims(w: u32, h: u32) -> String {
    format!("{w} × {h}")
}

pub(crate) fn format_sample_rate(hz: u32) -> String {
    let num = if hz.is_multiple_of(1000) {
        format!("{}", hz / 1000)
    } else {
        let s = format!("{:.3}", hz as f64 / 1000.0);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    trf!("rust_explorer.media_sample_rate", num)
}

pub(crate) fn format_audio_summary(meta: &MediaMeta) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(bps) = meta.audio_bitrate.filter(|&b| b > 0) {
        parts.push(format_bitrate(bps));
    }
    if let Some(ch) = meta.audio_channels.filter(|&c| c > 0) {
        let lbl = match ch {
            1 => tr!("rust_explorer.media_mono").to_string(),
            2 => tr!("rust_explorer.media_stereo").to_string(),
            n => trf!("rust_explorer.media_channels", n),
        };
        parts.push(lbl);
    }
    if let Some(sr) = meta.audio_sample_rate.filter(|&s| s > 0) {
        parts.push(format_sample_rate(sr));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::media_props::{is_audio, is_duration_media, is_video, path_wide};

    #[test]
    fn formats_duration_fps_bitrate_and_audio_cleanly() {
        assert_eq!(format_duration(0), "00:00:00");
        assert_eq!(format_duration(65_000_000_000), "01:48:20");
        assert_eq!(format_duration(90 * 10_000_000), "00:01:30");
        assert!(format_fps(60_000).contains("60.00"));
        assert!(format_fps(29_970).contains("29.97"));
        assert!(format_bitrate(12_345_678).contains("12346"));
        assert!(format_sample_rate(48_000).contains("48"));
        assert!(format_sample_rate(44_100).contains("44.1"));
        assert_eq!(format_dims(3840, 2160), "3840 × 2160");

        let m = MediaMeta {
            video_bitrate: Some(8_000_000),
            audio_bitrate: Some(192_000),
            audio_channels: Some(2),
            audio_sample_rate: Some(48_000),
            ..Default::default()
        };
        assert_eq!(m.effective_total_bitrate(), Some(8_192_000));
        let summary = format_audio_summary(&m).unwrap();
        assert!(summary.contains("192"));
        assert!(summary.contains("48"));
    }

    #[test]
    fn recognizes_video_and_audio_extensions() {
        assert!(is_video(Path::new("clip.MP4")));
        assert!(is_video(Path::new("movie.mkv")));
        assert!(is_video(Path::new("disc.vob")));
        assert!(is_audio(Path::new("track.flac")));
        assert!(is_audio(Path::new("song.mp3")));
        assert!(is_duration_media(Path::new("disc.vob")));
        assert!(!is_video(Path::new("readme.txt")));
        assert!(!is_audio(Path::new("photo.png")));
        assert!(!is_duration_media(Path::new("photo.png")));
    }

    #[test]
    fn path_wide_requires_absolute_without_interior_nul() {
        assert!(path_wide(Path::new("relative.mp4")).is_none());
        assert!(path_wide(Path::new(&r"C:\bad\a\0b.mp4".replace("\\0", "\0"))).is_none());
        assert!(path_wide(Path::new(r"C:\Videos\clip.mp4")).is_some());
    }
}
