//! The top bar with its panels over a made-up desktop, into `SHELL_PICTURES`\*.bmp; nothing is on screen and nothing of this
//! PC is in them: `cargo test -p topbar --bin topbar shell_pictures -- --ignored`

use super::*;
use clock_place::{ClockPlace, TEST_CLOCK};
use fly::{Kind, shown};

const W: i32 = 1920;
const H: i32 = 1080;

fn screen(x: i32, y: i32) -> u32 {
    let (u, v) = (x as f32 / 1920.0, y as f32 / 1080.0);
    let wave = |a: f32, b: f32, c: f32, m: f32| (((u * a + v * b + c).sin() * 0.5 + 0.5) * m) as u32 + 40;
    0xFF00_0000 | wave(4.0, 2.0, 0.4, 150.0) << 16 | wave(3.0, -3.0, 2.0, 130.0) << 8 | wave(-3.0, 3.0, 4.2, 200.0).min(255)
}

fn lay(all: &mut [u32], [l, t, r, b]: [i32; 4], px: &[u32]) {
    for y in t.max(0)..b.min(H) {
        for x in l.max(0)..r.min(W) {
            let (p, d) = (px[((y - t) * (r - l) + x - l) as usize], &mut all[(y * W + x) as usize]);
            let k = 255 - (p >> 24);
            *d = [0, 8, 16].into_iter().fold(0xFF00_0000, |c, s| c | ((p >> s & 255) + (*d >> s & 255) * k / 255).min(255) << s);
        }
    }
}

unsafe fn bar(w: HWND, all: &mut [u32]) {
    let mut c = crate::surface::Surface::default();
    let screen = GetDC(null_mut());
    assert!(c.resize(screen, W, sc(H_BAR), true));
    ReleaseDC(null_mut(), screen);
    let (h, cr) = (sc(H_BAR), RECT { left: 0, top: 0, right: W, bottom: sc(H_BAR) });
    as_group(|| {
        let _f = liquid::frame(c.dc, c.bits, W, h);
        liquid::base(w, c.bits, W, h, 0, liquid::Mat::Strip, false);
        SetBkMode(c.dc, TRANSPARENT as i32);
        draw::content(c.dc, cr, crate::bar_fonts());
    });
    liquid::finish(w, c.bits, W, h);
    lay(all, [0, 0, W, h], std::slice::from_raw_parts(c.bits, (W * h) as usize));
}
const H_BAR: i32 = super::H;

unsafe fn panel(k: Kind, at: (i32, i32), from: liquid::pop::Area, tail: bool, all: &mut [u32]) {
    let (px, w, h) = shown::picture(k, at.0, at.1);
    let r = [at.0, at.1, at.0 + w, at.1 + h];
    lay(all, r, &px);
    if tail {
        let (room, t) = liquid::tail::picture(r, from, shown::corner(k), &px).unwrap();
        lay(all, room, &t);
    }
}

/// `k` under its button.
unsafe fn hang(k: Kind, all: &mut [u32]) {
    let mon = [0, 0, W, H];
    let (cx, half) = button(k, POINT { x: -5000, y: -5000 }).unwrap();
    let x = panel_x(k, shown::wide_high(k).0, mon, mon, sc(8)).unwrap();
    let bottom = height();
    panel(k, (x, bottom + sc(12)), [cx - half, bottom - sc(18), cx + half, bottom].map(|v| v as f32), true, all);
}

#[test]
#[ignore]
fn shell_pictures() {
    // PICTURES_LIGHT: in the light look, whatever this PC has
    let cfg = i18n::style::GlassCfg { appearance: std::env::var_os("PICTURES_LIGHT").is_none() as u8, ..i18n::style::GLASS_DEFAULT };
    i18n::style::lend(Some((cfg, i18n::style::autohide_mode())), shell_pictures_as_set);
}

fn shell_pictures_as_set() {
    let Ok(dir) = std::env::var("SHELL_PICTURES") else { return };
    i18n::style::set_own_style(i18n::style::OwnStyle::Fixed(i18n::style::Style::Mac));
    liquid::BACKDROP.set(Some(screen));
    unsafe {
        use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, null_mut());
        SetProcessDPIAware();
        winrust_common::style::load_private_fonts();
        crate::barmon::apply();
        crate::SCALE.set(1.0);
        liquid::warm();
        for _ in 0..200 { if liquid::ready() { break; } std::thread::sleep(std::time::Duration::from_millis(50)); }
        TEST_ON.set(true);
        LANG_LABEL.set("ENG".into());
        for (o, v) in [(Opt::NoClock, 0), (Opt::CpuWidget, 1), (Opt::MemWidget, 1), (Opt::GpuWidget, 1)] { opt_vals()[o as usize].store(v, Relaxed); }
        widgets::poll();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        widgets::poll();
        speed::sample();
        speed::TEST_PLACE.set(speed::Place::Tray);
        let w = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), WS_POPUP, 0, 0, W, height(), null_mut(), null_mut(), null_mut(), null());
        WND.set(w);
        let desktop = || (0..H).flat_map(|y| (0..W).map(move |x| screen(x, y))).collect::<Vec<u32>>();
        let save = |name: &str, all: &[u32]| {
            let mut f = Vec::from(*b"BM");
            for v in [54 + all.len() as u32 * 4, 0, 54, 40, W as u32, (-H) as u32, 32 << 16 | 1, 0, 0, 0, 0, 0, 0] { f.extend_from_slice(&v.to_le_bytes()); }
            f.extend(all.iter().flat_map(|p| p.to_le_bytes()));
            std::fs::write(format!(r"{dir}\{name}.bmp"), f).unwrap();
        };
        for (name, place) in [("right", ClockPlace::Right), ("center", ClockPlace::Center), ("left", ClockPlace::Left)] {
            TEST_CLOCK.set(place);
            let mut all = desktop();
            bar(w, &mut all);
            shown::calendar();
            hang(Kind::Cal, &mut all);
            if place != ClockPlace::Right { shown::notes(); hang(Kind::Cal, &mut all); shown::calendar(); }
            shown::menu();
            let (mw, mh) = shown::wide_high(Kind::Menu);
            panel(Kind::Menu, (960 - mw / 2, 1000 - mh), [950.0, 1012.0, 970.0, 1030.0], true, &mut all);
            save(name, &all);
        }
        let mut all = desktop();
        shown::start();
        let (sw, sh) = shown::wide_high(Kind::Start);
        panel(Kind::Start, ((W - sw) / 2, (H - sh) / 2), [0.0; 4], false, &mut all);
        save("start", &all);
        WND.set(null_mut());
        DestroyWindow(w);
    }
}
