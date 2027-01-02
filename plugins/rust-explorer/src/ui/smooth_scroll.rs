//! Frame-paced scrolling. Columns and report rows use native units, grids move freely.
#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use std::{sync::OnceLock, time::Instant};

const FILE: &str = "smooth-scroll";
const MK_SHIFT: u32 = 0x0004;
const MK_CONTROL: u32 = 0x0008;

/// High timer id on the list HWND so it never collides with SysListView32's internal low timer ids.
pub(crate) const SMOOTH_TIMER: usize = 0x534D;

static ON: AtomicBool = AtomicBool::new(false);
static INIT: OnceLock<()> = OnceLock::new();

thread_local! {
    static SCROLLS: RefCell<HashMap<isize, Motion>> = RefCell::new(HashMap::new());
}

fn dir() -> PathBuf { PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join("rust-explorer") }

/// Reads the persisted smooth-scrolling flag from `dir` (default false when absent).
pub(crate) fn load_in(dir: &Path) -> bool { dir.join(FILE).exists() }

/// Persists the smooth-scrolling flag inside `dir`.
pub(crate) fn set_in(dir: &Path, on: bool) {
    let p = dir.join(FILE);
    if on {
        let _ = fs::create_dir_all(dir);
        let _ = fs::write(p, "1");
    } else {
        let _ = fs::remove_file(p);
    }
}

fn ensure_loaded() { INIT.get_or_init(|| { ON.store(load_in(&dir()), Relaxed); }); }

/// Smooth wheel scrolling is switched on.
pub(crate) fn on() -> bool {
    ensure_loaded();
    ON.load(Relaxed)
}

/// Flips smooth scrolling, persists it, and stops any in-flight scroll animation when turned off.
pub(crate) fn toggle() {
    ensure_loaded();
    let next = !ON.fetch_xor(true, Relaxed);
    set_in(&dir(), next);
    if !next { cancel_all(); }
}

pub(crate) fn label() -> &'static str {
    tr!("rust_explorer.smooth_scrolling")
}

// Keep exact coordinates even in virtual folders beyond f32's integer range.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Layout {
    view:u32,
    pitch:i64,
    end:i64,
    page:i64,
    stride:i64,
}

impl Layout {
    fn discrete(self) -> bool { matches!(self.view,LV_VIEW_LIST | LV_VIEW_DETAILS) }
    fn horizontal(self) -> bool { self.view==LV_VIEW_LIST }
    fn unit(self) -> i64 { if self.discrete() {self.pitch} else {1} }

    fn destination(self, from:i64, steps:i64) -> i64 {
        let unit=self.unit();
        let base=if steps<0 { (from+unit-1)/unit } else { from/unit };
        ((base+steps)*unit).clamp(0,self.end)
    }

    fn step(self, lines:u32) -> i64 {
        if lines==u32::MAX {return self.page;}
        // A List column is already wide. Never turn three Windows text lines
        // into three columns, or into three extra-large photo rows.
        let lines=if self.horizontal() {1} else {i64::from(lines.min(20))};
        (lines*self.stride).min(self.page)
    }
}

const TRAVEL_SECONDS: f64 = 0.130;

#[derive(Clone,Copy,Debug)]
struct Motion {
    layout:Layout,
    start:i64,
    tangent:f64,
    speed:f64,
    pos:i64,
    target:i64,
    native:i64,
    began:Instant,
    remainder:i32,
}

impl Motion {
    fn new(layout:Layout, pos:i64, now:Instant) -> Self {
        Self {layout,start:pos,tangent:0.,speed:0.,pos,target:pos,native:pos,began:now,remainder:0}
    }

    fn advance(&mut self, delta:i32, lines:u32, now:Instant) {
        let (ticks,rest)=crate::navigate::wheel_steps(self.remainder,-delta);
        self.remainder=rest;
        if ticks==0 {return;}
        let steps=i64::from(ticks)*self.layout.step(lines);
        let base=if (self.target-self.pos)*steps<0 {self.pos} else {self.target};
        let goal=self.layout.destination(base,steps);
        if goal!=self.target {
            // Carry the last visible velocity through a burst. Limit the
            // Hermite tangent to keep the curve monotone, even at either end.
            let distance=(goal-self.pos) as f64;
            self.tangent=if distance*self.speed>0. {
                distance.signum()*self.speed.abs().min(3.*distance.abs())
            } else { 0. };
            self.start=self.pos;
            self.began=now;
            self.target=goal;
        }
    }

