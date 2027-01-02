//! Animate only the captured button. The display clock drives the wave,
//! while a separate timer guards the deadline if the compositor pauses.
use super::*;
mod lens;
use lens::Wave;
use std::cell::RefCell;

const TIMER: usize = 7; // 6 is the background page loader, even during a press
const _: () = assert!(TIMER != FILL_TIMER && TIMER != MSG_TIMER);
const GATHER: u32 = 1000;
const SWITCH: u32 = 3000;
const FEEDBACK: u32 = 200;
const CLICK: u32 = 300;
const FADE: u32 = 180;

#[derive(Clone,Copy)]
struct Hold { started:Instant, rect:RECT, compact:bool, pending:bool, released:Option<Instant> }

thread_local! {
    static HOLD: Cell<Option<Hold>> = const { Cell::new(None) };
}

fn millis(start:Instant, now:Instant) -> u32 {
    now.saturating_duration_since(start).as_millis().min(u32::MAX as u128) as u32
}

impl Hold {
    fn remaining(self,now:Instant) -> u32 {
        match self.released {
            Some(end) if self.pending=>FEEDBACK.saturating_sub(millis(end,now)),
            Some(end)=>FADE.saturating_sub(millis(end,now)),
            None=>SWITCH.saturating_sub(millis(self.started,now)),
        }
    }

    // Freeze the reflections on release and dissolve them in place.
    fn sample(self,now:Instant) -> (f32,f32) {
        // A click has a stationary highlight. Only sustained presses move the lens.
        let elapsed=millis(self.started,self.released.unwrap_or(now));
        let t=elapsed.min(SWITCH).saturating_sub(GATHER) as f32/(SWITCH-GATHER) as f32;
        if self.pending { return (t,1.); }
        let opacity=self.released.map_or(1.,|_|lens::smooth(self.remaining(now) as f32/FADE as f32));
        (t,opacity)
    }
}

#[derive(Debug,PartialEq)]
enum Outcome { Click, Cancel, Switch, Abort }

fn outcome(ms:u32,inside:bool) -> Outcome {
    if !inside { Outcome::Cancel }
    else if ms>=SWITCH { Outcome::Switch }
    else if ms<CLICK { Outcome::Click }
    else { Outcome::Cancel }
}

