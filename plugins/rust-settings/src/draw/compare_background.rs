use super::*;

#[test]
#[ignore = "offscreen timing harness, no system settings changed"]
fn profile_wheel() {
    use windows_sys::Win32::Graphics::GdiPlus::{GdiplusShutdown, GdiplusStartup, GdiplusStartupInput};
    unsafe {
        let (mut token, mut input): (usize, GdiplusStartupInput) = std::mem::zeroed();
        input.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
        let rc = RECT { right: 2560, bottom: 1528, ..RECT::default() };
        let dc = CreateCompatibleDC(null_mut());
        let (bmp, bits) = glass::dib(dc, rc.right, rc.bottom).unwrap();
        let old = SelectObject(dc, bmp as _);
        let mut a = App { page: NET_PAGE, dpi: 144, ..App::default() };
        a.pages.resize_with(NET_PAGE + 1, || Page { title: String::from("Network"), rows: Vec::new() });
        a.pages[NET_PAGE].rows = (0..60).map(|i| if i % 5 == 0 { Row::Header(format!("Adapter {i}")) } else { Row::Info(format!("Setting {i}"), "Automatic (DHCP)".into()) }).collect();
        APP.set(a);
        fx::FX.with_borrow_mut(|f| f.ready());
        let band = ScrollArea::new(rc.right, rc.bottom, 144);
        let mut samples = Vec::new();
        for n in 0..110 {
            APP.with_borrow_mut(|a| a.scroll = if n < 55 { (n + 1) * 4 } else { (110 - n) * 4 });
            let start = std::time::Instant::now();
            let (_, _, ok) = render(null_mut(), dc, rc, false, true, band);
            assert!(ok);
            GdiFlush();
            if n >= 10 { samples.push(start.elapsed().as_secs_f64() * 1000.0); }
        }
        samples.sort_by(f64::total_cmp);
        eprintln!("offscreen median {:.3}ms p95 {:.3}ms max {:.3}ms", samples[49], samples[94], samples[99]);
        let area = band.unwrap();
        let snapshot = || std::slice::from_raw_parts(bits, 2560 * 1528).to_vec();
        let t = theme();
        let row = area.rows;
        let view = RECT { right: 2560, ..row };
        for pos in [1, 150, 255, 256, 511, 713, 128, 0] {
            glass::backdrop(dc, 2560, 1528, &t, 144);
            APP.with_borrow(|a| assert!(wheel::composite(dc, area, a, pos, t)));
            GdiFlush();
            let fast = snapshot();
            glass::backdrop(dc, 2560, 1528, &t, 144);
            let mut ink = Ink::new(view, 1.0);
            APP.with_borrow(|a| {
                paint_rows(dc, a, t, view, pos, None, &mut ink);
                ink.flush(dc, row, a.dpi, &a.fonts);
            });
            GdiFlush();
            let pixels = snapshot();
            let (mut gap, mut card, mut errors, mut count) = (0, 0, 0, 0);
            for y in row.top..row.bottom {
                for x in (row.left..row.right).step_by(7) {
                    let i = (y * 2560 + x) as usize;
                    let delta = [0, 8, 16].map(|s| ((fast[i] >> s) & 255u32).abs_diff((pixels[i] >> s) & 255u32)).into_iter().max().unwrap();
                    if x == row.left + 7 { gap = gap.max(delta); }
                    if x == row.left + 658 { card = card.max(delta); }
                    errors += usize::from(delta > 4);
                    count += 1;
                }
            }
            assert_eq!(gap, 0);
            assert!(card <= 2);
            eprintln!("pos={pos} gap={gap} center={card} different>4={errors}/{count}");
        }
        SelectObject(dc, old);
        DeleteObject(bmp as _);
        DeleteDC(dc);
        GdiplusShutdown(token);
    }
}
