use super::*;

fn screen(x: i32, y: i32) -> u32 {
    // a made-up desktop: soft hills of colour with some lines, so bent glass shows
    let (u, v) = (x as f32 / 1920.0, y as f32 / 1080.0);
    let wave = |a: f32, b: f32, c: f32| (((u * a + v * b + c).sin() * 0.5 + 0.5) * 200.0) as u32 + 30;
    let line = if (x + y / 2) % 160 < 5 { 50 } else { 0 };
    let c = |v: u32| (v + line).min(255);
    0xFF00_0000 | c(wave(5.0, 2.0, 0.4)) << 16 | c(wave(3.0, -4.0, 2.0)) << 8 | c(wave(-4.0, 3.0, 4.2))
}

fn mac_style() { i18n::style::set_own_style(i18n::style::OwnStyle::Fixed(i18n::style::Style::Mac)); }

#[test]
fn a_repaint_takes_in_whole_cards_only() {
    let c = |x: i32| RECT { left: x, top: 0, right: x + 100, bottom: 50 };
    let of = |r: RECT| { let r = whole(r, &[c(0), c(110), c(220)]); (r.left, r.right) };
    assert_eq!(of(RECT { left: 20, top: 10, right: 30, bottom: 20 }), (0, 100));
    assert_eq!(of(RECT { left: 90, top: 10, right: 120, bottom: 20 }), (0, 210));
    assert_eq!(of(RECT { left: 102, top: 10, right: 105, bottom: 20 }), (102, 105));
}

#[test]
fn it_swells_out_of_its_middle() {
    let full = vec![0xFF80_4020u32; 100 * 60];
    let seen = |t: f32| {
        let mut px = full.clone();
        swell(&mut px, (100, 60), t);
        (px.iter().filter(|p| **p != 0).count(), px[30 * 100 + 50])
    };
    assert_eq!(seen(1.0), (6000, 0xFF80_4020));
    let (first, half) = (seen(0.02), seen(0.4));
    assert!(first.0 < half.0 && half.0 < 6000);
    assert!(half.1 >> 24 > first.1 >> 24);
    // premultiplied: no channel is brighter than its alpha
    for t in [0.05, 0.3, 0.7] { let c = seen(t).1; assert!((c >> 16 & 255) <= c >> 24); }
}

unsafe fn grid(titles: &[&str], chosen: usize) -> (HWND, Vec<HWND>) {
    let class = wide("STATIC");
    let make = |t: &str| CreateWindowExW(0, class.as_ptr(), wide(t).as_ptr(), WS_POPUP, 0, 0, 200, 100, null_mut(), null_mut(), null_mut(), null());
    let (sw, wins): (HWND, Vec<HWND>) = (make("grid"), titles.iter().map(|t| make(t)).collect());
    SWWND.set(sw);
    SW_MON.set(RECT { left: 0, top: 0, right: 1920, bottom: 1080 });
    SW.set((wins.clone(), chosen));
    let pad = air();
    let (mut rects, tw, th) = thumbs::grid(wins.len(), 1700, 800, sc(330), sc(240), sc(thumbs::GAP));
    rects.iter_mut().for_each(|r| *r = RECT { left: r.left + pad, top: r.top + pad, right: r.right + pad, bottom: r.bottom + pad });
    let (w, h) = (tw + 2 * pad, th + 2 * pad);
    SetWindowPos(sw, null_mut(), (1920 - w) / 2, (1080 - h) / 2, w, h, SWP_NOACTIVATE | SWP_NOZORDER);
    SW_CARDS.set((rects, wins.iter().map(|_| None).collect()));
    lay(sw, (1920 - w) / 2, (1080 - h) / 2, w, h);
    NOW.with_borrow_mut(|n| n.opens = None);
    (sw, wins)
}

unsafe fn picture(sw: HWND, part: RECT) -> (Vec<u32>, i32, i32) {
    let mut r: RECT = zeroed();
    GetClientRect(sw, &mut r);
    let dc = GetDC(sw);
    let f = compose(sw, dc, r, part).unwrap();
    let px = f.pixels().to_vec();
    ReleaseDC(sw, dc);
    (px, r.right, r.bottom)
}

const ALL: RECT = RECT { left: 0, top: 0, right: 9999, bottom: 9999 };

unsafe fn close_grid(sw: HWND, wins: Vec<HWND>) {
    SW.take();
    SW_CARDS.take();
    end(sw);
    SWWND.set(null_mut());
    wins.into_iter().chain([sw]).for_each(|w| _ = DestroyWindow(w));
}

