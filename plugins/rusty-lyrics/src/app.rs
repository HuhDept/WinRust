//! What is shown when: looks at the song and the settings, and tells the text on each bar.
use crate::anim::ms;
use crate::bar::{self, Area};
use crate::lyrics;
use crate::player::{SONG, Song};
use crate::settings::{Click, Monitors, Settings};
use crate::strip::ROLL;
use crate::view::View;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, PostQuitMessage, SetTimer};
use winrust_common::frames;

pub const TICK: usize = 1; // timers
pub const FRAME: usize = 2;
pub const WATCH: usize = 3;
pub const TICK_MS: u32 = 100;
pub const WATCH_MS: u32 = 30; // so soon the text notices that View Bar Spotify moves. From then on it looks before every picture

pub struct App {
    views: Vec<View>, // the first one is the main bar's and always there
    set: Settings,
    paused: Option<Instant>,
    followed: Option<Instant>, // when View Bar Spotify last moved
    release: u32, // a button went down on the text: the message when it goes up
    menu: bool, // it is open
    ticks: u32,
    watch_active: bool,
}

impl App {
    pub fn new(set: Settings) -> App {
        App { views: vec![View::new(0)], set, paused: None, followed: None, release: 0, menu: false, ticks: 0, watch_active: false }
    }

    /// The window that gets the timers.
    pub fn hwnd(&self) -> HWND {
        self.views[0].hwnd()
    }

    pub fn tick(&mut self) {
        self.ticks += 1;
        if self.ticks.is_multiple_of(4) && let Some(set) = Settings::read() { self.set = set; }
        if self.ticks.is_multiple_of(2) { self.update(); }
        for v in &mut self.views { v.point(self.set.card && !self.menu, self.set.offset); }
        self.frame();
        if !self.set.show && self.views.iter().all(|v| v.spot().is_none()) {
            match Settings::read() {
                Some(set) if set.show => self.set = set, // switched on again while the text was leaving
                _ => unsafe { PostQuitMessage(0) },
            }
        }
    }

    fn update(&mut self) {
        let others = bar::others().len();
        while self.set.monitors != Monitors::Primary && self.views.len() <= others { self.views.push(View::new(self.views.len())); }
        let text = self.text();
        for (i, v) in self.views.iter_mut().enumerate() {
            let wanted = self.set.show && self.set.monitors.has(i, others);
            let there = wanted && v.update(&self.set, text.as_ref()).is_some();
            if !there && !self.menu { v.leave(&self.set); } // it waits for its menu
        }
        self.sync_watch();
    }

    fn sync_watch(&mut self) {
        // The spot stays set during a strip's exit animation. Any monitor can keep the watch alive.
        let visible = self.views.iter().any(|v| v.spot().is_some());
        sync_watch_timer(self.hwnd(), &mut self.watch_active, visible);
    }

    /// The text goes along with View Bar Spotify. True while that moves.
    fn follow(&mut self) -> bool {
        let mut moved = false;
        for v in &mut self.views { moved |= v.follow(&self.set); }
        if moved { self.followed = Some(Instant::now()); }
        self.followed.is_some_and(|at| at.elapsed() < ms(150))
    }

    pub fn watch(&mut self) {
        // A WM_TIMER already queued before KillTimer can still arrive.
        if self.watch_active && self.follow() { unsafe { frames::next(self.hwnd(), FRAME) }; }
    }

    /// The two lines for the bars. None: there is nothing to show.
    fn text(&mut self) -> Option<[String; 2]> {
        let song = SONG.lock().unwrap();
        let song = song.as_ref().filter(|s| s.here)?;
        if rested(&mut self.paused, song.playing, Instant::now(), self.set.hide) { return None; }
        let found = lyrics::found(&song.state).unwrap_or_else(|| self.views.iter().any(View::stays)); // not known yet: as it is now
        (found || !self.set.hide_no_lyrics).then(|| lyrics::pair(&song.state, soon(song, self.set.offset)))
    }

    /// One picture, and the next one for as long as something moves.
    pub fn frame(&mut self) {
        let mut moves = self.follow();
        for v in &mut self.views { moves |= v.frame(); }
        self.sync_watch();
        if moves { unsafe { frames::next(self.hwnd(), FRAME) }; }
    }

    pub fn press(&mut self, down: u32) {
        self.release = down + 1; // WM_xBUTTONUP follows WM_xBUTTONDOWN
    }

    /// What a left click does, if this ends a click on the text and not one that began beside it.
    pub fn release(&mut self, up: u32) -> Option<Click> {
        (std::mem::take(&mut self.release) == up).then_some(self.set.click)
    }

