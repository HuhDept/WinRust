//! In-pane audio and video. Only explicit user actions start the decoder.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::sync::Arc;
use crate::ui::{inside, mix, text as draw};

mod video;
pub(super) mod audio_start;
mod vlc;

pub(super) const TICK: usize = 12;
const PLAY: i32 = 10;
const SEEK: i32 = 11;
const MUTE: i32 = 12;
const VOLUME: i32 = 13;
const BACK: i32 = 14;
const AHEAD: i32 = 15;

pub(super) fn kind(ext: &str) -> Option<bool> {
    match ext {
        "mp3" | "flac" | "wav" | "wave" | "aiff" | "aif" | "ogg" | "oga" | "opus" | "aac" | "m4a" | "wma" | "alac" | "ac3" | "ape" => Some(false),
        "mp4" | "m4v" | "mov" | "mkv" | "avi" | "webm" | "wmv" | "mpeg" | "mpg" | "m2ts" | "mts" | "ts" | "flv" | "3gp" | "ogv" | "vob" => Some(true),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Phase { #[default] Loading, Paused, Opening, Playing, Ended, Missing, Error }
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Status { pos: i64, len: i64, phase: Phase }
impl Status {
    fn playing(self) -> bool { matches!(self.phase, Phase::Playing | Phase::Opening) }
}
struct View { seq: u64, status: Mutex<Status>, video: video::Video, poster: Mutex<Option<Bitmap>> }
impl View {
    fn status(&self) -> Status { *self.status.lock().unwrap_or_else(|e| e.into_inner()) }
    fn set_phase(&self, phase: Phase) { self.status.lock().unwrap_or_else(|e| e.into_inner()).phase = phase; }
}

enum Cmd { Open(PathBuf, Arc<View>, i32, bool), Toggle, Seek(i64), Volume(i32, bool), Close, Shutdown }

thread_local! {
    static CURRENT: RefCell<Option<Arc<View>>> = const { RefCell::new(None) };
    static LAST: Cell<Status> = const { Cell::new(Status { pos: 0, len: 0, phase: Phase::Loading }) };
    static VOLUME_LEVEL: Cell<i32> = const { Cell::new(65) };
    static MUTED: Cell<bool> = const { Cell::new(false) };
    static SLIDER: Cell<i32> = const { Cell::new(0) };
    static SCRUB: Cell<Option<i64>> = const { Cell::new(None) };
    static PRESSED: Cell<i32> = const { Cell::new(0) };
}
fn current() -> Option<Arc<View>> { CURRENT.with_borrow(Clone::clone) }
/// A shell thumbnail can be slow to decode. Never make Play or playback
/// initialization wait for it. A late thumbnail cannot replace a live frame.
fn request_poster(h: HWND, path: PathBuf, view: &Arc<View>) {
    type Job = (isize, PathBuf, std::sync::Weak<View>);
    static POSTERS: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
    let tx = POSTERS.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            for (window, path, weak) in rx {
                let Some(v) = weak.upgrade() else { continue; };
                if v.seq != SEQ.load(Ordering::Relaxed) || v.status().playing() { continue; }
                let Some(bmp) = sh::image(&path, 960).map(Bitmap) else { continue; };
                if v.seq != SEQ.load(Ordering::Relaxed) || v.status().playing() { continue; }
                if let Ok(mut slot) = v.poster.lock() { *slot = Some(bmp); }
                unsafe { InvalidateRect(window as HWND, ptr::null(), 0); }
            }
        });
        tx
    });
    let _ = tx.send((h as isize, path, Arc::downgrade(view)));
}

pub(super) unsafe fn shutdown(h: HWND) {
    stop(h);
    vlc::shutdown();
}

pub(super) unsafe fn start(h: HWND, path: PathBuf, video: bool) {
    let v = Arc::new(View { seq: SEQ.load(Ordering::Relaxed), status: Mutex::new(Status::default()), video: video::Video::new(), poster: Mutex::new(None) });
    CURRENT.set(Some(v.clone()));
    LAST.set(Status::default());
    vlc::send(Cmd::Open(path.clone(), v.clone(), VOLUME_LEVEL.get(), MUTED.get()));
    if video { request_poster(h, path, &v); }
    SetTimer(h, TICK, 70, None);
}
pub(super) unsafe fn stop(h: HWND) {
    if CURRENT.take().is_none() { return; }
    KillTimer(h, TICK);
    vlc::send(Cmd::Close);
    SCRUB.set(None);
    PRESSED.set(0);
    if SLIDER.replace(0) != 0 && GetCapture() == h { ReleaseCapture(); }
}

