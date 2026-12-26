//! Start menu viewport geometry, pin grid layout, and scroll clamping.

use super::*;

pub(in crate::fly) fn start_vp_bottom() -> i32 { start_h() - foot() }
pub(super) fn start_vp_h() -> i32 { (start_vp_bottom() - list_y()).max(1) }
pub(in crate::fly) fn max_scroll_y(content_h: i32) -> i32 { (content_h - start_vp_h()).max(0) }
pub(super) fn all_grid() -> bool { crate::start_prefs::current().layout == winrust_common::startmenu::StartLayout::Grid && QUERY.with_borrow(|q| q.is_empty()) }
pub(in crate::fly) fn visible_pin_count(query_empty: bool) -> usize {
    let pin_count = if query_empty { lock_pins().items.len() } else { 0 };
    crate::start_pins::visible_pin_count_for(crate::opt(crate::Opt::NoStartPins), crate::opt(crate::Opt::StartPinnedOnly), query_empty, pin_count)
}
/// Apps listed under an expanded Start folder shift right by half a Start list icon, so the folder reads as their parent.
fn folder_indent() -> i32 { (START_LIST_ICON_PX / 2).max(1) }

// Keep the six columns aligned with Pinned and the optional All grid, even for one shortcut.
fn recent_column(w: i32, idx: usize) -> (i32, i32) {
    let pad = (w / 4).clamp(0, 12);
    let span = (w - 2 * pad).max(0);
    let edge = |i| pad + span * i as i32 / GRID_COLS as i32;
    (edge(idx), edge(idx + 1))
}

pub(super) fn recent_horizontal(cur: usize, first: usize, size: usize, right: bool) -> usize {
    if right { (cur + 1).min(first + size - 1) } else { cur.saturating_sub(1).max(first) }
}

pub(super) struct StartLayoutInput<'a> {
    pub(super) w: i32,
    pub(super) query_empty: bool,
    pub(super) pinned_only: bool,
    pub(super) grid_all: bool,
    pub(super) group_by_initial: bool,
    pub(super) pin_count: usize,
    pub(super) recent_count: usize,
    pub(super) horizontal_recent: bool,
    pub(super) app_count: usize,
    pub(super) indent: i32,
    pub(super) all_entries: &'a [all_list::AllListEntry<'a>],
}

pub(super) struct BuiltStartNodes {
    pub(super) nodes: Vec<StartNode>,
    pub(super) sections: Vec<(String, i32)>,
    pub(super) content_h: i32,
    pub(super) recent_count: usize,
    pub(super) app_count: usize,
    pub(super) grouped_grid: bool,
    pub(super) reserve_rail: bool,
    pub(super) all_cols: usize,
}