#[test]
fn a_step_paints_the_same_as_a_whole_paint() {
    mac_style();
    if !on() { return; }
    liquid::BACKDROP.set(Some(screen));
    unsafe {
        let (sw, wins) = grid(&["Notes", "Photos", "Music", "Mail", "Map"], 1);
        let settle = || for _ in 0..200 { step(sw); std::thread::sleep(std::time::Duration::from_millis(4)); };
        settle();
        picture(sw, ALL);
        SW.with_borrow_mut(|s| s.1 = 3);
        let was = NOW.with_borrow(|n| n.drop.unwrap().0);
        settle();
        let now = NOW.with_borrow(|n| n.drop.unwrap().0);
        assert_ne!(was, now); // it went to the other card
        let size = NOW.with_borrow(|n| n.size);
        picture(sw, room(was, size));
        let (part, w, h) = picture(sw, room(now, size));
        let (whole, ..) = picture(sw, ALL);
        assert_eq!(part.len(), (w * h) as usize);
        assert!(part == whole, "{} px differ", part.iter().zip(&whole).filter(|(a, b)| a != b).count());
        assert_eq!((whole[0] >> 24, whole[(h / 2 * w + w / 2) as usize] >> 24), (0, 255)); // round corners, solid inside
        close_grid(sw, wins);
    }
    liquid::BACKDROP.set(None);
}

/// The grid over a made-up desktop with made-up windows, into `GRID_PICTURES`\*.bmp, and how long its parts take:
/// `cargo test -p topbar --bin topbar grid_pictures -- --ignored --nocapture`
#[test]
#[ignore]
fn grid_pictures() {
    // PICTURES_LIGHT: in the light look, whatever this PC has
    let cfg = i18n::style::GlassCfg { appearance: std::env::var_os("PICTURES_LIGHT").is_none() as u8, ..i18n::style::GLASS_DEFAULT };
    i18n::style::lend(Some((cfg, i18n::style::autohide_mode())), grid_pictures_as_set);
}

fn grid_pictures_as_set() {
    let Ok(dir) = std::env::var("GRID_PICTURES") else { return };
    mac_style();
    liquid::BACKDROP.set(Some(screen));
    unsafe {
        use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, null_mut());
        winrust_common::style::load_private_fonts();
        liquid::warm();
        for _ in 0..200 { if liquid::ready() { break; } std::thread::sleep(std::time::Duration::from_millis(50)); }
        println!("gpu ready: {}", liquid::ready());
        let titles = ["Holiday plan", "Photos of the lake", "Music", "Letter to the bank", "Map", "Recipe book", "Drawing"];
        let t = Instant::now();
        let (sw, wins) = grid(&titles, 1);
        println!("glass made in {:?}, real: {}", t.elapsed(), NOW.with_borrow(|n| n.real));
        for _ in 0..100 { step(sw); std::thread::sleep(std::time::Duration::from_millis(5)); }
        let t = Instant::now();
        let (px, w, h) = picture(sw, ALL);
        println!("whole paint {w}x{h} {:?}", t.elapsed());
        let t = Instant::now();
        let one = NOW.with_borrow(|n| room(n.drop.unwrap().0, n.size));
        picture(sw, one);
        println!("step paint {:?} (with a copy for the test)", t.elapsed());
        let mut all: Vec<u32> = (0..1080).flat_map(|y| (0..1920).map(move |x| screen(x, y))).collect();
        let (x0, y0) = ((1920 - w) / 2, (1080 - h) / 2);
        for y in 0..h {
            for x in 0..w {
                let (p, d) = (px[(y * w + x) as usize], &mut all[((y + y0) * 1920 + x + x0) as usize]);
                let k = 255 - (p >> 24);
                *d = [0, 8, 16].into_iter().fold(0xFF00_0000, |c, s| c | ((p >> s & 255) + (*d >> s & 255) * k / 255).min(255) << s);
            }
        }
        let mut f = Vec::from(*b"BM");
        for v in [54 + all.len() as u32 * 4, 0, 54, 40, 1920, (-1080i32) as u32, 32 << 16 | 1, 0, 0, 0, 0, 0, 0] { f.extend_from_slice(&v.to_le_bytes()); }
        f.extend(all.iter().flat_map(|p| p.to_le_bytes()));
        std::fs::write(format!(r"{dir}\grid.bmp"), f).unwrap();
        close_grid(sw, wins);
    }
}
