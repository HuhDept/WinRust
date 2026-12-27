//! Late-bound libVLC 3. No VLC SDK, PATH changes, external player or control server.
//! Only the playback worker owns the libVLC handles. The DLL stays loaded while
//! its function pointers and the video output callbacks are live.
use super::*;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32};

type Ptr = *mut c_void;
macro_rules! api {
    ($(fn $name:ident($($arg:ty),*) -> $ret:ty;)*) => {
        struct Lib { $($name: unsafe extern "C" fn($($arg),*) -> $ret,)* }
        impl Lib {
            unsafe fn load() -> Option<Self> {
                let dll = PathBuf::from(winrust_common::launch::program_files_dir()).join(r"VideoLAN\VLC\libvlc.dll");
                let handle = LoadLibraryExW(w(&dll.to_string_lossy()).as_ptr(), ptr::null_mut(),
                    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
                if handle.is_null() { return None; }
                let api = Self { $($name: std::mem::transmute::<unsafe extern "system" fn() -> isize,
                    unsafe extern "C" fn($($arg),*) -> $ret>(GetProcAddress(handle,
                    concat!("libvlc_", stringify!($name), "\0").as_ptr())?),)* };
                let version = (api.get_version)();
                (!version.is_null() && CStr::from_ptr(version).to_bytes().starts_with(b"3.")).then_some(api)
            }
        }
    };
}

api! {
    fn get_version() -> *const c_char;
    fn new(c_int, *const *const c_char) -> Ptr;
    fn release(Ptr) -> ();
    fn media_new_path(Ptr, *const c_char) -> Ptr;
    fn media_release(Ptr) -> ();
    fn media_parse_with_options(Ptr, c_int, c_int) -> c_int;
    fn media_get_duration(Ptr) -> i64;
    fn media_player_new_from_media(Ptr) -> Ptr;
    fn media_player_release(Ptr) -> ();
    fn media_player_play(Ptr) -> c_int;
    fn media_player_set_pause(Ptr, c_int) -> ();
    fn media_player_stop(Ptr) -> ();
    fn media_player_get_state(Ptr) -> c_int;
    fn media_player_get_time(Ptr) -> i64;
    fn media_player_get_length(Ptr) -> i64;
    fn media_player_set_time(Ptr, i64) -> ();
    fn video_set_callbacks(Ptr, video::Lock, video::Unlock, video::Display, Ptr) -> ();
    fn video_set_format_callbacks(Ptr, video::Setup, Option<unsafe extern "C" fn(Ptr)>) -> ();
    fn audio_set_volume(Ptr, c_int) -> c_int;
    fn audio_set_mute(Ptr, c_int) -> ();
}

// One engine per browser process. Only per-file objects are torn down
// between selections. Loading libVLC still happens lazily on the worker.
struct Engine {
    lib: &'static Lib,
    instance: Ptr,
}

impl Engine {
    unsafe fn new() -> Option<Self> {
        static API: OnceLock<Option<Lib>> = OnceLock::new();
        let lib = API.get_or_init(|| Lib::load()).as_ref()?;
        // MMDevice can flush the first second of audio on Windows after a
        // timing discontinuity. Select DirectSound before creating any player.
        let args = [c"--ignore-config", c"--no-video-title-show", c"--no-osd", c"--no-sub-autodetect-file",
            c"--aout=directsound", c"--no-metadata-network-access", c"--no-lua", c"--quiet", c"--no-video-deco"].map(|v| v.as_ptr());
        let instance = (lib.new)(args.len() as i32, args.as_ptr());
        if instance.is_null() { return None; }
        Some(Self { lib, instance })
    }
}
impl Drop for Engine {
    fn drop(&mut self) { unsafe { (self.lib.release)(self.instance); } }
}

struct Player<'a> {
    lib: &'a Lib,
    media: Ptr,
    player: Ptr,
    view: Arc<View>,
    start: i64,
    playing: bool,
    playing_since: Option<std::time::Instant>,
    level: i32,
    muted: bool,
    lead_in: Option<audio_start::LeadIn>,
}

impl Drop for Player<'_> {
    fn drop(&mut self) {
        unsafe {
            if !self.player.is_null() {
                (self.lib.media_player_stop)(self.player);
                (self.lib.media_player_release)(self.player);
            }
            if !self.media.is_null() { (self.lib.media_release)(self.media); }
        }
    }
}