    fn sample(&mut self, now:Instant) {
        // Only smooth the short path to the system wheel target. No extra
        // acceleration or momentum when a second notch arrives.
        let t=(now.saturating_duration_since(self.began).as_secs_f64()/TRAVEL_SECONDS).min(1.);
        let remaining=if self.layout.view==LV_VIEW_DETAILS {
            let d=(self.target-self.start) as f64;
            let u=1.-t;
            self.speed=u*(6.*t*d+(1.-3.*t)*self.tangent);
            if d==0. {0.} else {u*u*(1.+2.*t-t*self.tangent/d)}
        } else { (1.-t).powi(2) };
        self.pos=self.target-((self.target-self.start) as f64*remaining).round() as i64;
        let unit=self.layout.unit();
        self.native=((self.pos+unit/2)/unit)*unit;
    }
}

unsafe fn metrics(h:HWND) -> Option<(Layout,i64)> {
    use winrust_common::style::atmos::scroll::Range;
    let view=SendMessageW(h,LVM_GETVIEW,0,0) as u32;
    let horizontal=view==LV_VIEW_LIST;
    let range=Range::from_bar(h,if horizontal {SB_HORZ} else {SB_VERT})?;
    let pitch=match view {
        LV_VIEW_DETAILS => {
            let mut r=RECT {left:LVIR_BOUNDS as i32,..RECT::default()};
            let row=SendMessageW(h,LVM_GETTOPINDEX,0,0);
            if SendMessageW(h,LVM_GETITEMRECT,row as usize,&mut r as *mut _ as isize)==0 {return None;}
            r.bottom-r.top
        }
        LV_VIEW_LIST => SendMessageW(h,LVM_GETITEMSPACING,1,0) as u16 as i32,
        LV_VIEW_ICON | LV_VIEW_SMALLICON => 1,
        _=>return None,
    };
    if pitch<=0 {return None;}
    let mut cr=RECT::default();
    GetClientRect(h,&mut cr);
    let extent=if horizontal {cr.right} else {cr.bottom};
    let page=if view==LV_VIEW_DETAILS { SendMessageW(h,LVM_GETCOUNTPERPAGE,0,0) as i64 }
        else { i64::from(extent/pitch) }.max(1);
    let stride=if matches!(view,LV_VIEW_ICON | LV_VIEW_SMALLICON) {
        i64::from(sc(compact::cur().details_row_h).max(1))
    } else {1};
    let mut layout=Layout {view,pitch:i64::from(pitch),end:0,page,stride};
    let pos=range.pixels(layout.unit() as i32);
    layout.end=pos+i64::from(range.last()-range.position())*layout.unit();
    Some((layout,pos))
}

pub(crate) unsafe fn cancel(h:HWND) {
    if h.is_null() {return;}
    if let Some(s)=SCROLLS.with_borrow_mut(|m|m.remove(&(h as isize))) {
        KillTimer(h,SMOOTH_TIMER);
        if s.pos!=s.native { capsule::invalidate_thumb(h); InvalidateRect(h,ptr::null(),0); }
    }
}

pub(crate) fn cancel_all() {
    let list:Vec<_>=SCROLLS.with_borrow(|m|m.keys().copied().collect());
    for id in list {unsafe {cancel(id as HWND);}}
}

// The native control stays at the nearest selectable row. Only the fractional
// part is painted by the viewport, so keyboard and mouse hit tests stay local.
pub(super) fn preview(h:HWND,view:u32) -> Option<(i64,i32)> {
    SCROLLS.with_borrow(|m| {
        let s=m.get(&(h as isize))?;
        (s.layout.view==view && (s.pos!=s.native || (view==LV_VIEW_DETAILS && s.pos!=s.target))).then_some((s.pos,(s.pos-s.native) as i32))
    })
}

