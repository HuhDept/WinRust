use super::feed::{part, touches};
use super::*;

pub(super) fn surf(id: isize, shown: Shown) -> Arc<Mutex<Surf>> {
    let key = Key { x: 0, y: 0, w: 40, h: 20, ..Key::default() };
    let at = Area { left: 0, top: 0, right: 40, bottom: 20 };
    let s = Arc::new(Mutex::new(Surf { key, want: at, scene: at, scale: 1.0, cap: Vec::new(), cap_at: Area::default(), serial: 0, glass: None, layer: None, shown, dim: 0, painted: 0, seen: 0, due: false, asked: 0, dib: None, pacer: 0, calm: None, beat: 0, room: Default::default() }));
    book().push((id, s.clone()));
    s
}

unsafe fn window(w: i32, h: i32) -> HWND {
    let class = crate::wide("Static");
    CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW, class.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, w, h, null_mut(), null_mut(), null_mut(), std::ptr::null())
}

unsafe fn affinity(w: HWND) -> u32 {
    let mut a = 9;
    GetWindowDisplayAffinity(w, &mut a);
    a
}

#[test]
fn only_what_is_touched_is_looked_at() {
    let dock = Area { left: 500, top: 1000, right: 1400, bottom: 1080 };
    let at = |left, top, right, bottom| [Area { left, top, right, bottom }];
    assert!(touches(&at(0, 0, 1920, 1080), dock) && touches(&at(1399, 1079, 1500, 1200), dock));
    assert!(!touches(&at(0, 0, 1920, 1000), dock) && !touches(&at(1400, 1000, 1500, 1080), dock) && !touches(&[], dock));
    // glass at the edge looks past it; what lies on another monitor is not looked at
    let screen = Area { left: 0, top: 0, right: 1920, bottom: 1080 };
    let bar = part(screen, Area { left: -8, top: -8, right: 1928, bottom: 36 }).unwrap();
    assert_eq!((bar.left, bar.top, bar.right, bar.bottom), (0, 0, 1920, 36));
    assert!(part(screen, Area { left: 1900, top: 0, right: 3800, bottom: 40 }).is_none());
}

#[test]
fn screenshots_have_their_keys() {
    use crate::i18n::shortcuts::{MOD_SHIFT, MOD_WIN};
    assert!(shot_key(0x2C, 0) && shot_key(b'S' as u32, MOD_WIN | MOD_SHIFT) && shot_key(b'R' as u32, MOD_WIN | MOD_SHIFT));
    assert!(!shot_key(b'S' as u32, MOD_SHIFT) && !shot_key(b'S' as u32, MOD_WIN) && !shot_key(b'A' as u32, MOD_WIN | MOD_SHIFT));
}

/// One test: what is veiled is one for the process.
#[test]
fn our_windows_always_come_back_into_the_picture() {
    unsafe {
        let (a, b, c) = (window(8, 8), window(8, 8), window(8, 8));
        assert!(!a.is_null());
        veil(a); // no live glass: nothing is hidden
        assert_eq!((affinity(a), veiled()), (WDA_NONE, false));
        super::veil::set(true, &[a as isize]);
        veil(b);
        super::super::aside(c, true);
        assert!([a, b, c].iter().all(|w| affinity(*w) == WDA_EXCLUDEFROMCAPTURE));
        pause(); // a screenshot
        assert!(!veiled() && super::veil::still() && [a, b, c].iter().all(|w| affinity(*w) == WDA_NONE));
        super::veil::end_pause();
        super::veil::set(true, &[a as isize, b as isize]);
        assert!([a, b, c].iter().all(|w| affinity(*w) == WDA_EXCLUDEFROMCAPTURE)); // live again
        forget(b); // closed
        assert_eq!((affinity(b), affinity(a)), (WDA_NONE, WDA_EXCLUDEFROMCAPTURE));
        super::super::aside(c, false);
        super::veil::set(false, &[]); // live glass off
        assert!([a, b, c].iter().all(|w| affinity(*w) == WDA_NONE) && super::veil::count() == 0);
        [a, b, c].iter().for_each(|w| _ = DestroyWindow(*w));
    }
}