    /// The menu opens over this text: what is set, the text's place on the screen, and the scale there. None: there is no text
    /// any more, or a menu already.
    pub fn open_menu(&mut self, hwnd: HWND) -> Option<(Settings, Area, i32)> {
        let (place, dpi) = self.views.iter().find(|v| v.hwnd() == hwnd)?.place().filter(|_| !self.menu)?;
        if let Some(set) = Settings::read() { self.set = set; }
        self.menu = true;
        Some((self.set, place, dpi))
    }

    pub fn menu_closed(&mut self) {
        self.menu = false;
        if let Some(set) = Settings::read() { self.set = set; }
        self.update();
    }
}

/// Only a placed strip needs the fast movement timer. A failed start is retried on the next content/frame tick.
fn sync_watch_timer(hwnd: HWND, active: &mut bool, visible: bool) {
    if visible == *active { return; }
    if visible {
        *active = unsafe { SetTimer(hwnd, WATCH, WATCH_MS, None) } != 0;
    } else {
        unsafe { KillTimer(hwnd, WATCH) };
        *active = false;
    }
}

/// Where the song is in a moment: a new line is halfway in when it is sung. The user may want it `offset` ms earlier.
pub fn soon(song: &Song, offset: i64) -> i64 {
    song.pos() + ROLL.as_millis() as i64 / 2 + offset
}

/// True once Spotify has been paused for so many seconds (0: never).
fn rested(paused: &mut Option<Instant>, playing: bool, now: Instant, hide: u64) -> bool {
    if playing {
        *paused = None;
        return false;
    }
    let since = now - *paused.get_or_insert(now);
    hide > 0 && since >= Duration::from_secs(hide)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_timer_sleeps_until_a_strip_is_placed_and_restarts() {
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        use windows_sys::w;

        // Own, invisible message-only window: no real bar, player, settings, or global input.
        struct Window(HWND);
        impl Drop for Window {
            fn drop(&mut self) { unsafe { DestroyWindow(self.0) }; }
        }
        let window = Window(unsafe {
            CreateWindowExW(0, w!("STATIC"), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), null_mut(), null())
        });
        assert!(!window.0.is_null());
        let hwnd = window.0;

        // Count actual Win32 timer messages, not just the requested rate.
        let poll = |duration: Duration| {
            let until = Instant::now() + duration;
            let (mut watch, mut tick) = (0, 0);
            loop {
                let mut msg = MSG::default();
                while unsafe { PeekMessageW(&mut msg, hwnd, WM_TIMER, WM_TIMER, PM_REMOVE) } != 0 {
                    if msg.wParam == WATCH { watch += 1; }
                    if msg.wParam == TICK { tick += 1; }
                }
                if Instant::now() >= until { break; }
                std::thread::sleep(ms(5));
            }
            (watch, tick)
        };
        assert_ne!(unsafe { SetTimer(hwnd, TICK, TICK_MS, None) }, 0);
        let mut active = false;
        sync_watch_timer(hwnd, &mut active, false); // no strip at startup
        let (watch, tick) = poll(ms(350));
        assert_eq!(watch, 0);
        assert!(tick > 0, "content timer must remain alive");

        sync_watch_timer(hwnd, &mut active, true); // first strip, including a secondary-only strip
        assert!(active);
        assert!(poll(ms(350)).0 > 0);
        sync_watch_timer(hwnd, &mut active, true); // still visible, including fading
        assert!(active);
        assert!(poll(ms(350)).0 > 0);

        sync_watch_timer(hwnd, &mut active, false); // last strip finished leaving
        assert!(!active);
        let _ = poll(ms(50)); // KillTimer does not discard already queued messages.
        let (watch, tick) = poll(ms(350));
        assert_eq!(watch, 0);
        assert!(tick > 0);

        sync_watch_timer(hwnd, &mut active, true); // a new strip appears
        assert!(active);
        assert!(poll(ms(350)).0 > 0);
        sync_watch_timer(hwnd, &mut active, false);
    }

    #[test]
    fn text_leaves_after_the_chosen_time_of_pause() {
        let (start, s) = (Instant::now(), Duration::from_secs);
        let mut paused = None;
        assert!(!rested(&mut paused, false, start, 60));
        assert!(!rested(&mut paused, false, start + s(59), 60));
        assert!(rested(&mut paused, false, start + s(60), 60));
        assert!(!rested(&mut paused, true, start + s(61), 60));
        assert!(!rested(&mut paused, false, start + s(62), 60)); // counts from the new pause
        assert!(rested(&mut paused, false, start + s(122), 60));
        assert!(!rested(&mut paused, false, start + s(9999), 0)); // never
        assert!(rested(&mut paused, false, start + s(72), 10)); // another choice counts from the same pause
    }
}
