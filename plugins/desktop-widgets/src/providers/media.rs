//! Media widget data and controls through Windows' Global System Media Transport Controls (GSMTC).

use std::sync::{Arc, Mutex};
use super::media_art::Art;
use super::{lock, notify};
use winrust_common::widgets::Kind;
use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager};

#[derive(Clone, Default)]
pub struct Snap {
    pub active: bool,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// Position and length in milliseconds; `pos` was true at `at` (unix ms).
    pub pos: i64,
    pub len: i64,
    pub at: u64,
    /// TimelineProperties were available: progress can be clicked to seek.
    pub seekable: bool,
    /// Start offset of the reported timeline in 100 ns units.
    pub start_ticks: i64,
    pub art: Option<Arc<Art>>,
    pub art_hash: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Prev,
    Toggle,
    Next,
}

static SNAP: Mutex<Snap> = Mutex::new(Snap {
    active: false, title: String::new(), artist: String::new(), playing: false, pos: 0, len: 0, at: 0, seekable: false, start_ticks: 0, art: None, art_hash: 0,
});
static MANAGER: Mutex<Option<Manager>> = Mutex::new(None);
static ART: Mutex<ArtState> = Mutex::new(ArtState { track_key: 0, hash: 0, art: None });

struct ArtState {
    track_key: u64,
    hash: u64,
    art: Option<Arc<Art>>,
}

pub fn snapshot() -> Snap {
    lock(&SNAP).clone()
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn track_key(title: &str, artist: &str) -> u64 {
    let mut k = title.trim().bytes().collect::<Vec<u8>>();
    k.push(0);
    k.extend_from_slice(artist.trim().as_bytes());
    fnv(&k)
}

/// Current position in ms, advanced from the last reported sample while playing.
pub fn position(s: &Snap) -> i64 {
    if s.len <= 0 {
        return 0;
    }
    let mut pos = s.pos;
    if s.playing && s.at > 0 {
        let now = wall_ms();
        if now > s.at {
            pos += (now - s.at) as i64;
        }
    }
    pos.clamp(0, s.len)
}

pub fn wall_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn manager() -> Option<Manager> {
    static MTA: std::sync::Once = std::sync::Once::new();
    // the threads that use it come and go: COM stays up without them
    MTA.call_once(|| unsafe { let _ = windows::Win32::System::Com::CoIncrementMTAUsage(); });
    let mut kept = lock(&MANAGER);
    if kept.as_ref().is_none_or(|m| m.GetSessions().is_err()) {
        *kept = Manager::RequestAsync().and_then(|a| a.join()).ok();
    }
    kept.clone()
}

fn session() -> Option<Session> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;
    let m = manager()?;
    let sessions = m.GetSessions().ok()?;
    let all = (0..sessions.Size().unwrap_or(0)).filter_map(|i| sessions.GetAt(i).ok());
    let mut paused = None;
    for s in all {
        let playing = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|v| v == Status::Playing);
        if playing {
            return Some(s);
        }
        if paused.is_none() {
            paused = Some(s);
        }
    }
    paused.or_else(|| m.GetCurrentSession().ok())
}

/// Opens the session thumbnail and returns its encoded bytes (off the UI thread).
fn thumb_bytes(p: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties) -> Option<Vec<u8>> {
    let thumb = p.Thumbnail().ok()?;
    let stream = thumb.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()? as usize;
    if size == 0 || size > 8 * 1024 * 1024 {
        return None;
    }
    let input = stream.GetInputStreamAt(0).ok()?;
    let reader = windows::Storage::Streams::DataReader::CreateDataReader(&input).ok()?;
    let got = reader.LoadAsync(size as u32).ok()?.join().ok()? as usize;
    if got == 0 {
        return None;
    }
    let mut buf = vec![0u8; got];
    reader.ReadBytes(&mut buf).ok()?;
    Some(buf)
}

fn read() -> SnapshotRead {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as S;
    let Some(s) = session() else { return SnapshotRead::None };
    let mut out = Snap { active: true, ..Default::default() };
    let mut fetched_art: Option<Option<Vec<u8>>> = None;
    if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|a| a.join()) {
        out.title = p.Title().map(|t| t.to_string()).unwrap_or_default().trim().to_string();
        out.artist = p.Artist().map(|t| t.to_string()).unwrap_or_default().trim().to_string();
        let key = track_key(&out.title, &out.artist);
        if lock(&ART).track_key != key {
            fetched_art = Some(thumb_bytes(&p));
        }
    }
    if let Some(fetched) = fetched_art {
        let key = track_key(&out.title, &out.artist);
        let mut st = lock(&ART);
        match fetched {
            Some(bytes) => {
                let hash = fnv(&bytes);
                if st.hash != hash || st.art.is_none() {
                    st.hash = hash;
                    st.art = super::media_art::decode(&bytes, 96).map(Arc::new);
                }
            }
            None => {
                st.hash = 0;
                st.art = None;
            }
        }
        st.track_key = key;
    }
    {
        let st = lock(&ART);
        out.art = st.art.clone();
        out.art_hash = st.hash;
    }
    out.playing = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|st| st == S::Playing);
    let at = wall_ms();
    if let Ok(t) = s.GetTimelineProperties() {
        if let (Ok(start), Ok(end), Ok(pos)) = (t.StartTime(), t.EndTime(), t.Position()) {
            if end.Duration > start.Duration {
                out.seekable = true;
                out.start_ticks = start.Duration;
            }
            let (start, end) = (start.Duration, end.Duration);
            let mut pos = pos.Duration - start;
            if out.playing {
                // LastUpdatedTime is in 100 ns units since 1601; advance the sample by its age
                if let Ok(upd) = t.LastUpdatedTime() {
                    let age = (at as i64 + 11_644_473_600_000) * 10_000 - upd.UniversalTime;
                    if (0..36_000_000_000).contains(&age) {
                        pos += age;
                    }
                }
            }
            let span = (end - start).max(0);
            out.pos = pos.clamp(0, span) / 10_000;
            out.len = span / 10_000;
        }
    }
    out.at = at;
    SnapshotRead::Some(out)
}

