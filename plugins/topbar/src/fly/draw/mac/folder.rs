//! topbar flyouts: groups in Start's Launchpad: their tiles, the open one, and the tile in hand.
use super::*;
use crate::fly::start::launch_drag::{self, group, hand, state};
use crate::fly::start::launchpad::{ICON, two_lines};
use crate::mac::{self, wash};

/// The icon of the app at `path`, asked for when it is not loaded yet.
unsafe fn icon(path: &str) -> HICON {
    let w = wide(path);
    ICONS.with_borrow(|m| m.get(&w).copied()).unwrap_or_else(|| {
        enqueue_icon(w, sc(ICON));
        null_mut()
    })
}

/// The tile of the pinned group `i`.
pub(super) unsafe fn folder_icon(dc: HDC, at: [f32; 3], i: usize, lit: f32) {
    let Some((_, apps)) = group(i) else { return };
    let icons: Vec<HICON> = apps.iter().take(mac::SHOWN).map(|p| icon(p)).collect();
    mac::folder_tile(dc, at, lit, &icons);
}

/// The plate that grows behind the tile an app would join.
pub(super) unsafe fn ring(dc: HDC, at: RECT, since: u64) {
    let t = if winrust_common::motion::enabled() { (now_ms().saturating_sub(since) as f32 / 160.0).min(1.0) } else { 1.0 };
    if t < 1.0 {
        BUSY.set(true);
    }
    let m = (sc(9) as f32 * ease(t)) as i32;
    wash(dc, RECT { left: at.left - m, top: at.top - m, right: at.right + m, bottom: at.bottom + m }, 0.22, sc(18));
}

/// Over Start's finished picture (`bits`: `w` x `h`): the open group, then the tile in hand.
pub(in crate::fly) unsafe fn paint(dc: HDC, bits: *mut u32, (w, h): (i32, i32), [f_small, f_title]: [HFONT; 2]) {
    if is_on() {
        return card(dc, (w, h), [f_small, f_title]);
    }
    if !crate::fly::start::launchpad::on() {
        return;
    }
    if QUERY.with_borrow(|q| q.is_empty()) {
        start_card(dc, bits, (w, h), [f_small, f_title]);
    }
    let (Some((x, y)), Some((app, ..))) = (hand(), state()) else { return };
    let (s, cell) = (sc(ICON) as f32, (w - sc(36)) / 6);
    in_hand(dc, x as f32 + (cell as f32 - s) / 2.0, y as f32 + sc(9) as f32, s, &app, icon(&app));
}

/// A tile in hand: a little larger, with its shadow on what is under it.
unsafe fn in_hand(dc: HDC, x: f32, y: f32, s: f32, app: &str, ic: HICON) {
    let big = s * 1.12;
    let (x, y) = (x - (big - s) / 2.0, y - (big - s) / 2.0);
    for (m, a) in [(5.0, 0.07), (3.0, 0.09), (1.0, 0.10)] {
        let m = m * crate::display_scale();
        mac::fill_round(dc, x - m, y - m + 4.0, big + 2.0 * m, big + 2.0 * m, big * 0.24 + m, 0, a);
    }
    if let Some(i) = launch_drag::folder(app) {
        return folder_icon(dc, [x, y, big], i, 1.0);
    }
    if ic.is_null() {
        mac::fill_round(dc, x, y, big, big, big * 0.24, rgb(255, 255, 255), 0.2);
    } else {
        mac::draw_icon(dc, ic, x, y, big, 0.0);
    }
}

/// Start behind its open group, which is `p` (0..1) of the way out of its tile: dark.
unsafe fn shade(bits: *mut u32, (w, h): (i32, i32), p: f32) {
    if bits.is_null() { return; }
    let keep = (256.0 * (1.0 - if style().light() { 0.18 } else { 0.42 } * p.clamp(0.0, 1.0))) as u32;
    for px in std::slice::from_raw_parts_mut(bits, (w * h) as usize) {
        *px = *px & 0xFF00_0000 | (((*px & 0xFF_00FF) * keep) >> 8) & 0xFF_00FF | (((*px & 0xFF00) * keep) >> 8) & 0xFF00;
    }
}

/// Start's open group on its way out of its tile and back (liquid/pop).
unsafe fn start_card(dc: HDC, bits: *mut u32, (w, h): (i32, i32), fonts: [HFONT; 2]) {
    use crate::liquid::pop;
    const POP: u8 = 2;
    let (lw, lh) = card_room();
    let open = open_group_snapshot().map(|(og, _, apps)| pop::Pane { at: group_card_rect(lw, lh, apps.len()), from: og.from, corner: sc(22) });
    let Some(p) = pop::step_inner(POP, open) else { return };
    shade(bits, (w, h), p);
    let busy = pop::draw_inner(POP, bits, (w, h), || {
        if let Some(pane) = open { super::super::frost(bits, w, h, pane.at, sc(22)); }
        card(dc, (w, h), fonts);
    });
    if busy { BUSY.set(true); }
}

