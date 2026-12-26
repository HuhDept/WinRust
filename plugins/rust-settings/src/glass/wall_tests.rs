use super::*;

fn picture(f: impl Fn(usize, usize) -> [f32; 3]) -> Vec<[f32; 3]> { (0..54 * 96).map(|i| f(i % 96, i / 96)).collect() }

/// WCAG contrast of two colours.
fn contrast(a: u32, b: u32) -> f32 {
    let lin = |c: u32| [0, 8, 16].map(|s| (c >> s & 255) as f32 / 255.0).map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    let l = |c: u32| lin(c).iter().zip([0.2126, 0.7152, 0.0722]).map(|(v, k)| v * k).sum::<f32>();
    let (a, b) = (l(a), l(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[test]
fn text_reads_on_the_glass_over_any_picture() {
    let pictures = [
        picture(|_, _| [0.0; 3]), picture(|_, _| [1.0; 3]), picture(|x, _| if x < 48 { [0.0; 3] } else { [1.0; 3] }),
        picture(|_, _| [1.0, 0.0, 0.0]), picture(|_, _| [0.0, 1.0, 0.0]), picture(|_, _| [0.0, 0.0, 1.0]), picture(|_, _| [1.0, 0.9, 0.0]),
        picture(|x, y| if (x / 12 + y / 12) % 2 == 0 { [1.0, 0.2, 0.7] } else { [0.0, 0.9, 1.0] }),
    ];
    for light in [false, true] {
        let pal = if light { &style::MAC_LIGHT } else { &style::PALS[style::ALL.iter().position(|&s| s == Style::Mac).unwrap()] };
        for (n, p) in pictures.iter().enumerate() {
            for (tint, clarity) in [(0, 0), (0, 100), (50, 50), (100, 0)] {
                let w = glass((96, 54), p.clone(), tint, clarity, light);
                let t = theme_on(pal, Style::Mac, w.mean, light);
                for (px, film) in w.px.iter().map(|p| (p, 0.0)).chain(w.frost.iter().flat_map(|p| [(p, CARD_LIGHT.0), (p, CARD_LIGHT.1)].map(|f| if light { f } else { (f.0, CARD.1) }))) {
                    // the glass itself, and under a card
                    {
                        let [r, g, b] = px.map(|v| ((v + (1.0 - v) * film) * 255.0) as u8);
                        let under = rgb(r, g, b);
                        assert!(contrast(t.fg, under) >= 7.0, "picture {n}, light {light}, tint {tint}: text {}", contrast(t.fg, under));
                        assert!(contrast(t.dim, under) >= 4.5, "picture {n}, light {light}, tint {tint}: small text {}", contrast(t.dim, under));
                    }
                }
            }
        }
    }
}

#[test]
fn the_picture_covers_the_window_and_keeps_its_place() {
    let w = glass((96, 54), picture(|x, _| if x < 48 { [0.0, 0.0, 1.0] } else { [1.0, 0.6, 0.0] }), 0, 100, false);
    for (cw, ch) in [(1, 1), (640, 360), (1010, 740), (300, 900)] {
        let mut px = vec![u32::MAX; cw * ch];
        w.fill(&mut px, (cw, ch), false);
        assert!(px.iter().all(|&p| p >> 24 == 0), "{cw} x {ch}: a pixel was left out");
        let (l, r) = (px[ch / 2 * cw], px[ch / 2 * cw + cw - 1]);
        if cw > 300 {
            assert!(l & 255 > l >> 16 && r & 255 < r >> 16, "blue on the left, orange on the right");
        }
    }
    let plain = glass((96, 54), picture(|_, _| [0.5; 3]), 100, 0, false);
    assert!((plain.mean >> 16 & 255) > (plain.mean & 255), "fully tinted it is the glass's own cool colour");
}

#[test]
fn a_missing_or_damaged_picture_gives_none() {
    let f = std::env::temp_dir().join(format!("winrust-wall-{}.jpg", std::process::id()));
    unsafe {
        gdiplus();
        assert!(load(&f).is_none());
        std::fs::write(&f, b"no picture").unwrap();
        assert!(load(&f).is_none());
    }
    _ = std::fs::remove_file(f);
}

unsafe fn gdiplus() {
    let (mut token, mut input): (usize, GdiplusStartupInput) = (0, unsafe { std::mem::zeroed() });
    input.GdiplusVersion = 1;
    unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
}

/// The window in the Oxid style over the picture `WALL_PICTURE`, painted by its own code outside the screen, into
/// `WALL_OUT`_<page>.bmp; `WALL_LIGHT` = 1 for the light look:
/// `cargo test -p rust-settings glass_pictures -- --ignored`
#[test]
#[ignore]
fn glass_pictures() {
    let Some(out) = std::env::var("WALL_OUT").ok() else { return };
    unsafe {
        gdiplus();
        SetProcessDPIAware();
        style::set_own_style(style::OwnStyle::Fixed(Style::Mac));
        winrust_common::style::load_private_fonts();
        let t0 = std::time::Instant::now();
        println!("wall {:?} in {:?}, light {}", wall().map(|w| (w.size, w.mean)), t0.elapsed(), style::mac_light());
        for (name, home, page) in [("home", true, 0), ("display", false, 0), ("look", false, page_for("personalization"))] {
            APP.with_borrow_mut(|a| { (a.pages, a.page, a.dpi) = (pages_for(|i| home && i < 2 || i == page), page, 96); a.home = home });
            refresh_fonts();
            let class = crate::wide("WallTest");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(quiet), lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
            let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(), null(), WS_POPUP, -4000, -4000, 1010, 740, null_mut(), null_mut(), null_mut(), null());
            ShowWindow(h, SW_SHOWNOACTIVATE);
            for i in 0..40 {
                InvalidateRect(h, null(), 0);
                let t0 = std::time::Instant::now();
                UpdateWindow(h);
                if i == 0 || i == 39 { println!("wall: {name}, frame {i}: {:?}", t0.elapsed()); }
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
            let (bmp, w, hh) = crate::draw::surface().unwrap();
            let mut d: DIBSECTION = std::mem::zeroed();
            GetObjectW(bmp as _, size_of::<DIBSECTION>() as i32, &mut d as *mut _ as _);
            let bits = std::slice::from_raw_parts(d.dsBm.bmBits as *const u8, (w * hh * 4) as usize);
            let mut f = Vec::from(*b"BM");
            for v in [54 + bits.len() as u32, 0, 54, 40, w as u32, (-hh) as u32, 32 << 16 | 1, 0, 0, 0, 0, 0, 0] { f.extend_from_slice(&v.to_le_bytes()); }
            f.extend_from_slice(bits);
            std::fs::write(format!("{out}_{name}.bmp"), f).unwrap();
            DestroyWindow(h);
        }
    }
}

unsafe extern "system" fn quiet(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_PAINT { crate::draw::paint(h); return 0; }
        DefWindowProcW(h, msg, wp, lp)
    }
}