enum SnapshotRead {
    None,
    Some(Snap),
}

pub fn start() {
    let _ = std::thread::Builder::new().name("widgets-media".into()).spawn(|| {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        loop {
            super::idle_sleep(2000);
            if crate::app::paused() {
                continue;
            }
            let next = match read() {
                SnapshotRead::None => {
                    let mut st = lock(&ART);
                    st.track_key = 0;
                    st.hash = 0;
                    st.art = None;
                    Snap::default()
                }
                SnapshotRead::Some(s) => s,
            };
            let changed = {
                let mut cur = lock(&SNAP);
                let changed = cur.active != next.active
                    || cur.title != next.title
                    || cur.artist != next.artist
                    || cur.playing != next.playing
                    || cur.art_hash != next.art_hash
                    || cur.seekable != next.seekable
                    || (next.len - cur.len).abs() > 500
                    || (cur.len == 0 && next.len > 0)
                    || (cur.playing && wall_ms().saturating_sub(cur.at) >= 1500)
                    || (!cur.playing && cur.pos != next.pos);
                *cur = next;
                changed
            };
            if changed {
                notify(Kind::Media);
            }
        }
    });
}

fn after_command() {
    let next = match read() {
        SnapshotRead::None => Snap::default(),
        SnapshotRead::Some(s) => s,
    };
    *lock(&SNAP) = next;
    notify(Kind::Media);
}

/// Sends a transport command off the UI thread.
pub fn command(cmd: Cmd) {
    if cmd == Cmd::Toggle {
        let mut s = lock(&SNAP);
        if s.active {
            s.playing = !s.playing;
            s.at = wall_ms();
        }
    }
    let _ = std::thread::Builder::new().name("widgets-media-cmd".into()).spawn(move || {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        if let Some(s) = session() {
            let _ = match cmd {
                Cmd::Prev => s.TrySkipPreviousAsync().and_then(|a| a.join()),
                Cmd::Next => s.TrySkipNextAsync().and_then(|a| a.join()),
                Cmd::Toggle => s.TryTogglePlayPauseAsync().and_then(|a| a.join()),
            };
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        after_command();
    });
}

/// Seeks to `part` (0..1) of the current track when the player exposes TimelineProperties.
pub fn seek(part: f32) {
    let part = part.clamp(0.0, 1.0);
    let len = {
        let mut s = lock(&SNAP);
        if !s.active || !s.seekable || s.len <= 0 {
            return;
        }
        let pos = (s.len as f32 * part) as i64;
        s.pos = pos;
        s.at = wall_ms();
        s.len
    };
    let _ = std::thread::Builder::new().name("widgets-media-seek".into()).spawn(move || {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        if let Some(s) = session() {
            let start = s.GetTimelineProperties().and_then(|t| t.StartTime()).map_or(0, |t| t.Duration);
            let _ = s.TryChangePlaybackPositionAsync(start + (len as f64 * part as f64) as i64 * 10_000).and_then(|a| a.join());
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        after_command();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_advances_only_while_playing() {
        let now = wall_ms();
        let mut s = Snap { active: true, playing: true, pos: 10_000, len: 100_000, at: now.saturating_sub(3000), ..Default::default() };
        let p = position(&s);
        assert!((12_000..=13_500).contains(&p), "advanced position {p}");
        s.playing = false;
        assert_eq!(position(&s), 10_000);
        s.at = now.saturating_sub(500_000);
        s.playing = true;
        assert_eq!(position(&s), 100_000); // clamped to the track length
        s.len = 0;
        assert_eq!(position(&s), 0);
    }

    #[test]
    fn track_key_and_hash_change_with_content() {
        assert_eq!(track_key("A", "B"), track_key(" A ", "B"));
        assert_ne!(track_key("A", "B"), track_key("A2", "B"));
        assert_ne!(fnv(b"art1"), fnv(b"art2"));
    }
}