fn inside(r:RECT,lp:LPARAM) -> bool {
    let (x,y)=(lp as i16 as i32,(lp>>16) as i16 as i32);
    (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
}

unsafe fn home(hwnd:HWND) {
    if bt::picker_open() { bt::fold(); }
    forget_back();
    security::close_view();
    topbar_opts::go_cards();
    unsafe { go_home(hwnd); }
}

pub(crate) unsafe fn begin(hwnd:HWND,rect:RECT) {
    unsafe {
        SetCapture(hwnd);
        if GetCapture()!=hwnd { return; }
        let compact=active();
        let press=Hold {started:Instant::now(),rect,compact,pending:false,released:None};
        HOLD.set(Some(press));
        if SetTimer(hwnd,TIMER,GATHER,None)==0 {
            finish(hwnd,Outcome::Abort);
            return;
        }
        // The first second is a static press. Do not wake the compositor for it.
        InvalidateRect(hwnd,&rect,0);
        if compact {
            PRESS.set(Some(EXIT));
            motion::hover(hwnd,Some(EXIT));
            InvalidateRect(hwnd,null(),0);
        }
    }
}

unsafe fn finish(hwnd:HWND,result:Outcome) {
    let Some(h)=HOLD.take() else { return; };
    unsafe {
        KillTimer(hwnd,TIMER);
        if h.released.is_none() {
            // Capture loss can re-enter this handler before ReleaseCapture returns.
            if GetCapture()==hwnd { ReleaseCapture(); }
            PRESS.set(None);
            if active()!=h.compact { frame::set_animating(hwnd,60,false); return; }
            if result==Outcome::Click && !h.compact {
                // Navigate on release. The lens fades over the selected header
                // without swallowing a second click or restarting the overview.
                if !APP.with_borrow(|a| a.home) { home(hwnd); }
                if SetTimer(hwnd,TIMER,FADE,None)!=0 {
                    HOLD.set(Some(Hold {released:Some(Instant::now()),..h}));
                    frame::set_animating(hwnd,frame::display_refresh_hz(hwnd),true);
                }
                InvalidateRect(hwnd,null(),0);
                return;
            }
            if result==Outcome::Click && h.compact {
                let end=Instant::now();
                if SetTimer(hwnd,TIMER,FEEDBACK,None)!=0 {
                    HOLD.set(Some(Hold {released:Some(end),pending:true,..h}));
                    frame::set_animating(hwnd,60,false);
                    InvalidateRect(hwnd,&h.rect,0);
                    return;
                }
            }
            if result==Outcome::Cancel && SetTimer(hwnd,TIMER,FADE,None)!=0 {
                frame::set_animating(hwnd,frame::display_refresh_hz(hwnd),true);
                HOLD.set(Some(Hold {released:Some(Instant::now()),..h}));
                InvalidateRect(hwnd,&h.rect,0);
                return;
            }
        }
        frame::set_animating(hwnd,60,false);
        InvalidateRect(hwnd,null(),0);
        match result {
            Outcome::Click if h.compact => { PostMessageW(hwnd,WM_CLOSE,0,0); }
            Outcome::Click => home(hwnd),
            Outcome::Switch if h.compact => window::expand(hwnd,None),
            Outcome::Switch => enter(hwnd),
            Outcome::Cancel | Outcome::Abort => {}
        }
    }
}

pub(super) unsafe fn message(hwnd:HWND,msg:u32,wp:WPARAM,lp:LPARAM) -> bool {
    let Some(h)=HOLD.get() else {return false;};
    unsafe {
        if msg==winrust_common::style::msg() { finish(hwnd,Outcome::Abort); return false; }
        if (msg==WM_TIMER && wp==TIMER) || msg==frame::WM_ANIM_TICK {
            if msg==frame::WM_ANIM_TICK && !frame::ack_tick() {return true;}
            let wait=h.remaining(Instant::now());
            if h.compact!=active() || (h.released.is_none() && GetCapture()!=hwnd) {
                finish(hwnd,Outcome::Abort);
            } else if wait==0 {
                finish(hwnd,if h.pending {Outcome::Click}
                    else if h.released.is_some() || !window::can_switch(hwnd) {Outcome::Abort}
                    else {Outcome::Switch});
            } else if h.released.is_none() && wait>SWITCH-GATHER {
                if msg==WM_TIMER && SetTimer(hwnd,TIMER,wait-(SWITCH-GATHER),None)==0 {
                    finish(hwnd,Outcome::Abort);
                }
            } else if msg==WM_TIMER && SetTimer(hwnd,TIMER,wait,None)==0 {
                finish(hwnd,Outcome::Abort);
            } else {
                if msg==WM_TIMER && h.released.is_none() {
                    frame::set_animating(hwnd,frame::display_refresh_hz(hwnd),true);
                }
                InvalidateRect(hwnd,&h.rect,0);
            }
            return true;
        }
        if h.released.is_some() {
            if h.pending {
                if msg==WM_LBUTTONDOWN && inside(h.rect,lp) { return true; }
                if msg==WM_KILLFOCUS || (msg==WM_ACTIVATE && wp & 0xffff==WA_INACTIVE as usize) {
                    finish(hwnd,Outcome::Abort);
                    return false;
                }
            }
            // A fading button neither captures the mouse nor consumes the next click.
            if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_KEYDOWN | WM_SIZE |
                WM_DESTROY | WM_DPICHANGED | WM_CANCELMODE | SHORTCUT | REOPEN) {
                finish(hwnd,Outcome::Abort);
            }
            return false;
        }
        match msg {
            WM_LBUTTONUP => {
                let ms=millis(h.started,Instant::now());
                finish(hwnd,outcome(if window::can_switch(hwnd) {ms} else {0},inside(h.rect,lp) && GetCapture()==hwnd));
                return true;
            }
            WM_MOUSEMOVE if !inside(h.rect,lp) => finish(hwnd,Outcome::Cancel),
            WM_KEYDOWN if wp==VK_ESCAPE as usize => {
                finish(hwnd,Outcome::Cancel);
                return true;
            }
            WM_ACTIVATE if wp & 0xffff==WA_INACTIVE as usize => finish(hwnd,Outcome::Abort),
            WM_SIZE if !paint::presenting() => finish(hwnd,Outcome::Abort),
            WM_CAPTURECHANGED | WM_CANCELMODE | WM_DESTROY | WM_KILLFOCUS |
            WM_RBUTTONDOWN | WM_DPICHANGED | WM_KEYDOWN | SHORTCUT | REOPEN =>
                finish(hwnd,Outcome::Abort),
            _=>{}
        }
        false
    }
}