pub(super) fn thumb(h:HWND, travel:i32) -> Option<i32> {
    SCROLLS.with_borrow(|m| {
        let s=m.get(&(h as isize))?;
        if !s.layout.discrete() || s.layout.end<=0 {return None;}
        Some((s.pos as f64/s.layout.end as f64*f64::from(travel)).round() as i32)
    })
}

pub(crate) unsafe fn on_wheel(h:HWND,wp:WPARAM) -> bool {
    if !on() || desk() {return false;}
    if wp as u32 & (MK_CONTROL|MK_SHIFT)!=0 {cancel(h);return false;}
    let delta=(wp>>16) as i16 as i32;
    if delta==0 {return false;}
    let mut raw_lines=3u32;
    SystemParametersInfoW(SPI_GETWHEELSCROLLLINES,0,&mut raw_lines as *mut _ as *mut _,0);
    if raw_lines==0 {cancel(h);return false;}
    let Some((layout,pos))=metrics(h) else {cancel(h);return false;};
    let now=Instant::now();
    let schedule=SCROLLS.with_borrow_mut(|m| {
        let s=m.entry(h as isize).or_insert_with(||Motion::new(layout,pos,now));
        if s.layout!=layout || s.native!=pos { *s=Motion::new(layout,pos,now); }
        let idle=s.target==s.pos;
        s.advance(delta,raw_lines,now);
        idle && s.target!=s.pos
    });
    if schedule {winrust_common::frames::next(h,SMOOTH_TIMER);}
    true
}

