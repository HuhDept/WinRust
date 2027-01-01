//! Pure multi-column navigation button grid for vertical (Left/Right) taskbars.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NavInput {
    pub bar_w: i32,
    pub axis_len: i32,
    pub row_stop: i32,
    pub pad: i32,
    pub end_air: i32,
    pub gear_h: i32,
    pub gear_gap: i32,
    pub icon_px: i32,
    pub nav_px: i32,
    pub icon_air: i32,
    pub gap: i32,
    pub min_h: i32,
    pub compact_min_w: i32,
    pub auto_min_w: i32,
    pub auto_pad_w: i32,
    pub gap_x_wide: i32,
    pub gap_x_tight: i32,
    pub mode: SideNavMode,
    pub align_top: bool,
    pub start_corner: bool,
    pub right_edge: bool,
    pub start_first: bool,
    pub show_gear: bool,
    pub lead: &'static [i32],
    pub app_count: i32,
}

#[derive(Clone, Copy)]
pub(crate) struct VertNav {
    cells: [(i32, RECT); 6],
    len: u8,
    corner_band: Option<(i32, i32)>,
    head_band: Option<(i32, i32)>,
    right_edge: bool,
    pub(crate) x0: i32,
    pub(crate) bw: i32,
    pub(crate) apps_y0: i32,
    pub(crate) edge: bool,
}

/// Horizontal packing metrics `(max_cols, min_w, gap_x)` for `avail` px across a vertical bar.
#[allow(clippy::too_many_arguments)]
pub(crate) fn row_capacity(
    avail: i32,
    nav_px: i32,
    compact_min_w: i32,
    auto_min_w: i32,
    auto_pad_w: i32,
    gap_x_wide: i32,
    gap_x_tight: i32,
    mode: SideNavMode,
) -> Option<(usize, i32, i32)> {
    if mode == SideNavMode::Off || avail <= 0 {
        return None;
    }
    let (min_w, gap_x) = match mode {
        SideNavMode::Auto => ((nav_px + 2 * auto_pad_w).max(auto_min_w).max(1), gap_x_wide.max(0)),
        SideNavMode::Always => {
            let min_w = if nav_px <= compact_min_w { compact_min_w } else { (nav_px + 2 * gap_x_tight).max(compact_min_w) }.max(1);
            let gap_x = if avail >= 2 * min_w + gap_x_wide {
                gap_x_wide.max(0)
            } else if avail >= 2 * min_w + gap_x_tight {
                gap_x_tight.max(0)
            } else if avail > 2 * min_w {
                1
            } else {
                0
            };
            (min_w, gap_x)
        }
        SideNavMode::Off => return None,
    };
    let max_cols = ((avail + gap_x) / (min_w + gap_x)).max(1) as usize;
    (max_cols >= 2).then_some((max_cols, min_w, gap_x))
}

fn push_unique(dst: &mut [i32; 6], len: &mut usize, key: i32) {
    if *len < dst.len() && !dst[..*len].contains(&key) {
        dst[*len] = key;
        *len += 1;
    }
}