pub(super) unsafe fn tick(h: HWND) {
    let Some(v) = current() else { return; };
    let s = v.status();
    let last = LAST.replace(s);
    if last.playing() != s.playing() { SetTimer(h, TICK, if s.playing() { 30 } else { 160 }, None); }
    if s.playing() || s != last { InvalidateRect(h, ptr::null(), 0); }
}

fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) }
    else { format!("{}:{:02}", s / 60, s % 60) }
}

struct Layout { picture: RECT, seek: RECT, play: RECT, back: RECT, ahead: RECT, mute: RECT, volume: RECT }
fn layout(r: RECT) -> Layout {
    let (left, right) = (r.left + sc(9), r.right - sc(9));
    let full = right - left >= sc(205);
    let button = |x: i32, w: i32| rc(x, r.bottom - sc(42), x + sc(w), r.bottom - sc(6));
    let empty = RECT::default();
    let play = button(left, 36);
    Layout {
        picture: rc(r.left, r.top, r.right, (r.bottom - sc(89)).max(r.top)),
        seek: rc(left, r.bottom - sc(88), right, r.bottom - sc(68)),
        play,
        back: if full { button(play.right + sc(5), 28) } else { empty },
        ahead: if full { button(play.right + sc(35), 28) } else { empty },
        mute: button(right - sc(83), 28),
        volume: rc(right - sc(53), r.bottom - sc(36), right, r.bottom - sc(12)),
    }
}

pub(super) fn hit(r: RECT, x: i32, y: i32) -> i32 {
    if CURRENT.with_borrow(Option::is_none) || !inside(&r, x, y) { return 0; }
    let g = layout(r);
    for (rect, id) in [(g.seek, SEEK), (g.volume, VOLUME), (g.mute, MUTE), (g.play, PLAY), (g.back, BACK), (g.ahead, AHEAD), (g.picture, PLAY)] {
        if inside(&rect, x, y) { return id; }
    }
    0
}

fn fraction(r: RECT, x: i32) -> f64 { ((x - r.left) as f64 / (r.right - r.left).max(1) as f64).clamp(0.0, 1.0) }

fn set_volume(level: i32, muted: bool) {
    VOLUME_LEVEL.set(level.clamp(0, 100));
    MUTED.set(muted);
    vlc::send(Cmd::Volume(VOLUME_LEVEL.get(), muted));
}
fn seek_by(by: i64) {
    if let Some(view) = current() {
        let s = view.status();
        if s.len > 0 { vlc::send(Cmd::Seek((s.pos + by).clamp(0, s.len))); }
    }
}

pub(super) unsafe fn input(h: HWND, r: RECT, m: u32, wp: WPARAM, x: i32, y: i32) -> bool {
    if CURRENT.with_borrow(Option::is_none) { return false; }
    let action = hit(r, x, y);
    let g = layout(r);
    match m {
        WM_KEYDOWN => match wp {
            0x20 | 0x0d => vlc::send(Cmd::Toggle),
            0x4d => set_volume(VOLUME_LEVEL.get(), !MUTED.get()),
            0x25 => seek_by(-5000),
            0x27 => seek_by(5000),
            0x26 | 0x28 => set_volume(VOLUME_LEVEL.get() + if wp == 0x26 { 5 } else { -5 }, false),
            _ => return false,
        },
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if action >= PLAY => {
            SetFocus(h);
            if matches!(action, SEEK | VOLUME) {
                SLIDER.set(action);
                SetCapture(h);
            } else {
                PRESSED.set(action);
                match action {
                    PLAY => vlc::send(Cmd::Toggle),
                    BACK => seek_by(-10000),
                    AHEAD => seek_by(10000),
                    MUTE => set_volume(VOLUME_LEVEL.get(), !MUTED.get()),
                    _ => {}
                }
            }
        }
        WM_MOUSEMOVE if SLIDER.get() != 0 => {}
        WM_LBUTTONUP | WM_CAPTURECHANGED if SLIDER.get() != 0 || PRESSED.get() != 0 => {
            PRESSED.set(0);
            SLIDER.set(0);
            if let Some(ms) = SCRUB.take() { vlc::send(Cmd::Seek(ms)); }
            if GetCapture() == h { ReleaseCapture(); }
        }
        _ => return false,
    }
    if SLIDER.get() == VOLUME {
        set_volume((fraction(g.volume, x) * 100.0).round() as i32, false);
    } else if let Some(view) = current().filter(|_| SLIDER.get() == SEEK) {
        SCRUB.set(Some((fraction(g.seek, x) * view.status().len as f64) as i64));
    }
    InvalidateRect(h, ptr::null(), 0);
    true
}