/// Pure section/node builder for Start's scrollable page in logical px relative to `list_y()`.
pub(super) fn build_start_nodes(inp: &StartLayoutInput<'_>) -> BuiltStartNodes {
    let suppress_all = inp.query_empty && inp.pinned_only;
    let grouped_list = !suppress_all && inp.query_empty && !inp.grid_all && inp.group_by_initial;
    let grouped_grid = !suppress_all && inp.query_empty && inp.grid_all && inp.group_by_initial;
    // Grouping owns a fixed rail slot for the whole initial page, including Pinned and Recent above the All list, so
    // the rail can never cover the last tile column. Typing a query, pinned-only mode, and the ungrouped grid reclaim it.
    let reserve_rail = !suppress_all && inp.query_empty && inp.group_by_initial;
    let content_w = inp.w - if reserve_rail { RAIL_RESERVED } else { 0 };
    let recent_count = if suppress_all { 0 } else { inp.recent_count };
    let app_count = if suppress_all { 0 } else { inp.app_count };
    let mut nodes = Vec::with_capacity(inp.pin_count + app_count + 32);
    let mut sections: Vec<(String, i32)> = Vec::new();
    let mut y = 0;

    if inp.query_empty && inp.pin_count > 0 {
        nodes.push(StartNode::SectionHeader {
            text: t!("Закреплённые", "Pinned", ar: "المثبتة", ja: "ピン留め済み", pt: "Fixados", zh: "已固定", cs: "Připnuto", es: "Anclados", de: "Angeheftet", fr: "Épinglés", tr: "Sabitlenenler", tw: "已釘選", ko: "고정됨", uk: "Закріплені"),
            top: y, bottom: y + START_HEADER_H,
        });
        y += START_HEADER_H;
        let cw = (content_w - 24) / GRID_COLS as i32;
        for idx in 0..inp.pin_count {
            let (c, row) = ((idx % GRID_COLS) as i32, (idx / GRID_COLS) as i32);
            nodes.push(StartNode::PinTile { idx, left: 12 + c * cw, top: y + row * PIN_H, right: 12 + (c + 1) * cw, bottom: y + (row + 1) * PIN_H });
        }
        y += inp.pin_count.div_ceil(GRID_COLS) as i32 * PIN_H;
        if !suppress_all { y += SECTION_GAP; }
    }

    if suppress_all {
        return BuiltStartNodes { nodes, sections, content_h: y, recent_count: 0, app_count: 0, grouped_grid: false, reserve_rail: false, all_cols: 0 };
    }

    if recent_count > 0 {
        nodes.push(StartNode::SectionHeader {
            text: t!("Недавние", "Recent", ar: "الأخيرة", zh: "最近使用", es: "Recientes", tw: "最近使用", uk: "Нещодавні", fr: "Récentes", de: "Zuletzt verwendet", tr: "Son kullanılanlar"),
            top: y,
            bottom: y + START_HEADER_H,
        });
        y += START_HEADER_H;
        for idx in 0..recent_count {
            let (left, right, height) = if inp.horizontal_recent {
                let (left, right) = recent_column(content_w, idx);
                (left, right, RECENT_H)
            } else {
                (12, content_w - 12, LIST_H)
            };
            nodes.push(StartNode::AppRow { idx, left, top: y, right, bottom: y + height, tile: inp.horizontal_recent });
            if !inp.horizontal_recent {
                y += height;
            }
        }
        if inp.horizontal_recent {
            y += RECENT_H;
        }
        y += SECTION_GAP;
    }

    if inp.query_empty {
        nodes.push(StartNode::SectionHeader {
            text: t!("Все", "All", ar: "الكل", ja: "すべて", pt: "Todos", zh: "全部", cs: "Vše", es: "Todo", de: "Alle", fr: "Tout", tr: "Tümü", tw: "全部", ko: "모두", uk: "Усі"),
            top: y, bottom: y + START_HEADER_H,
        });
        y += START_HEADER_H;
    }

    let all_cols = if grouped_grid {
        let mut current = String::new();
        let mut entries = Vec::with_capacity(inp.all_entries.len());
        for entry in inp.all_entries {
            if !entry.is_open_folder_child { current = all_list::letter_bucket(entry.name); }
            if current.is_empty() { current = "#".to_string(); }
            entries.push((entry.idx, current.clone()));
        }
        let (mut grid_nodes, mut grid_sections, end_y) = grouped_grid_nodes(inp.w, y, &entries);
        nodes.append(&mut grid_nodes);
        sections.append(&mut grid_sections);
        y = end_y;
        GRID_COLS
    } else if inp.grid_all {
        let cw = (inp.w - 24) / GRID_COLS as i32;
        for idx in recent_count..app_count {
            let i = idx - recent_count;
            let (c, row) = ((i % GRID_COLS) as i32, (i / GRID_COLS) as i32);
            nodes.push(StartNode::AppRow {
                idx,
                left: 12 + c * cw,
                top: y + row * GRID_H,
                right: 12 + (c + 1) * cw,
                bottom: y + (row + 1) * GRID_H,
                tile: true,
            });
        }
        y += (app_count - recent_count).div_ceil(GRID_COLS) as i32 * GRID_H;
        GRID_COLS
    } else if grouped_list {
        let mut last_bucket: Option<String> = None;
        for entry in inp.all_entries {
            let mut left = 12;
            if entry.is_open_folder_child {
                left = list_row_left(left, inp.indent, true);
            } else {
                let bucket = all_list::letter_bucket(entry.name);
                if last_bucket.as_deref() != Some(bucket.as_str()) {
                    nodes.push(StartNode::LetterHeader { label: bucket.clone(), top: y, bottom: y + LETTER_H });
                    sections.push((bucket.clone(), y));
                    y += LETTER_H;
                    last_bucket = Some(bucket);
                }
            }
            nodes.push(StartNode::AppRow { idx: entry.idx, left, top: y, right: content_w - 12, bottom: y + LIST_H, tile: false });
            y += LIST_H;
        }
        1
    } else if inp.query_empty {
        let (next_y, cols) = all_list::layout_all_list(inp.all_entries, inp.w, y, inp.indent, &mut nodes);
        y = next_y;
        cols
    } else {
        for idx in 0..app_count {
            nodes.push(StartNode::AppRow { idx, left: 12, top: y, right: inp.w - 12, bottom: y + LIST_H, tile: false });
            y += LIST_H;
        }
        1
    };

    BuiltStartNodes { nodes, sections, content_h: y, recent_count, app_count, grouped_grid, reserve_rail, all_cols }
}

