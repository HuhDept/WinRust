//! Pin tile drag tracking, live reorder animation, and tile glide interpolation.

use super::*;
use super::group::pt_in_rect;
use super::layout::pin_slot_rect;

pub(super) const PIN_REORDER_DWELL_MS: u32 = 150;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReorderDwell {
    Idle,
    Disarm,
    Arm(u32),
    KeepWaiting,
    Commit(usize),
}

pub(super) fn evaluate_reorder_dwell(
    pending: &mut Option<(usize, std::time::Instant)>,
    candidate: Option<usize>,
    immediate: bool,
    timer_armed: bool,
    now: std::time::Instant,
) -> ReorderDwell {
    let Some(to) = candidate else {
        return if pending.take().is_some() { ReorderDwell::Disarm } else { ReorderDwell::Idle };
    };
    if immediate {
        *pending = None;
        return ReorderDwell::Commit(to);
    }
    let dwell = std::time::Duration::from_millis(u64::from(PIN_REORDER_DWELL_MS));
    match *pending {
        Some((prev, since)) if prev == to => {
            let elapsed = now.saturating_duration_since(since);
            if elapsed >= dwell {
                *pending = None;
                ReorderDwell::Commit(to)
            } else if timer_armed {
                ReorderDwell::KeepWaiting
            } else {
                let rem = (dwell - elapsed).as_millis().clamp(1, u128::from(PIN_REORDER_DWELL_MS)) as u32;
                ReorderDwell::Arm(rem)
            }
        }
        _ => {
            *pending = Some((to, now));
            ReorderDwell::Arm(PIN_REORDER_DWELL_MS)
        }
    }
}

pub(super) unsafe fn kill_pin_reorder_timer(hw: HWND) {
    if !hw.is_null() {
        KillTimer(hw, PIN_REORDER_TIMER_ID);
    }
}

pub(in crate::fly) fn drag_crossed(down: (i32, i32), cur: (i32, i32), system: Option<(i32, i32)>) -> bool {
    let (dx, dy) = (cur.0 - down.0, cur.1 - down.1);
    if let Some((x, y)) = system {
        return dx.abs() >= x || dy.abs() >= y;
    }
    let lim = sc(6);
    dx * dx + dy * dy >= lim * lim
}

pub(in crate::fly) fn mac_fav_tile_rect(w: i32, j: usize) -> RECT {
    let tw = (w - 32) / FAV_N as i32;
    let (c, top) = ((j % FAV_N) as i32, fav_y() + FAV_ROW * (j / FAV_N) as i32);
    r(16 + tw * c, top + 2, 16 + tw * (c + 1), top + FAV_H - 8)
}

pub(super) fn mac_fav_pin_index_in(layout: &crate::start_pins::PinLayout, path: &str) -> Option<usize> {
    layout.items.iter().position(|item| match item {
        crate::start_pins::StartItem::App(p) => same_start_app(p, path),
        crate::start_pins::StartItem::Group { .. } => false,
    })
}

pub(in crate::fly) fn mac_fav_pin_index(ai: usize) -> Option<usize> {
    let path = lock_apps().get(ai)?.path_str.clone();
    let layout = lock_pins();
    mac_fav_pin_index_in(&layout, &path)
}

pub(super) fn win7_pin_drop_target(pin_n: usize, sy: i32, h: i32, pt: (i32, i32)) -> Option<usize> {
    for i in 0..pin_n {
        if let Some(rc) = win7::row_clip(win7::left_row(i, sy), h)
            && pt_in_rect(rc, pt.0, pt.1) {
                return Some(i);
            }
    }
    None
}

pub(super) fn mac_fav_drop_target(w: i32, pt: (i32, i32)) -> Option<usize> {
    let favs = favorites();
    let target_ai = favs.iter().enumerate().find_map(|(j, &ai)| {
        pt_in_rect(mac_fav_tile_rect(w, j), pt.0, pt.1).then_some(ai)
    })?;
    mac_fav_pin_index(target_ai)
}

pub(super) fn top_drop_hit(pin_layout: &crate::start_pins::PinLayout, w: i32, from: usize, pt: (i32, i32)) -> Option<(usize, crate::start_pins::DropAction, RECT)> {
    if pt.1 < sc(list_y()) || pt.1 >= sc(start_vp_bottom()) {
        return None;
    }
    let dragged_is_group = matches!(pin_layout.items.get(from), Some(crate::start_pins::StartItem::Group { .. }));
    let sy = SCROLL_Y.get();
    for idx in 0..pin_layout.items.len() {
        let rc = pin_slot_rect(w, idx, sy);
        if pt_in_rect(rc, pt.0, pt.1) {
            let action = crate::start_pins::classify_drop(dragged_is_group, from, idx, pt.0 - rc.left, rc.right - rc.left);
            return Some((idx, action, rc));
        }
    }
    None
}