fn wave(t:&Theme,dpi:i32,compact:bool,w:i32,h:i32) -> Option<Wave> {
    let press=HOLD.get().filter(|p|p.compact==compact)?;
    let b=press.rect;
    if dpi<=0 || b.left<0 || b.top<0 || b.right>w || b.bottom>h ||
        b.left>=b.right || b.top>=b.bottom {return None;}
    let diameter=if t.square {0} else if compact {panel_diameter(dpi)} else {16*dpi/96};
    let tint=if compact {paint::EXIT_RED} else {t.accent};
    let (time,opacity)=press.sample(Instant::now());
    Some(Wave {
        button:b,dark:!t.light,time,opacity,
        radius:diameter as f32/2.,tint:glass::argb(tint,0.),
    })
}

pub(crate) fn animating() -> bool {
    HOLD.get().is_some_and(|p| !p.pending && (p.released.is_some() || millis(p.started,Instant::now())>=GATHER))
}

pub(crate) fn only_button(update:RECT) -> bool {
    HOLD.get().is_some_and(|p| {
        let b=p.rect;
        !p.compact && update.left==b.left && update.top==b.top
            && update.right==b.right && update.bottom==b.bottom
    })
}

// Mini already has a fresh work DIB. Its reusable base stays pristine.
pub(super) unsafe fn mini_wave(bits:*mut u32,t:&Theme,dpi:i32,(w,h):(i32,i32)) {
    let Some(wave)=wave(t,dpi,true,w,h) else {return;};
    if unsafe {GdiFlush()}==0 {return;}
    let px=unsafe {std::slice::from_raw_parts_mut(bits,w as usize*h as usize)};
    let b=wave.button;
    wave.paint(&mut px[(b.top*w+b.left) as usize..],w as usize);
}

thread_local! {
    static CLEAN: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

/// Restore just the cached button after the normal presenter consumes the DIB.
pub(crate) struct Overlay {
    first: *mut u32, span: usize, stride: usize, w: usize, clean: Vec<u32>,
}
impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            GdiFlush();
            let rows = std::slice::from_raw_parts_mut(self.first,self.span).chunks_mut(self.stride);
            for (dst,src) in rows.zip(self.clean.chunks(self.w)) { dst[..self.w].copy_from_slice(src); }
        }
        CLEAN.set(std::mem::take(&mut self.clean));
    }
}