/// Unified vertical layout for Start's single scrollable page in logical px relative to `list_y()`.
pub(in crate::fly) fn start_layout(w: i32) -> StartLayout {
    let prefs = crate::start_prefs::current();
    let query_empty = QUERY.with_borrow(|q| q.is_empty());
    let pinned_only = crate::start_pinned_only();
    let grid_all = all_grid();
    let pin_count = visible_pin_count(query_empty);
    let f = filtered();
    let recent_count = SEG.get().n;
    let horizontal_recent = crate::start_recent_layout() == crate::StartRecentLayout::Horizontal;
    let app_count = f.len();
    let indent = folder_indent();
    let apps = (!pinned_only && query_empty && (!grid_all || prefs.group_by_initial)).then(lock_apps);
    let open_folder = if apps.is_some() { lock_open_group().clone() } else { String::new() };
    let entries: Vec<all_list::AllListEntry<'_>> = match &apps {
        Some(apps) => f
            .iter()
            .enumerate()
            .skip(recent_count)
            .map(|(idx, &ai)| {
                let (name, child) = apps
                    .get(ai)
                    .map_or(("", false), |app| (app.name.as_str(), is_open_folder_child(app, &open_folder)));
                all_list::AllListEntry { idx, name, is_open_folder_child: child }
            })
            .collect(),
        None => Vec::new(),
    };
    let built = build_start_nodes(&StartLayoutInput {
        w, query_empty, pinned_only, grid_all, group_by_initial: prefs.group_by_initial,
        pin_count, recent_count, horizontal_recent, app_count, indent, all_entries: &entries,
    });
    let rail = if built.reserve_rail { rail_geometry(w, &built.sections, list_y(), start_vp_h()) } else { Vec::new() };
    StartLayout {
        nodes: built.nodes, filtered: f, content_h: built.content_h, pin_count, recent_count: built.recent_count,
        horizontal_recent, app_count: built.app_count, all_grid: grid_all, grouped_grid: built.grouped_grid, rail, all_cols: built.all_cols,
    }
}

pub(in crate::fly) fn start_node_rect(left: i32, top: i32, right: i32, bottom: i32, scroll_y: i32) -> RECT {
    let dy = list_y() - scroll_y;
    r(left, top + dy, right, bottom + dy)
}

pub(in crate::fly) fn clip_to_vp(rc: RECT) -> Option<RECT> {
    let top = rc.top.max(sc(list_y()));
    let bottom = rc.bottom.min(sc(start_vp_bottom()));
    if bottom > top { Some(RECT { top, bottom, ..rc }) } else { None }
}

pub(super) fn pin_tile_rect(w: i32, idx: usize) -> Option<RECT> {
    let sy = SCROLL_Y.get();
    start_layout(w).nodes.into_iter().find_map(|n| match n {
        StartNode::PinTile { idx: i, left, top, right, bottom } if i == idx => Some(start_node_rect(left, top, right, bottom, sy)),
        _ => None,
    })
}

pub(in crate::fly) fn clamp_start_scroll(w: i32) {
    if crate::start_win7() {
        let (_, total) = win7_rows();
        SCROLL_Y.set(SCROLL_Y.get().clamp(0, win7_max_scroll()));
        SEL.set(SEL.get().min(total.saturating_sub(1)));
        return;
    }
    let layout = start_layout(w);
    let max_y = max_scroll_y(layout.content_h);
    SCROLL_Y.set(SCROLL_Y.get().clamp(0, max_y));
    let total = layout.pin_count + layout.app_count;
    SEL.set(SEL.get().min(total.saturating_sub(1)));
}