impl VertNav {
    pub(crate) fn compute(inp: NavInput) -> Option<Self> {
        let avail = inp.bar_w - 2 * inp.pad;
        let (max_cols, min_w, gap_x) = row_capacity(
            avail, inp.nav_px, inp.compact_min_w, inp.auto_min_w, inp.auto_pad_w,
            inp.gap_x_wide, inp.gap_x_tight, inp.mode,
        )?;
        let mut corner = [0i32; 6];
        let mut corner_n = 0usize;
        let mut head = [0i32; 6];
        let mut head_n = 0usize;
        if inp.align_top {
            if inp.start_corner {
                push_unique(&mut head, &mut head_n, 0);
                if inp.show_gear { push_unique(&mut head, &mut head_n, GEAR); }
                for &k in inp.lead { push_unique(&mut head, &mut head_n, k); }
            } else {
                if inp.show_gear { push_unique(&mut head, &mut head_n, GEAR); }
                if inp.start_first { push_unique(&mut head, &mut head_n, 0); }
                for &k in inp.lead { push_unique(&mut head, &mut head_n, k); }
                if !inp.start_first { push_unique(&mut head, &mut head_n, 0); }
            }
        } else if inp.start_corner {
            push_unique(&mut corner, &mut corner_n, 0);
            if inp.show_gear { push_unique(&mut corner, &mut corner_n, GEAR); }
            for &k in inp.lead { push_unique(&mut head, &mut head_n, k); }
        } else {
            if inp.show_gear { push_unique(&mut corner, &mut corner_n, GEAR); }
            if inp.start_first { push_unique(&mut head, &mut head_n, 0); }
            for &k in inp.lead { push_unique(&mut head, &mut head_n, k); }
            if !inp.start_first { push_unique(&mut head, &mut head_n, 0); }
        }
        if corner_n < 2 && head_n < 2 {
            return None;
        }
        // On a Right bar, mirror the pinned corner row so Start stays at the physical top-right screen corner.
        if inp.start_corner && inp.right_edge {
            if corner_n >= 2 {
                let first_row = corner_n.min(max_cols);
                corner[..first_row].reverse();
            } else if inp.align_top && head_n >= 2 && head[0] == 0 {
                let first_row = head_n.min(max_cols);
                head[..first_row].reverse();
            }
        }

        let single_gear = corner_n == 1 && corner[0] == GEAR;
        let corner_rows = if corner_n == 0 { 0 } else { corner_n.div_ceil(max_cols) as i32 };
        let head_rows = if head_n == 0 { 0 } else { head_n.div_ceil(max_cols) as i32 };
        let app_count = inp.app_count.max(0);
        let total_rows = (corner_rows * i32::from(!single_gear) + head_rows + app_count).max(1);
        let fixed_top = inp.pad + if single_gear { inp.gear_h + inp.gear_gap } else if corner_rows > 0 { inp.gear_gap } else { 0 };
        let room = (inp.row_stop - inp.end_air - fixed_top).max(inp.min_h);
        let bw = fit::side_cell(total_rows, room, inp.gap, inp.icon_px, inp.icon_air, inp.min_h);

        let mut cells = [(NONE, RECT::default()); 6];
        let mut len = 0usize;
        let place_grid = |cells: &mut [(i32, RECT); 6], len: &mut usize, keys: &[i32], top_y: i32| -> (i32, i32) {
            let cols = keys.len().min(max_cols);
            let max_w = (bw.max(min_w) * 5 / 4).max(min_w);
            let cell_w = ((avail - (cols as i32 - 1) * gap_x) / cols as i32).clamp(min_w, max_w);
            let cell_h = bw.min((cell_w * 5 / 4).max(inp.min_h));
            let rows = keys.len().div_ceil(cols);
            for r in 0..rows {
                let start = r * cols;
                let chunk = &keys[start..(start + cols).min(keys.len())];
                let m = chunk.len() as i32;
                let row_w = m * cell_w + (m - 1) * gap_x;
                let row_left = inp.pad + (avail - row_w) / 2;
                let ry = top_y + r as i32 * (cell_h + inp.gap);
                for (c, &k) in chunk.iter().enumerate() {
                    let left = row_left + c as i32 * (cell_w + gap_x);
                    cells[*len] = (k, RECT { left, top: ry, right: left + cell_w, bottom: ry + cell_h });
                    *len += 1;
                }
            }
            (top_y, top_y + rows as i32 * (cell_h + inp.gap) - inp.gap)
        };

        let (corner_band, left_min) = if corner_n == 1 {
            let h = if single_gear { inp.gear_h } else { bw };
            let rc = RECT { left: inp.pad, top: inp.pad, right: inp.bar_w - inp.pad, bottom: inp.pad + h };
            cells[len] = (corner[0], rc);
            len += 1;
            (Some((rc.top, rc.bottom)), rc.bottom + inp.gear_gap)
        } else if corner_n > 0 {
            let band = place_grid(&mut cells, &mut len, &corner[..corner_n], inp.pad);
            (Some(band), band.1 + inp.gear_gap)
        } else {
            (None, inp.pad)
        };

        let head_cell_h = if head_n > 0 {
            let cols = head_n.min(max_cols);
            let max_w = (bw.max(min_w) * 5 / 4).max(min_w);
            let cell_w = ((avail - (cols as i32 - 1) * gap_x) / cols as i32).clamp(min_w, max_w);
            bw.min((cell_w * 5 / 4).max(inp.min_h))
        } else {
            0
        };
        let head_h = if head_rows > 0 { head_rows * (head_cell_h + inp.gap) - inp.gap } else { 0 };
        let apps_h = if app_count > 0 { app_count * (bw + inp.gap) - inp.gap } else { 0 };
        let want_gap = if head_rows > 0 && app_count > 0 { inp.gap.max(inp.gap_x_wide) } else { 0 };
        let main_room = (inp.row_stop - inp.end_air - left_min).max(0);
        let nav_app_gap = if head_h + want_gap + apps_h <= main_room { want_gap } else if head_rows > 0 && app_count > 0 { inp.gap } else { 0 };
        let group_h = head_h + nav_app_gap + apps_h;
        let right_limit = (inp.row_stop - inp.end_air - group_h).max(left_min);
        let x0 = if inp.align_top { left_min } else { ((inp.axis_len - group_h) / 2).clamp(left_min, right_limit) };
        let head_band = if head_n > 0 { Some(place_grid(&mut cells, &mut len, &head[..head_n], x0)) } else { None };
        let apps_y0 = match head_band {
            Some((_, bottom)) => bottom + nav_app_gap,
            None => x0,
        };
        Some(Self { cells, len: len as u8, corner_band, head_band, right_edge: inp.right_edge, x0, bw, apps_y0, edge: x0 == left_min })
    }