unsafe fn slider(dc: HDC, area: RECT, amount: f64, id: i32) {
    let y = (area.top + area.bottom) / 2;
    let x = area.left + ((area.right - area.left) as f64 * amount.clamp(0.0, 1.0)) as i32;
    let t = sc(2);
    fill(dc, rc(area.left, y - t, area.right, y + t), mix(pal().text, paint::surface(), 0.75), sc(4));
    fill(dc, rc(area.left, y - t, x, y + t), pal().accent, sc(4));
    let radius = sc(if HOT.get() == id || SLIDER.get() == id { 6 } else { 4 });
    fill(dc, rc(x - radius, y - radius, x + radius, y + radius), pal().accent, radius * 2);
}

pub(super) unsafe fn paint(dc: HDC, r: RECT, video: bool) -> String {
    let Some(view) = current() else { return String::new(); };
    let g = layout(r);
    let s = view.status();
    if s.phase == Phase::Missing { paint::message(dc, r, "\u{E768}", "VLC 3 is required for playback"); return String::new(); }
    if r.bottom - r.top < sc(95) { return String::new(); }
    if g.picture.bottom > g.picture.top + sc(22) && !(video && view.video.paint(dc, g.picture)) {
        let poster = view.poster.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(b) = poster.as_ref() {
            details::paint_image(dc, b.0 as HBITMAP, g.picture.left, g.picture.top, g.picture.right - g.picture.left, g.picture.bottom - g.picture.top);
        } else {
            paint::glyph(dc, 48, if video { "\u{E714}" } else { "\u{E8D6}" }, g.picture, pal().accent);
        }
    }
    let pos = SCRUB.get().unwrap_or(s.pos);
    slider(dc, g.seek, pos as f64 / s.len.max(1) as f64, SEEK);
    paint::font(dc, 12, 400);
    let time = rc(g.seek.left, g.seek.bottom, g.seek.right, g.play.top - sc(2));
    draw(dc, &clock(pos), time, pal().text, DT_LEFT);
    draw(dc, &clock(s.len), time, pal().dim, DT_RIGHT);
    let accent = if HOT.get() == PLAY { mix(pal().accent, pal().text, 0.17) } else { pal().accent };
    fill(dc, g.play, accent, sc(36));
    paint::glyph(dc, 16, if s.playing() { "\u{E769}" } else { "\u{E768}" }, g.play, pal().bg);
    if g.back.right > 0 {
        paint::button(dc, BACK, g.back, "\u{E892}", true);
        paint::button(dc, AHEAD, g.ahead, "\u{E893}", true);
    }
    let muted = MUTED.get() || VOLUME_LEVEL.get() == 0;
    paint::button(dc, MUTE, g.mute, if muted { "\u{E74F}" } else { "\u{E995}" }, true);
    slider(dc, g.volume, if muted { 0.0 } else { VOLUME_LEVEL.get() as f64 / 100.0 }, VOLUME);
    match s.phase {
        Phase::Error => t!("Ошибка воспроизведения", "Cannot play this file", ar: "تعذّر تشغيل هذا الملف", de: "Wiedergabe fehlgeschlagen", ja: "このファイルを再生できません", pt: "Não foi possível reproduzir este arquivo", zh: "无法播放此文件", cs: "Soubor nelze přehrát", es: "No se puede reproducir este archivo", fr: "Impossible de lire ce fichier", tr: "Bu dosya oynatılamıyor", tw: "無法播放此檔案", ko: "이 파일을 재생할 수 없습니다", uk: "Не вдалося відтворити цей файл").into(),
        Phase::Opening | Phase::Loading => "VLC  ·  …".into(),
        _ => format!("VLC  ·  {}%", if muted { 0 } else { VOLUME_LEVEL.get() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seek_and_volume_stay_separate_in_small_previews() {
        for w in [205, 230, 280, 620] {
            let g = layout(rc(0, 0, sc(w - 24), sc(260)));
            assert!(g.play.right < g.mute.left && g.ahead.right <= g.mute.left && g.mute.right < g.volume.left);
            assert_eq!(fraction(g.seek, g.seek.left - 10), 0.0);
            assert_eq!(fraction(g.seek, g.seek.right + 10), 1.0);
        }
        assert_eq!(clock(3723000), "1:02:03");
    }
}