#[cfg(test)]
mod recent_tiles_tests {
    use super::*;

    #[test]
    fn six_columns_fill_one_row_without_overflow_at_normal_and_narrow_widths() {
        for w in [560, 320, 185, 80] {
            let cols = (0..GRID_COLS).map(|i| recent_column(w, i)).collect::<Vec<_>>();
            assert!(cols.iter().all(|&(left, right)| 0 <= left && left < right && right <= w));
            assert!(cols.windows(2).all(|a| a[0].1 == a[1].0));
            assert_eq!(cols[0].0, w - cols[GRID_COLS - 1].1);
        }
        const { assert!(RECENT_H < 2 * LIST_H) };
    }

    #[test]
    fn horizontal_recent_navigation_stays_in_the_row_after_pins() {
        assert_eq!(recent_horizontal(3, 3, 2, false), 3);
        assert_eq!(recent_horizontal(3, 3, 2, true), 4);
        assert_eq!(recent_horizontal(4, 3, 2, true), 4);
        assert_eq!(recent_horizontal(4, 3, 2, false), 3);
        assert_eq!(recent_horizontal(0, 0, 1, true), 0);
    }

    #[test]
    fn pinned_only_omits_all_recent_and_letter_headers_while_preserving_pin_order_and_search() {
        use super::all_list::{AllListEntry, NavDir, nav_items, next_start_sel, scroll_target_for_sel};
        let entries = [
            AllListEntry { idx: 2, name: "Alpha", is_open_folder_child: false },
            AllListEntry { idx: 3, name: "Bravo", is_open_folder_child: false },
            AllListEntry { idx: 4, name: "Zed", is_open_folder_child: false },
        ];

        // Baseline: pinned_only = false includes Pinned, Recent, All, LetterHeaders, and AppRows.
        let norm = build_start_nodes(&StartLayoutInput {
            w: 560,
            query_empty: true,
            pinned_only: false,
            grid_all: false,
            group_by_initial: false,
            pin_count: 3,
            recent_count: 2,
            horizontal_recent: true,
            app_count: 5,
            indent: 12,
            all_entries: &entries,
        });
        assert_eq!((norm.recent_count, norm.app_count, norm.all_cols), (2, 5, 2));
        assert!(norm.nodes.iter().any(|n| matches!(n, StartNode::LetterHeader { .. })));
        assert!(norm.nodes.iter().any(|n| matches!(n, StartNode::AppRow { .. })));
        assert_eq!(norm.nodes.iter().filter(|n| matches!(n, StartNode::SectionHeader { .. })).count(), 3);

        // Grouped list baseline: pinned_only = false with group_by_initial = true reserves the rail and emits sections.
        let grouped = build_start_nodes(&StartLayoutInput {
            w: 560,
            query_empty: true,
            pinned_only: false,
            grid_all: false,
            group_by_initial: true,
            pin_count: 3,
            recent_count: 2,
            horizontal_recent: true,
            app_count: 5,
            indent: 12,
            all_entries: &entries,
        });
        assert_eq!((grouped.recent_count, grouped.app_count, grouped.all_cols), (2, 5, 1));
        assert!(grouped.reserve_rail && !grouped.sections.is_empty());

        // Pinned-only ON with empty query: only Pinned section header + full-width PinTiles 0..3, no rail or grouping.
        for grid_all in [false, true] {
            for group_by_initial in [false, true] {
                let po = build_start_nodes(&StartLayoutInput {
                    w: 560,
                    query_empty: true,
                    pinned_only: true,
                    grid_all,
                    group_by_initial,
                    pin_count: 3,
                    recent_count: 2,
                    horizontal_recent: true,
                    app_count: 5,
                    indent: 12,
                    all_entries: &entries,
                });
                assert_eq!((po.recent_count, po.app_count, po.all_cols), (0, 0, 0));
                assert!(!po.reserve_rail && !po.grouped_grid && po.sections.is_empty());
                assert_eq!(po.content_h, START_HEADER_H + PIN_H);
                assert!(po.nodes.iter().all(|n| !matches!(n, StartNode::AppRow { .. } | StartNode::LetterHeader { .. })));
                assert_eq!(po.nodes.iter().filter(|n| matches!(n, StartNode::SectionHeader { .. })).count(), 1);
                let pin_indices: Vec<usize> = po.nodes.iter().filter_map(|n| match *n {
                    StartNode::PinTile { idx, .. } => Some(idx),
                    _ => None,
                }).collect();
                assert_eq!(pin_indices, vec![0, 1, 2]);
                let first_tile_w = po.nodes.iter().find_map(|n| match *n {
                    StartNode::PinTile { idx: 0, left, right, .. } => Some(right - left),
                    _ => None,
                });
                assert_eq!(first_tile_w, Some((560 - 24) / GRID_COLS as i32));
            }
        }

        // Pinned-only ON with non-empty search query: search results still appear normally, pins stay hidden.
        let search = build_start_nodes(&StartLayoutInput {
            w: 560,
            query_empty: false,
            pinned_only: true,
            grid_all: false,
            group_by_initial: true,
            pin_count: 0,
            recent_count: 0,
            horizontal_recent: false,
            app_count: 3,
            indent: 12,
            all_entries: &[],
        });
        assert_eq!((search.recent_count, search.app_count, search.all_cols), (0, 3, 1));
        assert!(!search.reserve_rail && search.sections.is_empty());
        assert_eq!(search.content_h, 3 * LIST_H);
        assert!(search.nodes.iter().all(|n| matches!(n, StartNode::AppRow { tile: false, .. })));
        assert_eq!(search.nodes.len(), 3);

        // Pinned-only ON with 0 pinned items: empty nodes, zero height, navigation and scrolling never panic.
        let empty = build_start_nodes(&StartLayoutInput {
            w: 560,
            query_empty: true,
            pinned_only: true,
            grid_all: false,
            group_by_initial: true,
            pin_count: 0,
            recent_count: 2,
            horizontal_recent: false,
            app_count: 5,
            indent: 12,
            all_entries: &entries,
        });
        assert!(empty.nodes.is_empty() && empty.sections.is_empty() && !empty.reserve_rail);
        assert_eq!((empty.content_h, empty.recent_count, empty.app_count, empty.all_cols), (0, 0, 0, 0));
        let empty_nav = nav_items(&empty.nodes, 0);
        assert!(empty_nav.is_empty());
        for dir in [NavDir::Up, NavDir::Down, NavDir::Left, NavDir::Right] {
            assert_eq!(next_start_sel(&empty_nav, 0, dir, 0, 0, false, 0), None);
        }
        assert_eq!(scroll_target_for_sel(&empty.nodes, 0, 0, 0, 300, empty.content_h), 0);

        // Multi-row pinned-only navigation stays within pins and scrolls cleanly.
        let multi = build_start_nodes(&StartLayoutInput {
            w: 560,
            query_empty: true,
            pinned_only: true,
            grid_all: false,
            group_by_initial: true,
            pin_count: 8,
            recent_count: 0,
            horizontal_recent: false,
            app_count: 0,
            indent: 12,
            all_entries: &[],
        });
        assert_eq!(multi.content_h, START_HEADER_H + 2 * PIN_H);
        let nav = nav_items(&multi.nodes, 8);
        assert_eq!(nav.len(), 8);
        assert_eq!(next_start_sel(&nav, 0, NavDir::Right, 8, 0, false, 0), Some(1));
        assert_eq!(next_start_sel(&nav, 0, NavDir::Left, 8, 0, false, 0), Some(0));
        assert_eq!(next_start_sel(&nav, 1, NavDir::Down, 8, 0, false, 0), Some(7));
        assert_eq!(next_start_sel(&nav, 7, NavDir::Right, 8, 0, false, 0), Some(7));
        assert_eq!(next_start_sel(&nav, 7, NavDir::Down, 8, 0, false, 0), Some(7));
        assert_eq!(next_start_sel(&nav, 7, NavDir::Up, 8, 0, false, 0), Some(1));
        assert_eq!(scroll_target_for_sel(&multi.nodes, 8, 7, 0, 120, multi.content_h), multi.content_h - 120);
        assert_eq!(scroll_target_for_sel(&multi.nodes, 8, 0, multi.content_h - 120, 120, multi.content_h), 0);
    }
}
#[cfg(test)]
mod rail_and_group_layout_tests {
    use super::*;
    use super::super::grouped::grid_neighbor;
    use super::super::nav::navigation_origin;
    use super::super::rail::RAIL_W;

