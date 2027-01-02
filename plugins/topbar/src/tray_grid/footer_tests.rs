use super::*;

fn status_inp(bar_w: i32, has_bat: bool) -> VertInput {
    VertInput {
        bar_w, pad: 6, sep: 2, slot: 24, gap: 4, pct_w: 30, pct_h: 18, end: 2,
        lang_w: SYS_LANG_FULL, has_net: true, has_vol: true, has_bat, show_pct: true,
    }
}

fn footer_inp(bar_w: i32, tray_count: usize, has_bat: bool, clock_w: i32) -> FooterInput {
    FooterInput {
        bar_w, pad: 6, tray_cell: 24, tray_count, status: Some(status_inp(bar_w, has_bat)),
        wid_len: 0, power_count: 0, power_step: 32, clock_w, clock_h: 44,
        clock_pad: if bar_w >= 160 { 6 } else { 2 }, div_gap: 6, row_gap: 4, min_div_half: 9,
        allow_inline_clock: true,
    }
}

#[test]
fn wide_bar_packs_tray_status_and_clock_into_one_divided_band() {
    let f = VertFooter::compute(1000, footer_inp(220, 4, false, 72));
    let vd = f.v_div.expect("expected vertical divider");
    let clk = f.clock.expect("expected inline clock");
    assert_eq!(f.top, 950); // 24 (tray) + 2 + 24 (status) = 50 px total band
    assert_eq!(clk.bottom - clk.top, 44);
    assert!(f.tray.bounds(f.tray_top, 3).right + 6 <= vd.left);
    assert!(f.status.grp.unwrap().right + 6 <= vd.left);
    assert_eq!(clk.left, vd.right + 6);
    // Overlapping Y: left hits tray/status, vertical divider is inert, right hits clock.
    let t0 = f.tray.bounds(f.tray_top, 0);
    assert_eq!(f.hit(t0.left + 4, t0.top + 4), Some(FooterHit::Tray(0)));
    let lang = f.status.lang.unwrap();
    assert_eq!(f.hit(lang.left + 4, lang.top + 4), Some(FooterHit::Status(LANG)));
    let wifi = f.status.wifi.unwrap();
    assert_eq!(f.hit(wifi.left + 4, wifi.top + 4), Some(FooterHit::Status(WIFI_I)));
    assert_eq!(f.hit(vd.left, (vd.top + vd.bottom) / 2), Some(FooterHit::Inert));
    assert_eq!(f.hit(clk.left + 10, t0.top + 4), Some(FooterHit::Clock));
    assert_eq!(f.hit(clk.left + 10, lang.top + 4), Some(FooterHit::Clock));
}

#[test]
fn tray_overflow_moves_tray_above_while_keeping_status_and_clock_inline() {
    // 7 tray icons (168 px) overflow the left column, so tray wraps full-width above [Status | Clock].
    let f = VertFooter::compute(1000, footer_inp(220, 7, false, 72));
    assert!(f.v_div.is_some());
    let clk = f.clock.unwrap();
    assert!(f.tray_top + f.tray.height() < clk.top);
    assert_eq!(f.tray.height(), 24); // all 7 fit in 1 full-width 220 px row
    assert_eq!(f.hit(clk.left + 4, clk.top + 10), Some(FooterHit::Clock));
    let vol = f.status.vol.unwrap();
    assert_eq!(f.hit(vol.left + 4, vol.top + 4), Some(FooterHit::Status(VOL_I)));

    // Laptop on 220 px: 2-row [RUS / WIFI VOL BAT] sits cleanly beside the 44 px clock, tray above.
    let lap = VertFooter::compute(1000, footer_inp(220, 4, true, 72));
    assert!(lap.v_div.is_some());
    assert!(lap.status.bat_inline);
    assert_eq!(lap.status.height, 50);
    assert!(lap.tray_top + lap.tray.height() < lap.status.lang.unwrap().top);
}

#[test]
fn narrow_bar_wide_clock_and_power_buttons_fall_back_to_stacked_clock() {
    // 60 px untitled bar: clock drops below status.
    let narrow = VertFooter::compute(1000, footer_inp(60, 4, false, 72));
    assert!(narrow.v_div.is_none());
    let clk = narrow.clock.unwrap();
    assert_eq!((clk.left, clk.top, clk.right, clk.bottom), (2, 956, 58, 1000));
    assert!(narrow.status.grp.unwrap().bottom <= clk.top);

    // Wide custom/one-line clock on 220 px bar overflows left_avail -> clock drops below.
    let wide_clk = VertFooter::compute(1000, footer_inp(220, 4, false, 165));
    assert!(wide_clk.v_div.is_none());
    assert!(wide_clk.status.grp.unwrap().bottom <= wide_clk.clock.unwrap().top);

    // Power buttons present -> stacked fallback preserves power between status and clock.
    let with_pow = VertFooter::compute(1000, FooterInput { power_count: 2, ..footer_inp(220, 4, false, 72) });
    assert!(with_pow.v_div.is_none());
    assert_eq!(with_pow.power_span.1, with_pow.clock.unwrap().top - 4);
    assert!(with_pow.status.grp.unwrap().bottom <= with_pow.power_span.0);

    // Large status icon slot (TrayIconPx = 22 -> slot = 30) exceeding left_avail (26) drops to stacked fallback.
    let mut big_slot = footer_inp(172, 1, false, 121);
    big_slot.status = Some(VertInput {
        slot: 30, lang_w: 0, has_net: false, has_vol: true, has_bat: false, ..status_inp(172, false)
    });
    let squeezed = VertFooter::compute(1000, big_slot);
    assert!(squeezed.v_div.is_none());
}