    pub(crate) fn from_live(axis_len: i32, bar_w: i32, row_stop: i32, gap: i32) -> Option<Self> {
        if !vert() || mac_dock() || winrust_common::style::caelestia() || bar_w <= 0 {
            return None;
        }
        Self::compute(NavInput {
            bar_w, axis_len, row_stop, pad: sc(GEAR_X.0), end_air: sc(8), gear_h: sc(GEAR_X.1), gear_gap: sc(6),
            icon_px: icon_px(), nav_px: live_nav_px(), icon_air: icon_air(), gap, min_h: sc(16),
            compact_min_w: sc(24), auto_min_w: sc(34), auto_pad_w: sc(6), gap_x_wide: sc(4), gap_x_tight: sc(2),
            mode: side_nav_mode(), align_top: i18n::style::align_left(), start_corner: i18n::style::start_left(),
            right_edge: i18n::style::side() == i18n::style::Side::Right,
            start_first: opt(Opt::StartFirst) != 0, show_gear: gear_on_bar(), lead: lead_keys(),
            app_count: (primary_n() as i32 - 1).max(0),
        })
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (i32, RECT)> + '_ {
        self.cells[..self.len as usize].iter().copied()
    }

    pub(crate) fn rect_of(&self, key: i32) -> Option<RECT> {
        self.iter().find_map(|(k, r)| (k == key).then_some(r))
    }

    /// Hit-tests `(x, y)` against packed navigation bands. Returns `Some(key)` on a button hit,
    /// `Some(NONE)` in a navigation band's empty margin/gap, or `None` outside navigation bands.
    pub(crate) fn hit(&self, x: i32, y: i32, bar_w: i32, pad: i32, at_screen_top: bool) -> Option<i32> {
        let extend_top = |top: i32, is_corner: bool| top == pad && (is_corner || at_screen_top);
        let in_band = |band: Option<(i32, i32)>, is_corner: bool| -> bool {
            let Some((top, bottom)) = band else { return false };
            y >= if extend_top(top, is_corner) { 0 } else { top } && y < bottom
        };
        let on_corner = in_band(self.corner_band, true);
        if !on_corner && !in_band(self.head_band, false) {
            return None;
        }
        let mut row_min_x = i32::MAX;
        let mut row_max_x = i32::MIN;
        let mut row_first = None;
        let mut row_last = None;
        for (k, r) in self.iter() {
            let top_row = extend_top(r.top, on_corner);
            let eff_top = if top_row { 0 } else { r.top };
            if y < eff_top || y >= r.bottom {
                continue;
            }
            if x >= r.left && x < r.right {
                return Some(k);
            }
            if top_row {
                if r.left < row_min_x { row_min_x = r.left; row_first = Some(k); }
                if r.right > row_max_x { row_max_x = r.right; row_last = Some(k); }
            }
        }
        // Extend outer horizontal edges along the screen-top Fitts strip (#675), the physical screen-facing side
        // margin, or a solo full-width corner button; interior empty margins stay NONE for menus and drops.
        let top_or_solo = y < pad || (on_corner && row_first == row_last);
        if (top_or_solo || (!self.right_edge && x < pad)) && let Some(k) = row_first && x >= 0 && x < row_min_x {
            return Some(k);
        }
        if (top_or_solo || (self.right_edge && x >= bar_w - pad)) && let Some(k) = row_last && x >= row_max_x && x < bar_w {
            return Some(k);
        }
        Some(NONE)
    }
}

