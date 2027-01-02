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
#[path = "vert_tests.rs"]
mod tests;