/// What is in the open group's pane.
unsafe fn card(dc: HDC, (w, h): (i32, i32), [f_small, f_title]: [HFONT; 2]) {
    let Some((og, name, apps)) = open_group_snapshot() else { return };
    let (lw, lh) = card_room();
    let whole = group_card_rect(lw, lh, apps.len());
    winrust_common::dwrite::begin_text_frame(dc, w, h);
    let over = OVER.get();
    let drag = PIN_DRAG.get().filter(|d| d.active);
    let title = group_title_rect(whole);
    if drag.is_none() && over == Some(Act::PinGroupTitle) {
        wash(dc, title, 0.07, sc(8));
    }
    super::super::pages::group_title(dc, title, &name, pal().bg, f_title);
    let list = lock_apps();
    let (rows, clock) = (group_visible_rows(lh, apps.len()), std::time::Instant::now());
    // the drop under the app the pointer is on, or else the arrows
    let on = if let Some(Act::PinGroupMember(j)) = over { Some(j) } else { CHOSEN.get().then_some(og.sel) };
    let on = on.filter(|_| drag.is_none()).and_then(|j| group_member_rect(whole, j, apps.len(), og.scroll_row, rows));
    drops::glide(dc, drops::Mark::Group, on.map(|rc| (RECT { left: rc.left + sc(3), top: rc.top + sc(2), right: rc.right - sc(3), bottom: rc.bottom - sc(2) }, sc(14), drops::Face::Clear)));
    let mut lifted = None;
    for (j, path) in apps.iter().enumerate() {
        let Some(rc) = group_member_rect(whole, j, apps.len(), og.scroll_row, rows) else { continue };
        if let Some(d) = drag.filter(|d| d.src == PinDragSrc::Member { group: og.idx, member: j }) {
            lifted = Some((d.cur, path));
            continue;
        }
        let (gx, gy) = tile_glide_offset(&group_member_glide_key(path), clock);
        let rc = RECT { left: rc.left + gx + sc(3), top: rc.top + gy + sc(2), right: rc.right + gx - sc(3), bottom: rc.bottom + gy - sc(2) };
        wash(dc, rc, if crate::fly::start::ctx::is_for(path) { 0.1 } else { 0.0 }, sc(14));
        let s = sc(44);
        let (x, y) = ((rc.left + rc.right - s) / 2, rc.top + sc(6));
        let (label, ic, runs) = if is_on() { mac::groups::face(path) } else { (app_name_for_path(&list, path), icon(path), false) };
        if ic.is_null() {
            wash(dc, RECT { left: x, top: y, right: x + s, bottom: y + s }, 0.06, sc(11));
        } else {
            mac::draw_icon(dc, ic, x as f32, y as f32, s as f32, 0.0);
        }
        if runs {
            let d = sc(3).max(3) as f32;
            mac::fill_round(dc, (rc.left + rc.right) as f32 / 2.0 - d / 2.0, (y + s + sc(2)) as f32, d, d, d / 2.0, pal().text, 0.7);
        }
        SelectObject(dc, f_small);
        let line = RECT { left: rc.left + sc(4), top: y + s + sc(5), right: rc.right - sc(4), bottom: rc.bottom - sc(3) };
        text(dc, &label, line, pal().text, DT_CENTER | DT_END_ELLIPSIS);
    }
    let all = apps.len().div_ceil(group_cols(apps.len())).max(1);
    if all > rows {
        // more rows than fit: a thin bar says where one is
        let (top, len) = (whole.top + sc(GROUP_TITLE_H + 4), whole.bottom - whole.top - sc(GROUP_TITLE_H + 16));
        let (bar, at) = (len * rows as i32 / all as i32, len * og.scroll_row as i32 / all as i32);
        wash(dc, RECT { left: whole.right - sc(9), top: top + at, right: whole.right - sc(5), bottom: top + at + bar }, 0.3, sc(2));
    }
    drop(list);
    winrust_common::dwrite::finish_text_frame();
    if let Some(((x, y), path)) = lifted {
        let s = sc(44) as f32;
        let ic = if is_on() { mac::groups::face(path).1 } else { icon(path) };
        in_hand(dc, x as f32 - s / 2.0, y as f32 - s / 2.0, s, path, ic);
    }
}

/// The caption under a tile, on two lines at most.
pub(super) unsafe fn name(dc: HDC, app: &str, cell: RECT, top: i32) {
    let name = RECT { left: cell.left + sc(4), right: cell.right - sc(4), top, bottom: top + sc(16) };
    let (a, b) = two_lines(app, name.right - name.left, |s| winrust_common::dwrite::measure_text(dc, s, 0, DT_SINGLELINE | DT_NOPREFIX).0);
    text(dc, &a, name, pal().text, DT_CENTER);
    if !b.is_empty() {
        text(dc, &b, RECT { top: name.bottom, bottom: name.bottom + sc(16), ..name }, pal().text, DT_CENTER);
    }
}