fn live_nav_px() -> i32 {
    let nav_opt = opt(Opt::NavigationIconPx);
    if APP_ICON_SIZES.contains(&nav_opt) {
        sc(nav_opt as i32)
    } else {
        let app = app_icon::logical(i18n::style::bar_size(), i18n::style::icon_size(), opt(Opt::AppIconPx));
        sc(app_icon::auto_navigation_px(app, i18n::style::icon_size()).max(21))
    }
}

/// Side-by-side rectangles for a 2-button navigation row (`[Start, Search]`) on a secondary vertical bar.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pair_rects(
    bar_w: i32, top: i32, bh: i32, pad: i32, nav_px: i32, min_h: i32,
    compact_min_w: i32, auto_min_w: i32, auto_pad_w: i32, gap_x_wide: i32, gap_x_tight: i32, mode: SideNavMode,
) -> Option<[RECT; 2]> {
    let avail = bar_w - 2 * pad;
    let (_, min_w, gap_x) = row_capacity(avail, nav_px, compact_min_w, auto_min_w, auto_pad_w, gap_x_wide, gap_x_tight, mode)?;
    let max_w = (bh.max(min_w) * 5 / 4).max(min_w);
    let cell_w = ((avail - gap_x) / 2).clamp(min_w, max_w);
    let cell_h = bh.min((cell_w * 5 / 4).max(min_h));
    let row_w = 2 * cell_w + gap_x;
    let left = pad + (avail - row_w) / 2;
    let y = top + (bh - cell_h) / 2;
    Some([
        RECT { left, top: y, right: left + cell_w, bottom: y + cell_h },
        RECT { left: left + cell_w + gap_x, top: y, right: left + row_w, bottom: y + cell_h },
    ])
}