// The selected DIB must stay alive and on this thread until the guard drops.
pub(crate) unsafe fn overlay(mem:HDC) -> Option<Overlay> {
    unsafe {
        HOLD.get()?;
        let mut d=DIBSECTION::default();
        let size=size_of::<DIBSECTION>() as i32;
        let bmp=GetCurrentObject(mem,OBJ_BITMAP as u32);
        if GetObjectW(bmp,size,(&raw mut d).cast())!=size {return None;}
        let b=d.dsBm;
        let dpi=APP.with_borrow(|a|a.dpi);
        let wave=wave(&theme(),dpi,false,b.bmWidth,b.bmHeight)?;
        let bits=b.bmBits.cast::<u32>();
        if d.dsBmih.biHeight>=0 || bits.is_null() || !bits.is_aligned() || b.bmBitsPixel!=32 ||
            b.bmPlanes!=1 || b.bmWidthBytes%4!=0 || b.bmWidthBytes/4<b.bmWidth {return None;}
        let r=wave.button;
        let (w,h)=((r.right-r.left) as usize,(r.bottom-r.top) as usize);
        let stride=(b.bmWidthBytes/4) as usize;
        let len=stride.checked_mul(r.bottom as usize)?;
        if len>isize::MAX as usize/4 || GdiFlush()==0 {return None;}
        let first=bits.add(r.top as usize*stride+r.left as usize);
        let span=(h-1)*stride+w;
        let mut clean=CLEAN.take();
        clean.clear();
        let px=std::slice::from_raw_parts_mut(first,span);
        for row in px.chunks(stride) { clean.extend_from_slice(&row[..w]); }
        wave.paint(px,stride);
        Some(Overlay { first,span,stride,w,clean })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn short_click_cancel_and_exact_deadline() {
        for ms in [0,129,299] {assert_eq!(outcome(ms,true),Outcome::Click);}
        for ms in [300,501,800,1500,2800,2999] {assert_eq!(outcome(ms,true),Outcome::Cancel);}
        for ms in [3000,3005,5000,u32::MAX] {assert_eq!(outcome(ms,true),Outcome::Switch);}
        for ms in [1,300,2999,3000,3500] {assert_eq!(outcome(ms,false),Outcome::Cancel);}
    }

    #[test]
    fn press_starts_immediately_and_stale_ticks_cannot_delay_it() {
        let started=Instant::now();
        let at=|ms| started+Duration::from_millis(ms);
        let press=Hold {started,rect:RECT::default(),compact:false,pending:false,released:None};
        for ms in [0,20,800,999,1000,1001,1500,2800,2999,3000,3005] {
            assert_eq!(press.remaining(at(ms)),3000u32.saturating_sub(ms as u32));
            assert_eq!(press.sample(at(ms)),((ms.clamp(1000,3000)-1000) as f32/2000.,1.));
        }
    }

    #[test]
    fn exit_feedback_is_stable_until_200ms_after_release() {
        let started=Instant::now();
        let at=|ms| started+Duration::from_millis(ms);
        {
            let compact=true;
            let press=Hold {started,rect:RECT::default(),compact,pending:false,released:None};
            let pending=Hold {pending:true,released:Some(at(157)),..press};
            assert_eq!(press.sample(started),(0.,1.));
            assert_eq!(pending.sample(at(356)),press.sample(started));
            assert_eq!(pending.remaining(at(157)),200);
            assert_eq!(pending.remaining(at(356)),1);
            assert_eq!(pending.remaining(at(357)),0);
        }
    }

    #[test]
    fn cancelled_exit_cannot_switch_when_the_old_deadline_passes() {
        let started=Instant::now();
        let at=|ms| started+Duration::from_millis(ms);
        let h=Hold {started,rect:RECT::default(),compact:true,pending:false,released:Some(at(2999))};
        let (last,opacity)=h.sample(at(2999));
        assert_eq!(opacity,1.);
        assert_eq!(h.remaining(at(3000)),179);
        assert_eq!(h.sample(at(3089)),(last,0.5));
        assert_eq!(h.sample(at(3179)),(last,0.));
        assert!((2999..3180).all(|ms|h.sample(at(ms)).1>=h.sample(at(ms+1)).1));
    }
}
