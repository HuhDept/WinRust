use super::*;

fn base_input(bar_w: i32) -> VertInput {
    VertInput {
        bar_w,
        pad: 6,
        sep: 2,
        slot: 24,
        gap: 4,
        pct_w: 30,
        pct_h: 18,
        end: 2,
        lang_w: SYS_LANG_FULL,
        has_net: true,
        has_vol: true,
        has_bat: false,
        show_pct: true,
    }
}

#[test]
fn wide_titled_bars_pack_all_controls_onto_one_row() {
    for bar_w in [172, 196, 220, 252] {
        for has_bat in [false, true] {
            let st = VertStatus::compute(100, VertInput { has_bat, ..base_input(bar_w) });
            assert_eq!(st.height, 24, "bar_w={bar_w} has_bat={has_bat}");
            let lang = st.lang.unwrap();
            let grp = st.grp.unwrap();
            assert_eq!((lang.top, lang.bottom), (100, 124));
            assert_eq!((grp.top, grp.bottom), (100, 124));
            assert_eq!(grp.left, lang.right + 2);
            assert!(lang.left >= 6 && grp.right <= bar_w - 6);
            assert_eq!(st.hit(lang.left - 1, 112), NONE);
            assert_eq!(st.hit(lang.right, 112), NONE); // 2 px separator
            assert_eq!(st.hit(grp.right, 112), NONE);
            for (key, rect) in [(LANG, st.lang), (WIFI_I, st.wifi), (VOL_I, st.vol), (BAT_I, st.bat)] {
                if let Some(r) = rect {
                    assert_eq!(st.hit(r.left, r.top), key);
                    assert_eq!(st.hit(r.right - 1, r.bottom - 1), key);
                }
            }
            if has_bat {
                assert!(st.bat_inline);
                assert!(st.bat_pct.is_some());
            }
        }
    }
}

fn bounds(r: Option<RECT>) -> (i32, i32, i32, i32) {
    let r = r.unwrap();
    (r.left, r.top, r.right, r.bottom)
}

#[test]
fn narrow_untitled_bars_pack_wifi_and_volume_side_by_side_and_keep_grp_clickable() {
    // 60 px desktop bar: LANG on row 0 (24 px), [WIFI][VOL] side-by-side on row 1 (48x24).
    let desk = VertStatus::compute(200, base_input(60));
    assert_eq!(desk.height, 24 + 2 + 24);
    assert_eq!(bounds(desk.lang), (9, 200, 51, 224));
    assert_eq!(bounds(desk.wifi), (6, 226, 30, 250));
    assert_eq!(bounds(desk.vol), (30, 226, 54, 250));
    assert_eq!(bounds(desk.grp), (6, 226, 54, 250));
    assert_eq!(desk.hit(29, 238), WIFI_I);
    assert_eq!(desk.hit(30, 238), VOL_I);
    assert_eq!(desk.hit(30, 224), NONE); // 2 px separator between LANG and SYS_GRP

    // 60 px laptop bar: stacked BAT on row 2; side wings inside grp resolve to BAT_I.
    let lap = VertStatus::compute(200, VertInput { has_bat: true, ..base_input(60) });
    assert_eq!(lap.height, 24 + 2 + 24 + 42);
    assert!(!lap.bat_inline);
    let grp = lap.grp.unwrap();
    assert_eq!((grp.left, grp.top, grp.right, grp.bottom), (6, 226, 54, 292));
    let bat = lap.bat.unwrap();
    assert_eq!((bat.left, bat.top, bat.right, bat.bottom), (15, 250, 45, 292));
    for y in grp.top..grp.bottom {
        for x in grp.left..grp.right {
            assert_ne!(lap.hit(x, y), NONE, "dead pixel inside grp at ({x}, {y})");
        }
    }
    assert_eq!(lap.hit(grp.left, bat.top + 10), BAT_I);
    assert_eq!(lap.hit(grp.right - 1, bat.bottom - 1), BAT_I);

    // 68 px laptop bar with compact pct_w fits inline battery on row 2 (saves 18 px vs stacked).
    let wide_narrow = VertStatus::compute(200, VertInput { has_bat: true, pct_w: 24, ..base_input(68) });
    assert!(wide_narrow.bat_inline);
    assert_eq!(wide_narrow.height, 24 + 2 + 24 + 24);
}

#[test]
fn narrowest_bars_large_icons_hidden_items_and_degenerate_widths_stay_valid() {
    // 48 px bar (avail = 36): LANG clamps to 36x24, WIFI and VOL stack 1-per-row at 24x24.
    let tiny = VertStatus::compute(50, base_input(48));
    assert_eq!(bounds(tiny.lang), (6, 50, 42, 74));
    assert_eq!(tiny.height, 24 + 2 + 24 + 24);

    // Larger TrayIconPx (slot = 28) wraps cleanly to 1 column on a 60 px bar (avail = 48 < 56).
    let big_icons = VertStatus::compute(50, VertInput { slot: 28, ..base_input(60) });
    assert_eq!(big_icons.height, 28 + 2 + 28 + 28);

    // Hidden LANG on 60 px desktop bar puts [WIFI][VOL] on one 24 px row.
    let no_lang = VertStatus::compute(50, VertInput { lang_w: 0, ..base_input(60) });
    assert!(no_lang.lang.is_none());
    assert_eq!(no_lang.height, 24);
    assert_eq!(no_lang.hit(10, 60), WIFI_I);
    assert_eq!(no_lang.hit(40, 60), VOL_I);

    // Everything hidden: zero height and all rects None.
    let empty = VertStatus::compute(50, VertInput { lang_w: 0, has_net: false, has_vol: false, ..base_input(60) });
    assert_eq!(empty.height, 0);
    assert!(empty.grp.is_none());
    assert_eq!(empty.hit(30, 50), NONE);

    // Degenerate tiny widths never panic or emit inverted rects.
    for w in [0, 1, 8, 12, 16, 20] {
        let st = VertStatus::compute(10, VertInput { has_bat: true, ..base_input(w) });
        assert!(st.height > 0);
        for r in [st.lang, st.grp, st.wifi, st.vol, st.bat, st.bat_icon, st.bat_pct].into_iter().flatten() {
            assert!(r.right > r.left && r.bottom > r.top, "w={w}: invalid rect ({}, {}, {}, {})", r.left, r.top, r.right, r.bottom);
        }
    }
}