pub(crate) fn side_pair_rects(bar_w: i32, top: i32, bh: i32) -> Option<[RECT; 2]> {
    if winrust_common::style::caelestia() || bar_w <= 0 {
        return None;
    }
    pair_rects(bar_w, top, bh, sc(GEAR_X.0), live_nav_px(), sc(16), sc(24), sc(34), sc(6), sc(4), sc(2), side_nav_mode())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_input(bar_w: i32, mode: SideNavMode) -> NavInput {
        NavInput {
            bar_w,
            axis_len: 1080,
            row_stop: 920,
            pad: 6,
            end_air: 8,
            gear_h: 36,
            gear_gap: 6,
            icon_px: 24,
            nav_px: 21,
            icon_air: 8,
            gap: 2,
            min_h: 16,
            compact_min_w: 24,
            auto_min_w: 34,
            auto_pad_w: 6,
            gap_x_wide: 4,
            gap_x_tight: 2,
            mode,
            align_top: false,
            start_corner: false,
            right_edge: false,
            start_first: true,
            show_gear: false,
            lead: &[SEARCH, TASKVIEW, TRASH],
            app_count: 4,
        }
    }

    #[test]
    fn wide_titled_bar_packs_four_nav_buttons_onto_one_centered_row() {
        let nav = VertNav::compute(base_input(220, SideNavMode::Auto)).unwrap();
        let items: Vec<_> = nav.iter().collect();
        assert_eq!(items.len(), 4);
        assert_eq!(items.iter().map(|&(k, _)| k).collect::<Vec<_>>(), vec![0, SEARCH, TASKVIEW, TRASH]);
        let top = items[0].1.top;
        for w in items.windows(2) {
            assert_eq!(w[0].1.top, top);
            assert_eq!(w[1].1.top, top);
            assert!(w[0].1.right < w[1].1.left);
        }
        assert!(items[0].1.left >= 6 && items[3].1.right <= 214);
        // Symmetric centering inside 6..214
        assert!(((items[0].1.left - 6) - (214 - items[3].1.right)).abs() <= 1);
        assert_eq!(nav.apps_y0, items[0].1.bottom + 4);
    }

    #[test]
    fn alignment_and_corner_modes_preserve_grouping_and_order() {
        // align_top + gear: all 5 icons pack onto one top row
        let mut inp = base_input(220, SideNavMode::Auto);
        inp.align_top = true;
        inp.show_gear = true;
        let nav = VertNav::compute(inp).unwrap();
        let keys: Vec<_> = nav.iter().map(|(k, _)| k).collect();
        assert_eq!(keys, vec![GEAR, 0, SEARCH, TASKVIEW, TRASH]);
        assert!(nav.iter().all(|(_, r)| r.top == 6 && r.left >= 6 && r.right <= 214));

        // centered + start_corner + gear: [Start, Gear] in top corner, [Search, TaskView, Trash] centered above apps
        let mut inp2 = base_input(220, SideNavMode::Auto);
        inp2.start_corner = true;
        inp2.show_gear = true;
        let nav2 = VertNav::compute(inp2).unwrap();
        let s = nav2.rect_of(0).unwrap();
        let g = nav2.rect_of(GEAR).unwrap();
        let sc = nav2.rect_of(SEARCH).unwrap();
        assert_eq!(s.top, 6);
        assert_eq!(g.top, 6);
        assert!(s.right < g.left);
        assert!(sc.top > g.bottom + 20);
        assert_eq!(nav2.rect_of(TASKVIEW).unwrap().top, sc.top);
        assert_eq!(nav2.rect_of(TRASH).unwrap().top, sc.top);

        // centered + !start_corner + !start_first: Gear in corner, [Search, TaskView, Trash, Start] centered
        let mut inp3 = base_input(220, SideNavMode::Auto);
        inp3.show_gear = true;
        inp3.start_first = false;
        let nav3 = VertNav::compute(inp3).unwrap();
        assert_eq!(nav3.rect_of(GEAR).unwrap().top, 6);
        assert!(nav3.rect_of(TRASH).unwrap().right < nav3.rect_of(0).unwrap().left);

        // centered + start_corner without gear: solo corner Start keeps full drawable width
        let mut inp4 = base_input(220, SideNavMode::Auto);
        inp4.start_corner = true;
        let nav4 = VertNav::compute(inp4).unwrap();
        let s4 = nav4.rect_of(0).unwrap();
        assert_eq!((s4.left, s4.top, s4.right), (6, 6, 214));
        assert_eq!(nav4.hit(100, 0, 220, 6, false), Some(0));
    }

    #[test]
    fn narrow_bar_respects_auto_always_and_off_and_wraps_172px_five_items() {
        // 60 px untitled: Auto stays 1-column, Always packs 2x2 grid, Off stays 1-column
        assert!(VertNav::compute(base_input(60, SideNavMode::Auto)).is_none());
        assert!(VertNav::compute(base_input(220, SideNavMode::Off)).is_none());
        assert!(VertNav::compute(base_input(48, SideNavMode::Always)).is_none());

        let compact = VertNav::compute(base_input(60, SideNavMode::Always)).unwrap();
        let r0 = compact.rect_of(0).unwrap();
        let r1 = compact.rect_of(SEARCH).unwrap();
        let r2 = compact.rect_of(TASKVIEW).unwrap();
        let r3 = compact.rect_of(TRASH).unwrap();
        assert_eq!(r0.top, r1.top);
        assert!(r0.right <= r1.left && r0.left >= 6 && r1.right <= 54);
        assert_eq!(r2.top, r3.top);
        assert!(r2.top > r0.bottom);

        // 172 px Very Small titled bar with 5 items wraps cleanly into 4 + 1 centered rows
        let mut small = base_input(172, SideNavMode::Auto);
        small.align_top = true;
        small.show_gear = true;
        let wrapped = VertNav::compute(small).unwrap();
        let rects: Vec<_> = wrapped.iter().collect();
        assert_eq!(rects.len(), 5);
        assert!(rects[..4].iter().all(|(_, r)| r.top == 6 && r.left >= 6 && r.right <= 166));
        assert!(rects[4].1.top > rects[0].1.bottom);
        assert!(((rects[4].1.left - 6) - (166 - rects[4].1.right)).abs() <= 1);
    }

    #[test]
    fn hit_testing_matches_cells_inert_margins_and_top_corner_pixels() {
        let mut inp = base_input(220, SideNavMode::Auto);
        inp.align_top = true;
        inp.lead = &[SEARCH];
        let nav = VertNav::compute(inp).unwrap();
        let r0 = nav.rect_of(0).unwrap();
        let r1 = nav.rect_of(SEARCH).unwrap();
        assert_eq!(nav.hit((r0.left + r0.right) / 2, (r0.top + r0.bottom) / 2, 220, 6, true), Some(0));
        assert_eq!(nav.hit((r1.left + r1.right) / 2, (r1.top + r1.bottom) / 2, 220, 6, true), Some(SEARCH));
        // Inter-cell gap returns Some(NONE) rather than falling through to app buttons
        assert_eq!(nav.hit(r0.right + 1, (r0.top + r0.bottom) / 2, 220, 6, true), Some(NONE));
        // Screen-edge corners and outer screen-facing margin hit top-row buttons (#675); interior margins return NONE
        assert_eq!(nav.hit(0, 0, 220, 6, true), Some(0));
        assert_eq!(nav.hit(219, 0, 220, 6, true), Some(SEARCH));
        assert_eq!(nav.hit(0, (r0.top + r0.bottom) / 2, 220, 6, true), Some(0));
        assert_eq!(nav.hit(219, (r0.top + r0.bottom) / 2, 220, 6, true), Some(NONE));
        assert_eq!(nav.hit(10, (r0.top + r0.bottom) / 2, 220, 6, true), Some(NONE));
        assert_eq!(nav.hit(210, (r0.top + r0.bottom) / 2, 220, 6, true), Some(NONE));
        assert_eq!(nav.hit(10, (r0.top + r0.bottom) / 2, 220, 6, false), Some(NONE));
        // Below nav band returns None so app buttons handle the hit
        assert_eq!(nav.hit(100, nav.apps_y0 + 5, 220, 6, true), None);

        // Right-edge bar with corner-pinned Start + Gear puts Start at the physical top-right screen corner.
        let mut r_inp = base_input(220, SideNavMode::Auto);
        r_inp.start_corner = true;
        r_inp.right_edge = true;
        r_inp.show_gear = true;
        let r_nav = VertNav::compute(r_inp).unwrap();
        let rs = r_nav.rect_of(0).unwrap();
        assert_eq!(r_nav.hit(219, 0, 220, 6, true), Some(0));
        assert_eq!(r_nav.hit(219, (rs.top + rs.bottom) / 2, 220, 6, true), Some(0));
        assert_eq!(r_nav.hit(0, 0, 220, 6, true), Some(GEAR));
        assert!(rs.left > r_nav.rect_of(GEAR).unwrap().left);
    }

    #[test]
    fn secondary_pair_packs_start_and_search_side_by_side_by_mode() {
        let wide = pair_rects(220, 100, 40, 6, 21, 16, 24, 34, 6, 4, 2, SideNavMode::Auto).unwrap();
        assert_eq!(wide[0].top, wide[1].top);
        assert!(wide[0].left >= 6 && wide[0].right < wide[1].left && wide[1].right <= 214);
        assert!(pair_rects(60, 100, 40, 6, 21, 16, 24, 34, 6, 4, 2, SideNavMode::Auto).is_none());
        let compact = pair_rects(60, 100, 40, 6, 21, 16, 24, 34, 6, 4, 2, SideNavMode::Always).unwrap();
        assert!(compact[0].left >= 6 && compact[0].right <= compact[1].left && compact[1].right <= 54);
        assert!(pair_rects(220, 100, 40, 6, 21, 16, 24, 34, 6, 4, 2, SideNavMode::Off).is_none());
    }
}
