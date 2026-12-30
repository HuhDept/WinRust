//! Runs the genie: a window over the screen that shows an app window's picture on its way into the dock or out of it.

use super::*;
use super::funnel::Genie;

const LATEST: f32 = 0.35; // seconds the picture waits at most for a window that does not come up

/// The picture of an app window as it was last seen.
#[derive(Clone)]
pub(crate) struct Shot { pub(crate) px: std::rc::Rc<Vec<u32>>, pub(crate) w: i32, pub(crate) h: i32, pub(crate) at: [i32; 4], pub(crate) round: bool }

struct Flight {
    win: isize,
    pic: Picture,
    shot: Shot,
    icon: Area,
    genie: Genie,
    land: Option<Box<dyn FnOnce()>>, // brings the real window up, under the picture
    waited: f32,
    drawn: [usize; 2], // the rows of the last frame
    way: Way,
}

thread_local! {
    static FLIGHT: RefCell<Option<Flight>> = const { RefCell::new(None) };
    static ENDED: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

/// Whether a genie may run now.
pub(crate) fn free() -> bool { moves() }

/// The windows whose flight is over since the last call.
pub(crate) fn ended() -> Vec<isize> { ENDED.take() }

/// The window on its way now.
pub(crate) fn flying() -> Option<isize> { FLIGHT.with_borrow(|f| f.as_ref().map(|f| f.win)) }

/// The window on its way down now.
pub(crate) fn leaving() -> Option<isize> { FLIGHT.with_borrow(|f| f.as_ref().filter(|f| f.genie.away).map(|f| f.win)) }

fn finish(f: Option<Flight>) {
    let Some(mut f) = f else { return };
    let land = f.land.take();
    ENDED.with_borrow_mut(|e| e.push(f.win));
    if let Some(land) = land { land(); }
    drop(f); // its window goes after the real one is there
}

/// Whatever is on its way arrives now.
pub(crate) fn settle() { finish(FLIGHT.take()); }

unsafe fn begin(win: isize, shot: Shot, icon: Area, genie: Genie, land: Option<Box<dyn FnOnce()>>) -> bool {
    settle();
    let [l, t, r, b] = shot.at;
    let air = 26;
    let room = [l.min(icon[0] as i32) - air, t - air, r.max(icon[2] as i32) + air, b.max(icon[3] as i32) + air];
    let Some(dib) = Dib::new(room) else { return false };
    let over = window();
    if over.is_null() { return false; }
    aside(over, true);
    let mut pic = Picture::default();
    pic.set(&shot.px, shot.w, shot.h, true);
    let way = Way { over, dib, last: Instant::now(), ending: false };
    let mut f = Flight { win, pic, shot, icon, genie, land, waited: 0.0, drawn: [0, 0], way };
    draw(&mut f, 0.0);
    SetTimer(over, GENIE, 10, None);
    FLIGHT.set(Some(f));
    true
}

/// The app window `win`, seen as `shot`, goes into `icon`. Its picture is over it when this returns.
pub(crate) unsafe fn away(win: isize, shot: Shot, icon: Area) -> bool {
    let turned = FLIGHT.with_borrow_mut(|f| {
        let Some(f) = f.as_mut().filter(|f| f.win == win) else { return false };
        (f.genie.away, f.land) = (true, None);
        true
    });
    turned || begin(win, shot, icon, Genie::HERE, None)
}

/// It comes back out of `icon`; `land` brings the real window up once the picture is about there.
pub(crate) unsafe fn back(win: isize, shot: Shot, icon: Area, land: Box<dyn FnOnce()>) {
    let mut land = Some(land);
    FLIGHT.with_borrow_mut(|f| if let Some(f) = f.as_mut().filter(|f| f.win == win) {
        (f.genie.away, f.land, f.waited) = (false, land.take(), 0.0);
    });
    if let Some(l) = land {
        // the boxed work must run also when there is no picture
        let cell = std::rc::Rc::new(std::cell::Cell::new(Some(l)));
        let own = cell.clone();
        if !begin(win, shot, icon, Genie::GONE, Some(Box::new(move || if let Some(l) = own.take() { l() }))) && let Some(l) = cell.take() { l(); }
    }
}

pub(super) unsafe fn tick() {
    let mut land = None;
    let over = FLIGHT.with_borrow_mut(|f| {
        let Some(f) = f.as_mut() else { return false };
        let now = Instant::now();
        let dt = now.duration_since(std::mem::replace(&mut f.way.last, now)).as_secs_f32().min(0.05);
        draw(f, dt);
        if !f.genie.away && f.genie.p.0 < 0.05 { land = f.land.take(); }
        if !f.genie.over() { return !moves(); }
        if f.genie.away { return true; }
        // at rest over the place of the window: until that one is there
        f.waited += dt;
        f.waited > LATEST || f.land.is_none() && land.is_none() && f.waited > 0.03 && IsIconic(f.win as HWND) == 0
    });
    if let Some(land) = land { land(); }
    if over { settle(); }
}

unsafe fn draw(f: &mut Flight, dt: f32) {
    let _t = Span::new("genie");
    f.genie.step(dt);
    let shape = f.genie.shape(f.shot.at.map(|v| v as f32), f.icon);
    let (w, h) = f.way.dib.size();
    let (w, h) = (w as usize, h as usize);
    let at = (f.way.dib.room[0] as f32, f.way.dib.room[1] as f32);
    let row = |y: f32| (y - at.1).clamp(0.0, h as f32) as usize;
    let rows = [row(shape.top.floor()), row(shape.bottom.ceil() + 1.0)];
    let px = f.way.dib.px();
    px[f.drawn[0] * w..f.drawn[1] * w].fill(0); // only what the last frame drew
    let dirty = [rows[0].min(f.drawn[0]), rows[1].max(f.drawn[1])];
    f.drawn = rows;
    let corner = if f.shot.round { 8.0 * crate::SCALE.get() } else { 0.0 };
    warp(&f.pic, &shape, corner, f.genie.alpha(), Target { px, w, at });
    if IsWindowVisible(f.way.over) == 0 {
        f.way.dib.show(f.way.over);
        SetWindowPos(f.way.over, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    } else {
        f.way.dib.show_rows(f.way.over, dirty);
    }
    winrust_common::frames::next(f.way.over, GENIE);
}