pub(in crate::fly) fn clear_tile_glide() {
    TILE_GLIDE.with_borrow_mut(HashMap::clear);
}

pub(in crate::fly) fn pin_item_glide_key(item: &crate::start_pins::StartItem) -> String {
    match item {
        crate::start_pins::StartItem::App(p) => format!("a:{}", p.to_lowercase()),
        crate::start_pins::StartItem::Group { name, apps } => {
            format!("g:{}:{}", name, apps.first().map(|s| s.to_lowercase()).unwrap_or_default())
        }
    }
}

pub(in crate::fly) fn group_member_glide_key(path: &str) -> String {
    format!("m:{}", path.to_lowercase())
}

pub(super) fn tile_glide_current(key: &str, now: std::time::Instant) -> (f32, f32) {
    TILE_GLIDE.with_borrow(|m| {
        let Some(&(dx, dy, t0)) = m.get(key) else { return (0.0, 0.0) };
        let elapsed = now.saturating_duration_since(t0).as_secs_f32() * 1000.0;
        if elapsed >= TILE_GLIDE_MS {
            return (0.0, 0.0);
        }
        let rem = 1.0 - ease(elapsed / TILE_GLIDE_MS);
        (dx * rem, dy * rem)
    })
}

pub(in crate::fly) fn tile_glide_offset(key: &str, now: std::time::Instant) -> (i32, i32) {
    let (off, active) = TILE_GLIDE.with_borrow_mut(|m| {
        let Some(&(dx, dy, t0)) = m.get(key) else { return ((0, 0), false) };
        let elapsed = now.saturating_duration_since(t0).as_secs_f32() * 1000.0;
        if elapsed >= TILE_GLIDE_MS {
            m.remove(key);
            return ((0, 0), false);
        }
        let rem = 1.0 - ease(elapsed / TILE_GLIDE_MS);
        (((dx * rem).round() as i32, (dy * rem).round() as i32), true)
    });
    if active {
        BUSY.set(true);
    }
    off
}

/// Shared diff helper that seeds `TILE_GLIDE` offsets from previous visual positions to new slot origins.
pub(super) fn seed_tile_glide(old_pos: &[(String, f32, f32)], new_slots: impl Iterator<Item = (String, i32, i32)>, now: std::time::Instant) {
    let old_map: HashMap<&str, (f32, f32)> = old_pos.iter().map(|(k, x, y)| (k.as_str(), (*x, *y))).collect();
    TILE_GLIDE.with_borrow_mut(|m| {
        for (key, nx, ny) in new_slots {
            if let Some(&(ox, oy)) = old_map.get(key.as_str()) {
                let (dx, dy) = (ox - nx as f32, oy - ny as f32);
                if dx.abs() > 0.5 || dy.abs() > 0.5 {
                    m.insert(key, (dx, dy, now));
                } else {
                    m.remove(&key);
                }
            }
        }
    });
}

/// Safely cancels any active pin drag, releasing mouse capture and persisting dirty reorders.
pub(in crate::fly) unsafe fn cancel_pin_drag(hw: HWND, release_capture: bool) {
    kill_pin_reorder_timer(hw);
    if let Some(d) = PIN_DRAG.take() {
        if release_capture && d.active {
            ReleaseCapture();
        }
        if d.dirty {
            let layout = lock_pins();
            save_pins(&layout);
        }
    }
    clear_tile_glide();
}

pub(in crate::fly) fn sync_start_after_pin_change(empty_now: bool) {
    if empty_now {
        unsafe {
            close_pin_group(FH.get(), false);
            cancel_pin_drag(FH.get(), true);
        }
    } else if let Some(og) = OPEN_PIN_GROUP.get() {
        let still_group = matches!(lock_pins().items.get(og.idx), Some(crate::start_pins::StartItem::Group { .. }));
        if !still_group {
            unsafe { close_pin_group(FH.get(), false) };
        }
    }
    clamp_start_scroll(size(Kind::Start).0);
}

pub(in crate::fly) unsafe fn live_pin_drag(hw: HWND, d: &mut PinDrag) {
    live_pin_drag_step(hw, d, true);
}

pub(in crate::fly) unsafe fn on_pin_reorder_timer(hw: HWND) {
    kill_pin_reorder_timer(hw);
    let Some(mut d) = PIN_DRAG.get() else { return };
    if !d.active {
        return;
    }
    let changed = live_pin_drag_step(hw, &mut d, false);
    PIN_DRAG.set(Some(d));
    if changed {
        InvalidateRect(hw, null(), 0);
    }
}

