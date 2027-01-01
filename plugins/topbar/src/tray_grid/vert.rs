//! Pure 2D row packing for the system status group on vertical side bars.

use super::*;

/// Scaled pixel metrics and visibility flags for vertical system status layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VertInput {
    pub bar_w: i32,
    pub pad: i32,
    pub sep: i32,
    pub slot: i32,
    pub gap: i32,
    pub pct_w: i32,
    pub pct_h: i32,
    pub end: i32,
    pub lang_w: i32,
    pub has_net: bool,
    pub has_vol: bool,
    pub has_bat: bool,
    pub show_pct: bool,
}

/// Computed client-space rectangles for vertical system status indicators.
#[derive(Clone, Copy)]
pub(crate) struct VertStatus {
    pub width: i32,
    pub height: i32,
    pub lang: Option<RECT>,
    pub grp: Option<RECT>,
    pub wifi: Option<RECT>,
    pub vol: Option<RECT>,
    pub bat: Option<RECT>,
    pub bat_icon: Option<RECT>,
    pub bat_pct: Option<RECT>,
    pub bat_inline: bool,
}

fn contains(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn union_rect(cur: Option<RECT>, add: RECT) -> RECT {
    match cur {
        Some(a) => RECT {
            left: a.left.min(add.left),
            top: a.top.min(add.top),
            right: a.right.max(add.right),
            bottom: a.bottom.max(add.bottom),
        },
        None => add,
    }
}

impl VertStatus {
    pub(crate) const fn empty() -> Self {
        Self { width: 0, height: 0, lang: None, grp: None, wifi: None, vol: None, bat: None, bat_icon: None, bat_pct: None, bat_inline: false }
    }

    pub(crate) fn shift_x(self, dx: i32) -> Self {
        if dx == 0 { return self; }
        let sh = |o: Option<RECT>| o.map(|r| RECT { left: r.left + dx, right: r.right + dx, ..r });
        Self {
            lang: sh(self.lang), grp: sh(self.grp), wifi: sh(self.wifi), vol: sh(self.vol),
            bat: sh(self.bat), bat_icon: sh(self.bat_icon), bat_pct: sh(self.bat_pct), ..self
        }
    }

    pub(crate) fn compute(top: i32, inp: VertInput) -> Self {
        let bar_w = inp.bar_w.max(1);
        let pad = inp.pad.max(0);
        let avail = (bar_w - 2 * pad).max(1);
        let row_h = inp.slot.max(1);
        let cell_w = row_h.min(avail);
        let sep = inp.sep.max(0);
        let gap = inp.gap.max(0);
        let pct_w = inp.pct_w.max(1);
        let pct_h = inp.pct_h.max(1);
        let end = inp.end.max(0);
        let lw = if inp.lang_w > 0 { inp.lang_w.min(avail) } else { 0 };
        let raw_inline_bat = row_h + gap + pct_w + end;
        let single_bat_w = if !inp.has_bat { 0 } else if inp.show_pct { raw_inline_bat } else { row_h };
        let pill_inline_w = i32::from(inp.has_net) * row_h + i32::from(inp.has_vol) * row_h + single_bat_w;
        if lw == 0 && pill_inline_w == 0 {
            return Self::empty();
        }

        let mut out = Self::empty();
        let lang_gap = if lw > 0 && pill_inline_w > 0 { sep } else { 0 };
        if row_h <= avail && lw + lang_gap + pill_inline_w <= avail {
            let total_w = lw + lang_gap + pill_inline_w;
            let x0 = (bar_w - total_w) / 2;
            if lw > 0 {
                out.lang = Some(RECT { left: x0, top, right: x0 + lw, bottom: top + row_h });
            }
            let mut x = x0 + lw + lang_gap;
            let grp_l = x;
            if inp.has_net {
                out.wifi = Some(RECT { left: x, top, right: x + row_h, bottom: top + row_h });
                x += row_h;
            }
            if inp.has_vol {
                out.vol = Some(RECT { left: x, top, right: x + row_h, bottom: top + row_h });
                x += row_h;
            }
            if inp.has_bat {
                let r = RECT { left: x, top, right: x + single_bat_w, bottom: top + row_h };
                out.bat = Some(r);
                out.bat_icon = Some(RECT { left: x, top, right: x + row_h, bottom: top + row_h });
                if inp.show_pct {
                    out.bat_pct = Some(RECT { left: x + row_h + gap, top, right: x + row_h + gap + pct_w, bottom: top + row_h });
                    out.bat_inline = true;
                }
                x += single_bat_w;
            }
            if x > grp_l {
                out.grp = Some(RECT { left: grp_l, top, right: x, bottom: top + row_h });
            }
            out.width = total_w;
            out.height = row_h;
            return out;
        }

        let mut y = top;
        let mut max_w = lw;
        if lw > 0 {
            let lx = (bar_w - lw) / 2;
            out.lang = Some(RECT { left: lx, top: y, right: lx + lw, bottom: y + row_h });
            y += row_h;
        }

        let mut items = [(NONE, 0, 0); 3];
        let mut n = 0usize;
        if inp.has_net {
            items[n] = (WIFI_I, cell_w, row_h);
            n += 1;
        }
        if inp.has_vol {
            items[n] = (VOL_I, cell_w, row_h);
            n += 1;
        }
        let bat_is_inline = inp.has_bat && inp.show_pct && raw_inline_bat <= avail;
        if inp.has_bat {
            let (bw, bh) = if !inp.show_pct {
                (cell_w, row_h)
            } else if bat_is_inline {
                (raw_inline_bat, row_h)
            } else {
                (cell_w.max(pct_w).min(avail), row_h + pct_h)
            };
            items[n] = (BAT_I, bw, bh);
            n += 1;
        }

        if n > 0 {
            if lw > 0 {
                y += sep;
            }
            let mut i = 0;
            while i < n {
                let mut rw = items[i].1;
                let rh = items[i].2;
                let mut j = i + 1;
                while j < n && items[j].2 == rh && rw + items[j].1 <= avail {
                    rw += items[j].1;
                    j += 1;
                }
                let mut x = (bar_w - rw) / 2;
                max_w = max_w.max(rw);
                out.grp = Some(union_rect(out.grp, RECT { left: x, top: y, right: x + rw, bottom: y + rh }));
                for &(key, iw, ih) in &items[i..j] {
                    let r = RECT { left: x, top: y, right: x + iw, bottom: y + ih };
                    match key {
                        WIFI_I => out.wifi = Some(r),
                        VOL_I => out.vol = Some(r),
                        BAT_I => {
                            out.bat = Some(r);
                            out.bat_inline = bat_is_inline;
                            if bat_is_inline {
                                out.bat_icon = Some(RECT { left: x, top: y, right: x + cell_w, bottom: y + row_h });
                                out.bat_pct = Some(RECT { left: x + cell_w + gap, top: y, right: x + cell_w + gap + pct_w, bottom: y + row_h });
                            } else if inp.show_pct {
                                let ic_x = x + (iw - cell_w) / 2;
                                out.bat_icon = Some(RECT { left: ic_x, top: y, right: ic_x + cell_w, bottom: y + row_h });
                                out.bat_pct = Some(RECT { left: x, top: y + row_h, right: x + iw, bottom: y + ih });
                            } else {
                                out.bat_icon = Some(r);
                            }
                        }
                        _ => {}
                    }
                    x += iw;
                }
                y += rh;
                i = j;
            }
        }
        out.width = max_w;
        out.height = y - top;
        out
    }

    pub(crate) fn live_input(bar_w: i32) -> VertInput {
        let g = metrics_for(true);
        VertInput {
            bar_w,
            pad: sc(6),
            sep: sc(2),
            slot: sc(g.slot).max(1),
            gap: sc(g.gap),
            pct_w: sc(g.pct),
            pct_h: sc(VERT_BAT_PCT_H),
            end: sc(g.end),
            lang_w: if opt(Opt::NoLang) != 0 { 0 } else { sc(g.lang) },
            has_net: opt(Opt::NoNet) == 0,
            has_vol: opt(Opt::NoSound) == 0,
            has_bat: BAT.get().0 >= 0,
            show_pct: opt(Opt::NoBatteryPct) == 0,
        }
    }

    pub(crate) fn from_live(top: i32, bar_w: i32) -> Self {
        Self::compute(top, Self::live_input(bar_w))
    }

    pub(crate) fn rect_of(self, key: i32) -> Option<RECT> {
        match key {
            LANG => self.lang,
            WIFI_I => self.wifi,
            VOL_I => self.vol,
            BAT_I => self.bat,
            _ => None,
        }
    }

    pub(crate) fn hit(self, x: i32, y: i32) -> i32 {
        if self.lang.is_some_and(|r| contains(r, x, y)) {
            return LANG;
        }
        for (k, r) in [(WIFI_I, self.wifi), (VOL_I, self.vol), (BAT_I, self.bat)] {
            if r.is_some_and(|r| contains(r, x, y)) {
                return k;
            }
        }
        // Map side wings of narrower wrapped rows inside the shared SYS_GRP hover pill to that row's nearest item.
        if self.grp.is_some_and(|g| contains(g, x, y)) {
            let mut best = (NONE, i32::MAX);
            for (k, r) in [(WIFI_I, self.wifi), (VOL_I, self.vol), (BAT_I, self.bat)] {
                if let Some(r) = r && y >= r.top && y < r.bottom {
                    let dist = if x < r.left { r.left - x } else { x - r.right + 1 };
                    if dist < best.1 {
                        best = (k, dist);
                    }
                }
            }
            return best.0;
        }
        NONE
    }
}

pub(crate) fn vert_system_height(bar_w: i32) -> i32 {
    VertStatus::from_live(0, bar_w).height
}

#[cfg(test)]
mod tests {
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
}