pub(crate) unsafe fn on_timer(h:HWND) {
    let frame=SCROLLS.with_borrow_mut(|m| {
        let s=m.get_mut(&(h as isize))?;
        let old=*s;
        s.sample(Instant::now());
        let next=*s;
        if s.pos==s.target && s.remainder==0 {m.remove(&(h as isize));}
        Some((old,next))
    });
    let Some((old,s))=frame else {return;};
    // Let the compositor wait for the next refresh while we paint this frame.
    if s.pos!=s.target {winrust_common::frames::next(h,SMOOTH_TIMER);}
    if old.pos!=s.pos {
        let delta=(s.native-old.native) as i32;
        // ComCtl32 otherwise shifts the previous frame before painting just
        // the exposed strip. That frame may contain fractional rows or icons.
        if delta!=0 { capsule::commit_wheel(h,s.layout.horizontal(),delta); }
        if s.layout.discrete() {capsule::invalidate_thumb(h);}
        let mut area=RECT::default();
        GetClientRect(h,&mut area);
        if s.layout.view==LV_VIEW_DETAILS {
            let header=SendMessageW(h,LVM_GETHEADER,0,0) as HWND;
            let mut r=RECT::default();
            if !header.is_null() && IsWindowVisible(header)!=0 && GetClientRect(header,&mut r)!=0 {
                area.top=r.bottom;
            }
        }
        RedrawWindow(h,&area,ptr::null_mut(),
            RDW_INVALIDATE | RDW_NOERASE | RDW_NOCHILDREN | RDW_UPDATENOW);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn layout(view:u32,pitch:i64) -> Layout {let discrete=matches!(view,LV_VIEW_DETAILS|LV_VIEW_LIST);
        Layout {view,pitch,end:500*pitch,page:if discrete {9} else {697},stride:if discrete {1} else {60}}}

    #[test]
    fn smooth_monotonic_motion_at_any_refresh_rate() {
        for (view,pitch) in [(LV_VIEW_DETAILS,61),(LV_VIEW_LIST,348),(LV_VIEW_ICON,146),(LV_VIEW_SMALLICON,48)] {
            for hz in [60,120,165,240,480] {
                let t=Instant::now();
                let mut m=Motion::new(layout(view,pitch),0,t);
                m.advance(-120,3,t);
                let goal=match view {LV_VIEW_DETAILS=>183,LV_VIEW_LIST=>348,_=>180};
                assert_eq!(m.target,goal);
                let mut frames=0;
                for i in 1..=hz/4 {
                    let before=m.pos;
                    m.sample(t+Duration::from_secs_f64(i as f64/hz as f64));
                    assert!((before..=goal).contains(&m.pos));
                    if before!=m.pos { frames+=1; }
                    assert!((m.native-m.pos).abs()<=pitch/2);
                }
                assert!(frames>=6);
                assert_eq!((m.pos,m.native),(goal,goal));
            }
        }
    }

    #[test]
    fn details_wheel_bursts_keep_velocity_and_stop_without_overshoot() {
        let start=Instant::now();
        let at=|ms| start+Duration::from_millis(ms);
        let mut m=Motion::new(layout(LV_VIEW_DETAILS,61),0,start);
        m.advance(-120,3,start);
        m.sample(at(8));
        assert!(m.pos>0 && m.pos<5);
        m.sample(at(55));
        let speed=m.speed;
        m.advance(-120,3,at(55));
        assert_eq!(m.tangent,speed);
        for i in 56..=185 {
            let prev=m.pos;
            m.sample(at(i));
            assert!((prev..=366).contains(&m.pos));
        }
        assert_eq!((m.pos,m.speed),(366,0.));
    }

    #[test]
    fn wheel_distance_is_independent_of_tick_spacing() {
        for delay in [1,40,99,150,300] {
            let start=Instant::now();
            let at=|ms| start+Duration::from_millis(ms);
            let mut m=Motion::new(layout(LV_VIEW_DETAILS,61),0,start);
            for i in 0..5 {
                m.sample(at(i*delay));
                m.advance(-120,3,at(i*delay));
            }
            m.sample(at(4*delay+130));
            assert_eq!((m.pos,m.native),(915,915));
        }
    }

    #[test]
    fn partial_wheel_bursts_reversals_and_page_mode() {
        let t=Instant::now();
        let mut m=Motion::new(layout(LV_VIEW_ICON,146),0,t);
        for _ in 0..3 {m.advance(-30,3,t);assert_eq!(m.target,0);}
        m.advance(-30,3,t);
        assert_eq!(m.target,180);
        m.advance(-240,3,t+Duration::from_millis(40));
        assert_eq!(m.target,540);
        let at=t+Duration::from_millis(72);
        m.sample(at);
        let before=m.pos;
        m.advance(120,3,at);
        assert_eq!(m.target,(before-180).max(0));
        m.sample(at+Duration::from_millis(20));
        assert!(m.pos<before);
        let mut m=Motion::new(layout(LV_VIEW_DETAILS,43),0,t);
        m.advance(-120,u32::MAX,t);
        assert_eq!(m.target,43*9);
    }

    #[test]
    fn reversing_a_partial_notch_never_swallows_the_next_click() {
        let t=Instant::now();
        let mut m=Motion::new(layout(LV_VIEW_DETAILS,61),610,t);
        m.advance(-80,3,t);
        m.advance(120,3,t);
        assert_eq!((m.target,m.remainder),(427,0));
    }

    #[test]
    fn respect_windows_lines_and_limit_step_to_a_page() {
        let l=layout(LV_VIEW_DETAILS,61);
        assert_eq!(l.step(1),1);
        assert_eq!(l.step(3),3);
        assert_eq!(l.step(20),9);
        let l=layout(LV_VIEW_LIST,348);
        assert_eq!(l.step(3),1);
        assert_eq!(l.step(20),1);
    }

    #[test]
    fn grids_retain_fractional_rows_at_both_ends() {
        let l=Layout {end:805,..layout(LV_VIEW_ICON,100)};
        assert_eq!(l.destination(0,-180),0);
        assert_eq!(l.destination(805,-180),625);
        assert_eq!(l.destination(800,180),805);
        assert_eq!(l.destination(122,180),302);
        assert_eq!(l.destination(302,-180),122);
    }

    #[test]
    fn persistence_round_trips_in_temp_dir() {
        let tmp = std::env::temp_dir().join(format!("winrust-smooth-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        assert!(!load_in(&tmp), "defaults to off when missing");
        set_in(&tmp, true);
        assert!(load_in(&tmp));
        set_in(&tmp, false);
        assert!(!load_in(&tmp));
        let _ = fs::remove_dir_all(&tmp);
    }
}