#[test]
fn new_glass_is_shown_under_the_same_content() {
    unsafe {
        let w = window(40, 20);
        let s = surf(w as isize, Shown::Here);
        let (mut black, mut grey) = (vec![GROUNDS[0]; 800], vec![GROUNDS[1]; 800]);
        (black[410], grey[410]) = (0xFFFF_FFFF, 0xFFFF_FFFF); // one white pixel stands on it
        let mut g = s.lock().unwrap();
        g.glass = Some(Glass { serial: 7, px: vec![0xFF20_4060; 800], spans: vec![(0, 40); 20] });
        assert!(!g.show(w, &mut Vec::new())); // no layer yet
        g.layer = Layer::new((40, 20), [&black, &grey], &[]);
        assert!(g.show(w, &mut Vec::new()));
        assert_eq!(g.seen, 7);
        drop(g);
        let (px, cx, cy) = last(w).unwrap();
        assert_eq!((px[410], px[0], cx, cy), (0xFFFF_FFFF, 0xFF20_4060, 40, 20));
        itself(w, false, 7); // painted: the layer is of the past
        assert!(last(w).is_none() && s.lock().unwrap().layer.is_none());
        SetWindowPos(w, null_mut(), 0, 0, 50, 20, SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER);
        s.lock().unwrap().layer = Layer::new((40, 20), [&black, &grey], &[]);
        assert!(!s.lock().unwrap().show(w, &mut Vec::new())); // it has another size by now
        forget(w);
        assert!(find(w as isize).is_none());
        DestroyWindow(w);
    }
}

#[test]
fn a_layer_holds_what_was_painted_and_nothing_else_does() {
    let id = 0x7654usize as HWND;
    let px = [0u32; 6];
    unsafe {
        assert!(ground(id).is_none() && !catch(id, px.as_ptr(), 3, 2));
        TAKING.set(Some(Taking { id: id as isize, step: 1, got: [None, None], lenses: Vec::new() }));
        assert_eq!(ground(id), Some(GROUNDS[1]));
        assert!(ground(null_mut()).is_none());
        assert!(catch(null_mut(), px.as_ptr(), 3, 2) && catch(id, px.as_ptr(), 3, 2)); // another window's frame is not shown either
        let t = TAKING.take().unwrap();
        assert!(t.got[0].is_none() && t.got[1].as_ref().is_some_and(|p| p.len() == 6));
    }
}

/// On the real GPU: other pixels in the same picture are seen in the glass, and nothing of another surface stays.
#[test]
#[ignore = "needs a graphics card"]
fn the_glass_follows_what_is_behind_it() {
    use super::super::gpu::{Job, ask, warm};
    warm();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let glass = |id: isize, (w, h): (i32, i32), c: [u8; 4]| {
        let key = Key { w, h, radius: 10, light: false, ..Key::default() };
        ask(Job::of(id, &key, 8, c.repeat(((w + 16) * (h + 16)) as usize), (w + 16, h + 16), 1, true)).filter(|p| !p.is_empty())
    };
    let first = loop {
        if let Some(p) = glass(1, (200, 60), [220, 30, 30, 255]) { break p; }
        assert!(std::time::Instant::now() < until, "no glass");
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let mid = |p: &[u8], w: usize, h: usize| { let i = ((h + 16) / 2 * (w + 16) + (w + 16) / 2) * 4; [p[i], p[i + 1], p[i + 2]] };
    let red = mid(&first, 200, 60);
    let blue = mid(&glass(1, (200, 60), [30, 30, 220, 255]).unwrap(), 200, 60);
    let other = mid(&glass(2, (90, 40), [30, 220, 30, 255]).unwrap(), 90, 40);
    let again = mid(&glass(1, (200, 60), [220, 30, 30, 255]).unwrap(), 200, 60);
    assert!(red[0] > red[2] && blue[2] > blue[0] && other[1] > other[0], "{red:?} {blue:?} {other:?}");
    assert_eq!(red, again);
}

#[test]
fn what_moves_on_and_on_is_followed_half_as_often() {
    let (t, ms) = (std::time::Instant::now(), |n| Duration::from_millis(n));
    let mut p = super::work::Pace::default();
    assert!((0..90).all(|i| p.every(true, t + ms(i * 16)) == ms(16))); // a scroll
    assert_eq!(p.every(true, t + ms(1600)), ms(32));
    assert_eq!(p.every(false, t + ms(1700)), ms(32)); // a picture without news in between
    assert_eq!(p.every(false, t + ms(2300)), ms(16)); // it rested
    assert_eq!(p.every(true, t + ms(2400)), ms(16));
}