impl<'a> Player<'a> {
    unsafe fn open(engine: &'a Engine, path: &Path, view: Arc<View>, level: i32, muted: bool) -> Option<Self> {
        let path = CString::new(path.to_str()?).ok()?;
        let lib = engine.lib;
        let mut p = Self { lib, media: ptr::null_mut(), player: ptr::null_mut(), view,
            start: 0, playing: false, playing_since: None, level, muted, lead_in: None };
        p.media = (lib.media_new_path)(engine.instance, path.as_ptr());
        if p.media.is_null() { return None; }
        p.player = (lib.media_player_new_from_media)(p.media);
        if p.player.is_null() { return None; }
        let sink = std::ptr::from_ref(&p.view.video).cast_mut().cast();
        (lib.video_set_callbacks)(p.player, video::lock, video::unlock, video::display, sink);
        (lib.video_set_format_callbacks)(p.player, video::setup, None);
        // Local metadata only. Opening a preview must never start playback.
        (lib.media_parse_with_options)(p.media, 0, 2500);
        Some(p)
    }

    unsafe fn volume(&self) {
        (self.lib.audio_set_volume)(self.player, self.level);
        (self.lib.audio_set_mute)(self.player, i32::from(self.muted));
    }

    unsafe fn command(&mut self, cmd: Cmd) {
        let lib = self.lib;
        let p = self.player;
        match cmd {
            Cmd::Toggle => {
                let state = (lib.media_player_get_state)(p);
                if self.playing {
                    (lib.media_player_set_pause)(p, 1);
                    self.playing = false;
                } else {
                    if state == 6 || state == 7 { (lib.media_player_stop)(p); }
                    let stale = || self.view.seq != SEQ.load(Ordering::Relaxed);
                    if stale() { return; }
                    self.view.set_phase(Phase::Opening);
                    if !self.muted && self.level > 0 {
                        self.lead_in = audio_start::prime(stale);
                    }
                    if stale() { self.lead_in.take(); return; }
                    self.volume();
                    if (lib.media_player_play)(p) != 0 {
                        self.lead_in.take();
                        self.view.set_phase(Phase::Error);
                        return;
                    }
                    self.playing = true;
                    self.playing_since = Some(std::time::Instant::now());
                }
            }
            Cmd::Seek(ms) => {
                if matches!((lib.media_player_get_state)(p), 3 | 4) {
                    (lib.media_player_set_time)(p, ms);
                    self.start = 0;
                } else { self.start = ms; }
            }
            Cmd::Volume(level, muted) => {
                self.level = level;
                self.muted = muted;
                self.volume();
            }
            _ => {}
        }
    }

    unsafe fn tick(&mut self) {
        let p = self.player;
        let state = (self.lib.media_player_get_state)(p);
        let len = (self.lib.media_player_get_length)(p).max((self.lib.media_get_duration)(self.media)).max(0);
        if state == 3 && self.playing_since.take().is_some() {
            self.volume();
            if self.start > 0 { (self.lib.media_player_set_time)(p, self.start); self.start = 0; }
        }
        let mut pos = (self.lib.media_player_get_time)(p).max(0);
        let phase = match state {
            7 => { self.playing = false; Phase::Error }
            6 if self.playing_since.is_none() => { self.playing = false; pos = len; Phase::Ended }
            1 | 2 if self.playing => Phase::Opening,
            _ if self.playing => Phase::Playing,
            _ => Phase::Paused,
        };
        if self.lead_in.as_ref().is_some_and(|lead| lead.finished(pos, self.playing)) { self.lead_in.take(); }
        if self.start > 0 { pos = self.start; }
        self.view.status.lock().unwrap_or_else(|e| e.into_inner()).clone_from(&Status { pos, len, phase });
    }
}

static TX: OnceLock<mpsc::Sender<Cmd>> = OnceLock::new();

pub(super) fn shutdown() {
    if let Some(tx) = TX.get() { let _ = tx.send(Cmd::Shutdown); }
}

pub(super) fn send(cmd: Cmd) {
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Cmd>();
        std::thread::spawn(move || {
            use std::{sync::mpsc::RecvTimeoutError, time::Duration};
            use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
            let engine = unsafe { Engine::new() };
            let mut active: Option<Player<'_>> = None;
            loop {
                let timeout = if active.as_ref().is_some_and(|p| p.playing) { 70 } else { 350 };
                let next = if active.is_none() { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) }
                    else { rx.recv_timeout(Duration::from_millis(timeout)) };
                match next {
                    Ok(Cmd::Open(path, view, level, muted)) => {
                        drop(active.take());
                        if view.seq != SEQ.load(Ordering::Relaxed) { continue; }
                        active = engine.as_ref().and_then(|e| unsafe { Player::open(e, &path, view.clone(), level, muted) });
                        if active.is_none() { view.set_phase(Phase::Missing); }
                    }
                    Ok(Cmd::Close) => { active.take(); }
                    Ok(Cmd::Shutdown) => break,
                    Ok(cmd) => if let Some(p) = active.as_mut() { unsafe { p.command(cmd); } },
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {}
                }
                if let Some(p) = active.as_mut() { unsafe { p.tick(); } }
            }
            drop(active);
            drop(engine);
            if com { unsafe { CoUninitialize(); } }
        });
        tx
    });
    let _ = tx.send(cmd);
}