    #[test]
    fn fixed_rail_is_centred_inside_the_viewport_and_jumps_to_section_anchors() {
        let sections = vec![("#".to_string(), 10), ("A".to_string(), 40), ("B".to_string(), 90)];
        let rail = rail_geometry(560, &sections, 66, 300);
        assert_eq!(rail.len(), 3);
        assert!(rail.iter().all(|r| r.left == 526 && r.right == 548), "rail stays inside the right padding");
        assert_eq!((rail[0].top, rail[0].bottom), (183, 205));
        assert_eq!((rail[2].top, rail[2].bottom), (227, 249));
        assert_eq!(rail[0].anchor, 10); // anchors are content coordinates and remain independent of rail's fixed y
        assert_eq!(active_rail(&rail, 0, 100), Some(0));
        assert_eq!(active_rail(&rail, 0, 0), Some(0), "everything fits: the first section leads");
        assert_eq!(active_rail(&rail, 35, 100), Some(0));
        assert_eq!(active_rail(&rail, 40, 100), Some(1));
        assert_eq!(active_rail(&rail, 94, 100), Some(2));
        assert_eq!(active_rail(&rail, 100, 100), Some(2), "bottom stays on the last, possibly short, section");
        assert_eq!(rail_jump_target(&rail, 0, 100), Some(8));
        assert_eq!(rail_jump_target(&rail, 1, 100), Some(38));
        assert_eq!(rail_jump_target(&rail, 2, 100), Some(88));
        assert_eq!(rail_jump_target(&rail, 2, 30), Some(30), "short trailing section clamps to maximum scroll");
        assert_eq!(rail_jump_target(&rail, 3, 100), None);
        assert!(rail_geometry(560, &sections[..1], 66, 300).is_empty(), "one section needs no navigation");
        assert!(rail_geometry(560, &sections, 66, 0).is_empty());
    }