unsafe fn live_pin_drag_step(hw: HWND, d: &mut PinDrag, timer_armed: bool) -> bool {
    let (fw, h) = size(Kind::Start);
    let w = phone::content_w(fw);
    match d.src {
        PinDragSrc::Top(from) => {
            if crate::start_win7() {
                let mut layout = lock_pins();
                let Some(to) = win7_pin_drop_target(layout.items.len(), SCROLL_Y.get(), h, d.cur) else {
                    return false;
                };
                if to == from || !layout.reorder_top(from, to) {
                    return false;
                }
                d.src = PinDragSrc::Top(to);
                d.dirty = true;
                SEL.set(to);
                PINNED_GEN.set(PINNED_GEN.get().wrapping_add(1));
                return true;
            }
            let mut layout = lock_pins();
            let dragged_is_group = matches!(layout.items.get(from), Some(crate::start_pins::StartItem::Group { .. }));
            let candidate = match top_drop_hit(&layout, w, from, d.cur) {
                Some((_, crate::start_pins::DropAction::Reorder(to), _)) if to != from => Some(to),
                _ => None,
            };
            let now = std::time::Instant::now();
            let to = match evaluate_reorder_dwell(&mut d.pending_reorder, candidate, dragged_is_group, timer_armed, now) {
                ReorderDwell::Disarm => {
                    kill_pin_reorder_timer(hw);
                    return false;
                }
                ReorderDwell::Idle | ReorderDwell::KeepWaiting => return false,
                ReorderDwell::Arm(ms) => {
                    if !hw.is_null() {
                        SetTimer(hw, PIN_REORDER_TIMER_ID, ms, None);
                    }
                    return false;
                }
                ReorderDwell::Commit(to) => {
                    kill_pin_reorder_timer(hw);
                    to
                }
            };
            let sy = SCROLL_Y.get();
            let slot_xy = |idx: usize| -> (i32, i32) {
                let rc = pin_slot_rect(w, idx, sy);
                (rc.left, rc.top)
            };
            let old_pos: Vec<(String, f32, f32)> = layout.items.iter().enumerate().map(|(i, item)| {
                let key = pin_item_glide_key(item);
                let (bx, by) = slot_xy(i);
                let (gx, gy) = tile_glide_current(&key, now);
                (key, bx as f32 + gx, by as f32 + gy)
            }).collect();
            if !layout.reorder_top(from, to) {
                return false;
            }
            d.src = PinDragSrc::Top(to);
            d.dirty = true;
            PINNED_GEN.set(PINNED_GEN.get().wrapping_add(1));
            seed_tile_glide(
                &old_pos,
                layout.items.iter().enumerate().filter(|&(i, _)| i != to).map(|(i, item)| {
                    let (nx, ny) = slot_xy(i);
                    (pin_item_glide_key(item), nx, ny)
                }),
                now,
            );
            true
        }
        PinDragSrc::Member { group, member } => {
            let scroll_row = OPEN_PIN_GROUP.get().map_or(0, |og| og.scroll_row);
            let mut layout = lock_pins();
            let member_count = match layout.items.get(group) {
                Some(crate::start_pins::StartItem::Group { apps, .. }) => apps.len(),
                _ => return false,
            };
            if member_count == 0 {
                return false;
            }
            let vis_rows = group_visible_rows(h, member_count);
            let card = group_card_rect(w, h, member_count);
            if !pt_in_rect(card, d.cur.0, d.cur.1) {
                return false;
            }
            let mut to = None;
            for j in 0..member_count {
                if let Some(mrc) = group_member_rect(card, j, scroll_row, vis_rows)
                    && pt_in_rect(mrc, d.cur.0, d.cur.1) {
                        to = Some(crate::start_pins::reorder_index(member, j, d.cur.0 - mrc.left, mrc.right - mrc.left));
                        break;
                    }
            }
            let Some(to) = to else { return false };
            if to == member {
                return false;
            }
            let now = std::time::Instant::now();
            let old_pos: Vec<(String, f32, f32)> = match layout.items.get(group) {
                Some(crate::start_pins::StartItem::Group { apps, .. }) => apps.iter().enumerate().filter_map(|(j, path)| {
                    let mrc = group_member_rect(card, j, scroll_row, vis_rows)?;
                    let key = group_member_glide_key(path);
                    let (gx, gy) = tile_glide_current(&key, now);
                    Some((key, mrc.left as f32 + gx, mrc.top as f32 + gy))
                }).collect(),
                _ => return false,
            };
            if !layout.reorder_in_group(group, member, to) {
                return false;
            }
            d.src = PinDragSrc::Member { group, member: to };
            d.dirty = true;
            PINNED_GEN.set(PINNED_GEN.get().wrapping_add(1));
            if let Some(crate::start_pins::StartItem::Group { apps, .. }) = layout.items.get(group) {
                seed_tile_glide(
                    &old_pos,
                    apps.iter().enumerate().filter(|&(j, _)| j != to).filter_map(|(j, path)| {
                        let mrc = group_member_rect(card, j, scroll_row, vis_rows)?;
                        Some((group_member_glide_key(path), mrc.left, mrc.top))
                    }),
                    now,
                );
            }
            true
        }
        PinDragSrc::MacFav { ai, pin_idx } => {
            let Some(to) = mac_fav_drop_target(fw, d.cur) else {
                return false;
            };
            if to == pin_idx {
                return false;
            }
            let mut layout = lock_pins();
            if !layout.reorder_top(pin_idx, to) {
                return false;
            }
            d.src = PinDragSrc::MacFav { ai, pin_idx: to };
            d.dirty = true;
            PINNED_GEN.set(PINNED_GEN.get().wrapping_add(1));
            true
        }
    }
}

