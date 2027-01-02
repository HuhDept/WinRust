//! Unified vertical taskbar footer geometry: side-by-side `[tray/status] | [clock]` band with overflow fallback.

use super::*;
use crate::tray::Rows;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FooterInput {
    pub bar_w: i32,
    pub pad: i32,
    pub tray_cell: i32,
    pub tray_count: usize,
    pub status: Option<VertInput>,
    pub wid_len: i32,
    pub power_count: usize,
    pub power_step: i32,
    pub clock_w: i32,
    pub clock_h: i32,
    pub clock_pad: i32,
    pub div_gap: i32,
    pub row_gap: i32,
    pub min_div_half: i32,
    pub allow_inline_clock: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FooterHit {
    Clock,
    Status(i32),
    Tray(usize),
    Power(i32),
    Widget(i32),
    Inert,
}

#[derive(Clone, Copy)]
pub(crate) struct VertFooter {
    pub top: i32,
    pub end_y: i32,
    pub top_line: (i32, i32),
    pub tray: Rows,
    pub tray_top: i32,
    pub tray_span: (i32, i32),
    pub wid_span: (i32, i32),
    pub status: VertStatus,
    pub sys_span: (i32, i32),
    pub power_span: (i32, i32),
    pub v_div: Option<RECT>,
    pub clock: Option<RECT>,
    pub clock_span: (i32, i32),
}

fn contains(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

impl VertFooter {
    pub(crate) fn compute(end_y: i32, inp: FooterInput) -> Self {
        let bar_w = inp.bar_w.max(1);
        let pad = inp.pad.max(0);
        let avail = (bar_w - 2 * pad).max(1);
        let cell = inp.tray_cell.max(1);
        let div_gap = inp.div_gap.max(0);
        let div_total = 2 * div_gap + 1;
        let row_gap = inp.row_gap.max(0);
        let wid_len = inp.wid_len.max(0);
        let clock_h = inp.clock_h.max(0);

        if inp.allow_inline_clock && inp.power_count == 0 && clock_h > 0 && inp.clock_w > 0 {
            let left_avail = avail - div_total - inp.clock_w;
            if left_avail >= cell {
                let (st_try, status_fits) = match inp.status {
                    Some(s_in) => {
                        let st = VertStatus::compute(0, VertInput { bar_w: left_avail, pad: 0, ..s_in });
                        let has_icon = s_in.has_net || s_in.has_vol || s_in.has_bat;
                        let ok = (s_in.lang_w <= 0 || s_in.lang_w <= left_avail)
                            && (!has_icon || s_in.slot <= left_avail)
                            && (!s_in.has_bat || !s_in.show_pct || s_in.pct_w <= left_avail)
                            && st.width <= left_avail
                            && st.height <= clock_h + 2 * row_gap;
                        (st, ok)
                    }
                    None => (VertStatus::empty(), true),
                };
                let tray_row_w = inp.tray_count as i32 * cell;
                let sep = inp.status.map_or(2, |s| s.sep.max(0));
                let combined_left_h = cell + if st_try.height > 0 { sep + st_try.height } else { 0 };
                let tray_in_band = status_fits
                    && wid_len == 0
                    && inp.tray_count > 0
                    && tray_row_w <= left_avail
                    && combined_left_h <= clock_h + 2 * row_gap;
                if status_fits && (tray_in_band || st_try.height > 0) {
                    let left_w = if tray_in_band { tray_row_w.max(st_try.width) } else { st_try.width };
                    let left_h = if tray_in_band { combined_left_h } else { st_try.height };
                    let band_h = left_h.max(clock_h);
                    let band_top = end_y - band_h;
                    let total_w = left_w + div_total + inp.clock_w;
                    let x0 = ((bar_w - total_w) / 2).max(pad);
                    let left_y = band_top + (band_h - left_h) / 2;

                    let div_x = x0 + left_w + div_gap;
                    let v_inset = (band_h / 6).max(2);
                    let v_div = Some(RECT {
                        left: div_x,
                        top: band_top + v_inset,
                        right: div_x + 1,
                        bottom: (band_top + band_h - v_inset).max(band_top + v_inset + 1),
                    });
                    let cx0 = div_x + 1 + div_gap;
                    let cy0 = band_top + (band_h - clock_h) / 2;
                    let clock = Some(RECT { left: cx0, top: cy0, right: cx0 + inp.clock_w, bottom: cy0 + clock_h });
                    let clock_span = (cy0, cy0 + clock_h);

                    let (status, sys_span) = if st_try.height > 0 {
                        let sy = if tray_in_band { left_y + cell + sep } else { left_y };
                        let st = VertStatus::compute(sy, VertInput { bar_w: left_w, pad: 0, ..inp.status.unwrap() }).shift_x(x0);
                        (st, (sy, sy + st.height))
                    } else {
                        (VertStatus::empty(), (band_top, band_top))
                    };

                    let band_half = (total_w / 2 - inp.min_div_half / 2).max(inp.min_div_half);
                    if tray_in_band {
                        let mid = x0 + total_w / 2;
                        return Self {
                            top: band_top,
                            end_y,
                            top_line: (mid - band_half, mid + band_half),
                            tray: Rows::in_band(x0, left_w, cell, inp.tray_count),
                            tray_top: left_y,
                            tray_span: (band_top, left_y + cell),
                            wid_span: (band_top, band_top),
                            status,
                            sys_span,
                            power_span: (band_top, band_top),
                            v_div,
                            clock,
                            clock_span,
                        };
                    }
                    let above = if wid_len > 0 || inp.tray_count > 0 { band_top - row_gap } else { band_top };
                    let wid_span = (above - wid_len, above);
                    let tray = Rows::new(bar_w, pad, cell, inp.tray_count);
                    let tray_top = wid_span.0 - tray.height();
                    let top_half = if inp.tray_count > 0 { tray.divider_half(inp.min_div_half) } else { band_half };
                    return Self {
                        top: tray_top,
                        end_y,
                        top_line: (bar_w / 2 - top_half, bar_w / 2 + top_half),
                        tray,
                        tray_top,
                        tray_span: (tray_top, wid_span.0),
                        wid_span,
                        status,
                        sys_span,
                        power_span: (band_top, band_top),
                        v_div,
                        clock,
                        clock_span,
                    };
                }
            }
        }

        // Overflow fallback: stack tray, widgets, status, power, and full-width clock vertically.
        let clock_span = (end_y - clock_h, end_y);
        let clock = (clock_h > 0).then(|| {
            let p = inp.clock_pad.clamp(0, (bar_w - 1).max(0) / 2);
            RECT { left: p, top: clock_span.0, right: (bar_w - p).max(p), bottom: clock_span.1 }
        });
        let power_span = if inp.power_count == 0 {
            (clock_span.0, clock_span.0)
        } else {
            let plen = inp.power_count as i32 * inp.power_step.max(1);
            (clock_span.0 - row_gap - plen, clock_span.0 - row_gap)
        };
        let (status, sys_span) = match inp.status {
            Some(s_in) => {
                let h = VertStatus::compute(0, s_in).height;
                let gap = if h > 0 || clock_h > 0 || inp.power_count > 0 { row_gap } else { 0 };
                let sy = power_span.0 - gap - h;
                (VertStatus::compute(sy, s_in), (sy, power_span.0 - gap))
            }
            None => (VertStatus::empty(), (power_span.0, power_span.0)),
        };
        let wid_span = (sys_span.0 - wid_len, sys_span.0);
        let tray = Rows::new(bar_w, pad, cell, inp.tray_count);
        let tray_top = wid_span.0 - tray.height();
        let half = tray.divider_half(inp.min_div_half);
        Self {
            top: tray_top,
            end_y,
            top_line: (bar_w / 2 - half, bar_w / 2 + half),
            tray,
            tray_top,
            tray_span: (tray_top, wid_span.0),
            wid_span,
            status,
            sys_span,
            power_span,
            v_div: None,
            clock,
            clock_span,
        }
    }

    pub(crate) fn hit(self, x: i32, y: i32) -> Option<FooterHit> {
        if y < self.top || y >= self.end_y {
            return None;
        }
        if self.clock.is_some_and(|r| contains(r, x, y)) {
            return Some(FooterHit::Clock);
        }
        let sh = self.status.hit(x, y);
        if sh != NONE {
            return Some(FooterHit::Status(sh));
        }
        if let Some(slot) = self.tray.hit(self.tray_top, x, y) {
            return Some(FooterHit::Tray(slot));
        }
        if y >= self.power_span.0 && y < self.power_span.1 {
            return Some(FooterHit::Power(y - self.power_span.0));
        }
        if y >= self.wid_span.0 && y < self.wid_span.1 {
            return Some(FooterHit::Widget(y - self.wid_span.0));
        }
        Some(FooterHit::Inert)
    }
}

fn can_fit_inline_clock(bar_w: i32, pad: i32, tray_cell: i32, div_gap: i32) -> bool {
    bar_w - 2 * pad - (2 * div_gap + 1) >= tray_cell + sc(52)
}

pub(crate) fn primary_footer(end_y: i32, bar_w: i32) -> Option<VertFooter> {
    if !vert() || mac_dock() || winrust_common::style::caelestia() {
        return None;
    }
    let titles = side_titles();
    let ch = clock_w();
    let (pad, tray_cell, div_gap) = (sc(6), sc(24).max(1), sc(6));
    let allow_inline_clock = can_fit_inline_clock(bar_w, pad, tray_cell, div_gap) && ch > 0 && (titles || !settings::clock_format::one_line());
    let cw = if allow_inline_clock { second::clock_width::vert_clock_cell() } else { 0 };
    Some(VertFooter::compute(end_y, FooterInput {
        bar_w,
        pad,
        tray_cell,
        tray_count: tray_count(),
        status: Some(VertStatus::live_input(bar_w)),
        wid_len: widgets::width() + argus::width(),
        power_count: power_keys().len(),
        power_step: sc(32).max(1),
        clock_w: cw,
        clock_h: ch,
        clock_pad: sc(if titles { 6 } else { crate::NARROW_PAD_X }),
        div_gap,
        row_gap: sc(4),
        min_div_half: sc(9),
        allow_inline_clock,
    }))
}

pub(crate) fn primary_footer_for_client(cr: RECT) -> Option<VertFooter> {
    if !vert() || mac_dock() || winrust_common::style::caelestia() {
        return None;
    }
    let end_y = cr.bottom - sc(6) - soda_music::width(cr.bottom);
    primary_footer(end_y, cr.right)
}

pub(crate) fn secondary_footer(end_y: i32, bar_w: i32, tray_count: usize, show_sys: bool, show_clock: bool, titles: bool) -> VertFooter {
    let ch = if show_clock { crate::paint::vert_clock_h_for(titles) } else { 0 };
    let (pad, tray_cell, div_gap) = (sc(6), sc(24).max(1), sc(6));
    let allow_inline_clock = can_fit_inline_clock(bar_w, pad, tray_cell, div_gap) && ch > 0 && (titles || !settings::clock_format::one_line());
    let cw = if allow_inline_clock { second::clock_width::vert_clock_cell() } else { 0 };
    VertFooter::compute(end_y, FooterInput {
        bar_w,
        pad,
        tray_cell,
        tray_count,
        status: show_sys.then(|| VertStatus::live_input(bar_w)),
        wid_len: 0,
        power_count: 0,
        power_step: sc(32).max(1),
        clock_w: cw,
        clock_h: ch,
        clock_pad: sc(if titles { 6 } else { crate::NARROW_PAD_X }),
        div_gap,
        row_gap: sc(4),
        min_div_half: sc(9),
        allow_inline_clock,
    })
}

#[cfg(test)]
#[path = "footer_tests.rs"]
mod tests;