    #[test]
    fn large_alphabet_rail_shrinks_rows_to_remain_visible() {
        let sections: Vec<(String, i32)> = (0..27).map(|i| (i.to_string(), i * 20)).collect();
        let rail = rail_geometry(560, &sections, 66, 378);
        let h = rail[0].bottom - rail[0].top;
        assert_eq!(h, 14);
        assert!(rail.last().unwrap().bottom <= 66 + 378);
        assert!(rail.iter().all(|r| r.bottom > r.top));
        let short = rail_geometry(560, &sections, 66, 120);
        assert!(short.iter().all(|r| r.top >= 66 && r.bottom <= 66 + 120), "even a minimum-height viewport keeps every letter visible");
        assert!(short.iter().all(|r| r.bottom > r.top));
    }

    #[test]
    fn first_arrow_picks_an_end_and_only_a_prior_keyboard_choice_resumes_from_sel() {
        assert_eq!(navigation_origin(false, 0, 5, VK_DOWN as usize), 0);
        assert_eq!(navigation_origin(false, 0, 5, VK_RIGHT as usize), 0);
        assert_eq!(navigation_origin(false, 0, 5, VK_UP as usize), 4);
        assert_eq!(navigation_origin(false, 0, 5, VK_LEFT as usize), 4);
        assert_eq!(navigation_origin(true, 2, 5, VK_DOWN as usize), 2);
        assert_eq!(navigation_origin(true, 9, 5, VK_UP as usize), 4, "stale index is clamped after the list shrinks");
    }

    #[test]
    fn plain_list_rows_keep_the_same_folder_child_indent_as_grouped_rows() {
        let indent = 16;
        let parent = list_row_left(12, indent, false);
        let child = list_row_left(12, indent, true);
        assert_eq!(parent, 12);
        assert_eq!(child, 28);
        assert_eq!(child - parent, indent, "expanded children retain the half-icon hierarchy without letter headings");
        assert_eq!(list_row_left(12, -4, true), 12, "a negative indent can never push rows outside the panel");
    }

