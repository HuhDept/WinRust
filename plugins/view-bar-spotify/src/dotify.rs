//! У Dotify Beta есть собственная командная строка (--shuffle, --repeat, --seek, --show): то, чего не умеет его медиа-контрол.
use crate::media::{Repeat, Snap};
use std::{os::windows::process::CommandExt, path::PathBuf, process::{Command, Stdio}};
use windows::{Win32::{Foundation::*, System::Threading::*}, core::*};

const NO_WINDOW: u32 = 0x0800_0000; // CREATE_NO_WINDOW

fn exe(process: &str) -> Option<PathBuf> {
    for pid in crate::volume::pids(process) {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(h);
            if ok && len > 0 { return Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]))) }
        }
    }
    None
}

/// Отправляет команду запущенному Dotify Beta без окна и без ожидания ответа.
pub fn run(process: &str, args: &[&str]) -> bool {
    let Some(exe) = exe(process) else { return false };
    Command::new(exe).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(NO_WINDOW).spawn().is_ok()
}

/// Чего не сообщает медиа-контрол Dotify: режим перемешивания (0 — выкл, 1 — обычный, 2 — умный) и режим повтора.
#[derive(Default)]
pub struct Dotify { shuffle: u8, repeat: Repeat }

impl Dotify {
    /// Перемешивание: выкл → обычный → умный → выкл.
    pub fn cycle_shuffle(&mut self, snap: &mut Snap) {
        if let Some(p) = snap.process() { run(&p, &["--shuffle"]); }
        self.shuffle = (self.shuffle + 1) % 3;
        snap.shuffle = self.on();
    }

    /// Повтор: выкл → всё → одна песня → выкл.
    pub fn cycle_repeat(&mut self, snap: &mut Snap) {
        if let Some(p) = snap.process() { run(&p, &["--repeat"]); }
        self.repeat = match self.repeat { Repeat::Off => Repeat::All, Repeat::All => Repeat::One, Repeat::One => Repeat::Off };
        snap.repeat = self.repeat_mode();
    }

    /// `--seek` у Dotify принимает целые секунды: прыжок округляется, а полоса сразу показывает новое место.
    pub fn seek(&mut self, snap: &mut Snap, part: f64, at: i64, seek: &mut i64) {
        if snap.end <= 0 { return }
        let to = (snap.end as f64 * part.clamp(0.0, 1.0)) as i64;
        let delta = ((to as f64 - snap.position_now(at) as f64) / 10_000_000.0).round() as i64;
        if delta != 0 && let Some(p) = snap.process() { run(&p, &["--seek", &delta.to_string()]); }
        snap.seek_to(to, at);
        *seek = at;
    }

    pub fn on(&self) -> bool { self.shuffle != 0 }
    pub fn repeat_mode(&self) -> Repeat { self.repeat }
}
