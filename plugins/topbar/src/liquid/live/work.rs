//! The thread of the live glass.

use super::super::bake::{backdrop_into, one_to_one};
use super::super::capture::{SERIAL, cut, grab, trace};
use super::super::gpu::{Job, ask};
use super::super::lens::{calm_by, calming};
use super::feed::{Feed, Seen, touches};
use super::*;
use std::time::Instant;

const EVERY: Duration = Duration::from_millis(16);  // at most this often
const LONG: Duration = Duration::from_millis(32);   // and this often once something moves on and on, a video say
const PAINTS: u64 = 32;                             // ms between two paints a surface is asked for
static RUNS: AtomicBool = AtomicBool::new(false);
static ON: AtomicBool = AtomicBool::new(false);
static USED: AtomicU64 = AtomicU64::new(0); // when glass was painted last, ms

/// How long something has been moving behind the glass without a rest.
#[derive(Default)]
pub(super) struct Pace(Option<(Instant, Instant)>);

impl Pace {
    /// How long to wait between two looks. `moved`: this one made new glass.
    pub(super) fn every(&mut self, moved: bool, now: Instant) -> Duration {
        let run = self.0.filter(|(_, last)| now.duration_since(*last) < Duration::from_millis(300));
        self.0 = if moved { Some((run.map_or(now, |r| r.0), now)) } else { run };
        if self.0.is_some_and(|(from, last)| last.duration_since(from) > Duration::from_millis(1500)) { LONG } else { EVERY }
    }
}

/// How long to wait before live glass comes back after its `n`th loss in a row: a program that takes the screen again and
/// again (at the sign-in many start) would switch every surface between the two kinds of glass, and they would flash.
pub(super) fn rest(n: u32) -> Duration {
    Duration::from_secs([1, 2, 5, 15, 30][n.min(4) as usize])
}

/// The feed runs: the glass follows what is behind it.
pub(crate) fn on() -> bool {
    ON.load(Relaxed)
}

/// Whether the user and the moment allow it.
fn wanted() -> bool {
    crate::opt(crate::Opt::NoLiveGlass) == 0
        && !crate::FULLSCREEN.load(Relaxed)
        && winrust_common::motion::enabled()
        && winrust_common::style::glass_cfg().liquid
        && super::super::ready()
}

/// Glass is painted: starts the thread. False: there is no live glass.
pub(super) fn wake() -> bool {
    if cfg!(test) || PICTURE.get().is_some() || crate::opt(crate::Opt::NoLiveGlass) != 0 {
        return on() && cfg!(test);
    }
    USED.store(unsafe { crate::now_ms() }, Relaxed);
    if !RUNS.swap(true, Relaxed) && !crate::shared::spawn(|| unsafe { run() }) {
        RUNS.store(false, Relaxed);
        return false;
    }
    true
}

/// The glass goes, or another style comes.
pub(in crate::liquid) fn stop() {
    USED.store(0, Relaxed);
    end();
    book().clear();
}

/// The old way again: our windows are in every copy of the screen, the surfaces look behind themselves on their own.
fn end() {
    if ON.swap(false, Relaxed) { note("live off"); }
    veil::set(false, &[]);
}