    #[test]
    fn grouped_grid_starts_each_bucket_on_a_new_row_and_reserves_the_rail() {
        let mut entries: Vec<(usize, String)> = vec![(0, "#".to_string()), (1, "#".to_string())];
        entries.extend((2..=9).map(|i| (i, "A".to_string())));
        entries.push((10, "B".to_string()));
        let (nodes, sections, end_y) = grouped_grid_nodes(560, 0, &entries);
        assert_eq!(end_y, 400);
        assert_eq!(sections, vec![("#".to_string(), 0), ("A".to_string(), 106), ("B".to_string(), 294)]);
        let headers: Vec<(String, i32, i32)> = nodes.iter().filter_map(|n| match n {
            StartNode::LetterHeader { label, top, bottom } => Some((label.clone(), *top, *bottom)), _ => None,
        }).collect();
        assert_eq!(headers, vec![("#".to_string(), 0, 24), ("A".to_string(), 106, 130), ("B".to_string(), 294, 318)]);
        let tiles: Vec<(usize, i32, i32, i32, i32)> = nodes.iter().filter_map(|n| match *n {
            StartNode::AppRow { idx, left, top, right, bottom, tile: true } => Some((idx, left, top, right, bottom)), _ => None,
        }).collect();
        assert_eq!(tiles.len(), entries.len());
        assert_eq!(tiles[0], (0, 12, 24, 97, 106));
        assert_eq!(tiles[1], (1, 97, 24, 182, 106));
        assert_eq!(tiles[2], (2, 12, 130, 97, 212), "A starts at the first column under its own heading");
        assert_eq!(tiles[7], (7, 437, 130, 522, 212), "six tiles in the first A row");
        assert_eq!(tiles[8], (8, 12, 212, 97, 294), "the seventh A tile wraps to a fresh row");
        assert_eq!(tiles[9], (9, 97, 212, 182, 294));
        assert_eq!(tiles[10], (10, 12, 318, 97, 400), "B starts a new row instead of filling A's trailing four blanks");
        let rail_left = 560 - 12 - RAIL_W;
        assert!(tiles.iter().all(|t| t.1 >= 12 && t.3 <= rail_left - 4), "tiles never sit under the fixed rail");
        let empty: Vec<(usize, String)> = Vec::new();
        let (empty_nodes, empty_sections, empty_y) = grouped_grid_nodes(560, 77, &empty);
        assert!(empty_nodes.is_empty() && empty_sections.is_empty() && empty_y == 77);
    }

    #[test]
    fn grouped_grid_arrow_keys_respect_headers_and_short_rows() {
        let entries: Vec<(usize, String)> = (0usize..=10).map(|i| (i, if i < 2 { "#" } else if i == 10 { "B" } else { "A" }.to_string())).collect();
        let (nodes, _, content_h) = grouped_grid_nodes(560, 0, &entries);
        let layout = StartLayout { nodes, filtered: (0..11).collect(), content_h, pin_count: 0, recent_count: 0, horizontal_recent: false, app_count: 11, all_grid: true, grouped_grid: true, rail: Vec::new(), all_cols: GRID_COLS };
        let left = VK_LEFT as usize;
        let right = VK_RIGHT as usize;
        let up = VK_UP as usize;
        let down = VK_DOWN as usize;
        assert_eq!(grid_neighbor(&layout, 7, right), None, "right at the end of a short group does not fall into the next group's first tile");
        assert_eq!(grid_neighbor(&layout, 8, left), None);
        assert_eq!(grid_neighbor(&layout, 1, right), None, "a short # row does not wrap onto the A heading's tile");
        assert_eq!(grid_neighbor(&layout, 8, right), Some(9));
        assert_eq!(grid_neighbor(&layout, 9, left), Some(8));
        assert_eq!(grid_neighbor(&layout, 8, up), Some(2), "same column in the previous visual row");
        assert_eq!(grid_neighbor(&layout, 2, down), Some(8));
        assert_eq!(grid_neighbor(&layout, 9, down), Some(10), "down reaches a single-tile group below");
        assert_eq!(grid_neighbor(&layout, 10, up), Some(8), "up prefers the closest column in the preceding row");
        assert_eq!(grid_neighbor(&layout, 0, up), None);
        assert_eq!(grid_neighbor(&layout, 10, down), None);
    }
}