pub(in crate::fly) fn pin_drop_preview(w: i32, d: PinDrag) -> Option<(usize, crate::start_pins::DropAction, RECT)> {
    let PinDragSrc::Top(from) = d.src else { return None };
    if !d.active {
        return None;
    }
    let layout = lock_pins();
    top_drop_hit(&layout, w, from, d.cur)
}

#[cfg(test)]
mod dwell_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn dwell_arms_waits_rearms_early_tick_and_commits() {
        let t0 = Instant::now();
        let mut pending = None;
        assert_eq!(evaluate_reorder_dwell(&mut pending, Some(5), false, true, t0), ReorderDwell::Arm(PIN_REORDER_DWELL_MS));
        assert_eq!(evaluate_reorder_dwell(&mut pending, Some(5), false, true, t0 + Duration::from_millis(80)), ReorderDwell::KeepWaiting);
        assert_eq!(evaluate_reorder_dwell(&mut pending, Some(5), false, false, t0 + Duration::from_millis(140)), ReorderDwell::Arm(10));
        assert_eq!(evaluate_reorder_dwell(&mut pending, Some(5), false, false, t0 + Duration::from_millis(150)), ReorderDwell::Commit(5));
        assert!(pending.is_none());
    }

    #[test]
    fn dwell_disarms_on_stack_or_target_change_and_skips_for_groups() {
        let t0 = Instant::now();
        let mut pending = None;
        assert_eq!(evaluate_reorder_dwell(&mut pending, None, false, true, t0), ReorderDwell::Idle);
        assert_eq!(evaluate_reorder_dwell(&mut pending, Some(4), false, true, t0), ReorderDwell::Arm(PIN_REORDER_DWELL_MS));
        assert_eq!(evaluate_reorder_dwell(&mut pending, Some(5), false, true, t0 + Duration::from_millis(100)), ReorderDwell::Arm(PIN_REORDER_DWELL_MS));
        assert_eq!(evaluate_reorder_dwell(&mut pending, None, false, true, t0 + Duration::from_millis(120)), ReorderDwell::Disarm);
        assert!(pending.is_none());
        assert_eq!(evaluate_reorder_dwell(&mut pending, Some(3), true, true, t0), ReorderDwell::Commit(3));
    }

    #[test]
    fn win7_drop_target_matches_visible_pinned_rows() {
        let r0 = win7::left_row(0, 0);
        let r1 = win7::left_row(1, 0);
        let cx = (r0.left + r0.right) / 2;
        assert_eq!(win7_pin_drop_target(2, 0, win7::WIN7_MAX_H, (cx, (r0.top + r0.bottom) / 2)), Some(0));
        assert_eq!(win7_pin_drop_target(2, 0, win7::WIN7_MAX_H, (cx, (r1.top + r1.bottom) / 2)), Some(1));
        assert_eq!(win7_pin_drop_target(2, 0, win7::WIN7_MAX_H, (r0.right + 20, (r0.top + r0.bottom) / 2)), None);
    }

    #[test]
    fn mac_fav_pin_index_matches_top_level_apps_only() {
        let layout = crate::start_pins::PinLayout::parse("C:\\Tools\\One.exe\n[Group]\n  C:\\Tools\\Two.exe\n  C:\\Tools\\Three.exe\nC:\\Tools\\Four.exe\n");
        assert_eq!(mac_fav_pin_index_in(&layout, "c:\\tools\\one.exe"), Some(0));
        assert_eq!(mac_fav_pin_index_in(&layout, "C:\\Tools\\Two.exe"), None);
        assert_eq!(mac_fav_pin_index_in(&layout, "C:\\Tools\\Four.exe"), Some(2));
    }
}