unsafe fn run() {
    let mut feed: Option<Feed> = None;
    let (mut room, mut held, mut missed, mut pace) = (Vec::new(), false, 0u32, Pace::default());
    let (mut losses, mut since, mut dropped) = (0u32, Instant::now(), 0u32);
    while USED.load(Relaxed) != 0 {
        if !wanted() {
            if feed.take().is_some() || on() { end(); }
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        if veil::still() {
            // the picture on screen stays: nothing of it is looked at
            if veiled() { veil::set(false, &[]); }
            held = true;
            std::thread::sleep(Duration::from_millis(30));
            continue;
        }
        let Some(f) = &mut feed else {
            feed = Feed::open(monitor());
            if feed.is_none() {
                missed += 1;
                if missed > 1 && on() {
                    losses = if since.elapsed() > Duration::from_secs(60) { 0 } else { losses + 1 };
                    end();
                }
                std::thread::sleep(if missed > 1 { rest(losses) } else { Duration::from_millis(60) });
            }
            continue;
        };
        if held || !veiled() || !on() {
            // from here on nothing of ours is in the picture; every surface looks behind itself once
            veil::set(true, &ids());
            windows_sys::Win32::Graphics::Dwm::DwmFlush();
            windows_sys::Win32::Graphics::Dwm::DwmFlush();
            for (_, s) in surfaces() { lock(&s).due = true; }
            if !ON.swap(true, Relaxed) {
                note("live on");
                since = Instant::now();
            }
            (held, missed) = (false, 0);
        }
        let t0 = Instant::now();
        let seen = f.next(100);
        if matches!(seen, Seen::Lost) {
            feed = None;
            dropped += 1;
            if dropped.is_power_of_two() { note(&format!("feed lost, {dropped} times")); }
            std::thread::sleep(EVERY);
            continue;
        }
        let every = pace.every(look(f, seen, &mut room), t0);
        std::thread::sleep(every.saturating_sub(t0.elapsed()));
    }
    end();
    RUNS.store(false, Relaxed);
}

fn lock(s: &Mutex<Surf>) -> MutexGuard<'_, Surf> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

fn surfaces() -> Vec<(isize, Arc<Mutex<Surf>>)> {
    book().clone()
}

fn ids() -> Vec<isize> {
    book().iter().map(|s| s.0).collect()
}

/// A spot on the main bar's monitor.
fn monitor() -> Area {
    let m = crate::barmon::rect();
    Area { left: m[0], top: m[1], right: m[2], bottom: m[3] }
}

/// Makes the glass anew that `seen` touches, and what is due. Whether there was any.
unsafe fn look(f: &mut Feed, seen: Seen, room: &mut Vec<u32>) -> bool {
    let all = surfaces();
    f.forget(|id| all.iter().any(|s| s.0 == id));
    let (mut todo, mut moved) = (Vec::new(), false);
    let news = if let Seen::New(tex, areas) = &seen { Some((tex, areas)) } else { None };
    for (id, s) in all {
        let (want, due) = { let s = lock(&s); (s.want, s.due) };
        let Some(at) = f.part(want).filter(|_| IsWindowVisible(id as HWND) != 0) else { continue };
        // a picture of the feed is as good as a copy: it is all of the screen
        let copied = news.is_some_and(|(tex, areas)| (due || touches(areas, at)) && f.copy(id, tex, at));
        if copied || due { todo.push((id, s, want, at, copied)); }
    }
    if news.is_some() {
        f.flush();
        f.done();
    }
    for (id, s, want, at, copied) in todo {
        let mut px = std::mem::take(&mut lock(&s).cap);
        let new = if copied { f.read(id, &mut px) } else {
            let now = grab(at);
            let new = now != px;
            px = now;
            Some(new)
        };
        let mut g = lock(&s);
        // taken while a screenshot had our own glass back in the picture, or for another place
        if veil::still() || !veiled() || g.want != want { continue; }
        g.due = false;
        match new {
            Some(true) => g.serial = SERIAL.fetch_add(1, Relaxed),
            Some(false) => {}
            None => { g.due = true; continue; }
        }
        (g.cap, g.cap_at) = (px, at);
        let have = g.glass.as_ref().is_some_and(|x| x.serial == g.serial);
        drop(g);
        moved |= !have;
        if have || make(id, &s) { hand(id as HWND, &s, room); }
    }
    moved
}

/// Has the GPU make the glass of `s` from its copy.
unsafe fn make(id: isize, s: &Mutex<Surf>) -> bool {
    let t0 = Instant::now();
    let (key, serial, m, size, job, mut baked) = {
        let mut s = lock(s);
        let k = s.key;
        let m = (s.scene.right - s.scene.left - k.w) / 2;
        let size = (k.w + 2 * m, k.h + 2 * m);
        crate::SCALE.set(s.scale);
        let (mut bg, baked) = std::mem::take(&mut s.room);
        backdrop_into(s.cap_at, &s.cap, s.scene, size, 1, &mut bg);
        (k, s.serial, m, size, Job::of(id, &k, m, bg, size, 1, true), baked)
    };
    let mat = job.mat;
    let Some(px) = ask(job).filter(|px| px.len() == (size.0 * size.1 * 4) as usize) else { return false };
    baked.resize((key.w * key.h) as usize, 0);
    one_to_one(&px, size.0, key.w, m, &mut baked);
    let mut s = lock(s);
    if s.key != key { return false; }
    let map = s.calm.get_or_insert_with(|| calming(key.w, key.h, key.radius, mat, key.light));
    calm_by(map, &mut baked, key.light);
    let spans = cut(&mut baked, key.w, key.h, key.radius);
    let old = s.glass.replace(Glass { serial, px: baked, spans });
    s.room = (px, old.map_or(Vec::new(), |g| g.px));
    trace("live", t0, key.w, key.h);
    true
}

/// The new glass of `s` goes to the screen.
unsafe fn hand(hwnd: HWND, s: &Mutex<Surf>, room: &mut Vec<u32>) {
    let mut s = lock(s);
    if s.glass.as_ref().is_none_or(|g| g.serial == s.seen) || veil::still() { return; }
    let now = crate::now_ms();
    match s.shown {
        Shown::Away => {}
        Shown::Here => if s.show(hwnd, room) {} else if now - s.asked >= PAINTS {
            s.asked = now;
            PostMessageW(s.pacer as HWND, super::super::fade::WM_LAYER, hwnd as usize, 0);
        } else { s.due = true },
        Shown::Itself => if now - s.asked >= PAINTS {
            s.asked = now;
            InvalidateRect(hwnd, std::ptr::null(), 0);
        } else { s.due = true },
    }
}
