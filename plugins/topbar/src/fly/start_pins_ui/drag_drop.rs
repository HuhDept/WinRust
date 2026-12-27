//! Pin tile drop commit handling (reorder, group creation, member extraction).

use super::*;
use super::nav::{activate_pin_item};
use super::group::{pt_in_rect};
use super::tile_size::{move_to_section, sections};
use super::win10::{over_pins, pin_slots, section_at};
use super::drag::{seed_tile_glide, tile_glide_current, top_drop_hit};

pub(in crate::fly) unsafe fn finish_pin_drag(hw: HWND, d: PinDrag, x: i32, y: i32) {
    if d.active {
        ReleaseCapture();
    }
    let (w, h) = size(Kind::Start);
    if !d.active {
        match d.src {
            PinDragSrc::Top(idx) => {
                if activate_pin_item(w, idx) {
                    return;
                }
            }
            PinDragSrc::Member { group, member } => {
                let path = lock_pins().items.get(group).and_then(|it| match it {
                    crate::start_pins::StartItem::Group { apps, .. } => apps.get(member).cloned(),
                    _ => None,
                });
                if let Some(path) = path {
                    launch_path(&path);
                    return;
                }
            }
        }
        if FLY.get().is_some() {
            InvalidateRect(hw, null(), 0);
        }
        return;
    }

    let now = std::time::Instant::now();
    match d.src {
        PinDragSrc::Top(from) => {
            let mut layout = lock_pins();
            let slots = pin_slots(w, &layout.items);
            let old_pos: Vec<(String, f32, f32)> = layout.items.iter().enumerate().map(|(i, item)| {
                let key = pin_item_glide_key(item);
                let rc = slots[i];
                if i == from {
                    (key, (x - (rc.right - rc.left) / 2) as f32, (y - (rc.bottom - rc.top) / 2) as f32)
                } else {
                    let (gx, gy) = tile_glide_current(&key, now);
                    (key, rc.left as f32 + gx, rc.top as f32 + gy)
                }
            }).collect();
            let hit = top_drop_hit(&layout, w, from, (x, y));
            let hit_slot = hit.map(|(_, action, _)| action);
            if tiles_on() && over_pins(x) && !matches!(hit_slot, Some(crate::start_pins::DropAction::StackOn(_))) {
                let section = hit.map_or_else(|| section_at(w, &layout.items, (x, y)), |(target, ..)| sections(&layout.items)[target]);
                move_to_section(&layout.items, from, section);
            }
            let changed = match hit_slot {
                Some(crate::start_pins::DropAction::StackOn(target)) => {
                    layout.drop_on_top(from, target, default_group_name()).is_some() || layout.reorder_top(from, target)
                }
                Some(crate::start_pins::DropAction::Reorder(target)) => layout.reorder_top(from, target),
                None if over_pins(x) && y >= sc(list_y()) && y < sc(start_vp_bottom()) && !layout.items.is_empty() => {
                    let bottom = slots.iter().map(|rc| rc.bottom).max().unwrap_or(0);
                    if y >= slots[0].top && (tiles_on() || y < bottom) {
                        let last = layout.items.len() - 1;
                        layout.reorder_top(from, last)
                    } else {
                        false
                    }
                }
                None => false,
            };
            seed_tile_glide(
                &old_pos,
                layout.items.iter().zip(pin_slots(w, &layout.items)).map(|(item, rc)| (pin_item_glide_key(item), rc.left, rc.top)),
                now,
            );
            if changed || d.dirty {
                save_pins(&layout);
            }
        }
        PinDragSrc::Member { group, member } => {
            let scroll_row = OPEN_PIN_GROUP.get().map_or(0, |og| og.scroll_row);
            let member_count = match lock_pins().items.get(group) {
                Some(crate::start_pins::StartItem::Group { apps, .. }) => apps.len(),
                _ => 0,
            };
            if member_count == 0 {
                return;
            }
            let vis_rows = group_visible_rows(h, member_count);
            let card = group_card_rect(w, h, member_count);
            if pt_in_rect(card, x, y) {
                let mut to = None;
                for j in 0..member_count {
                    if let Some(mrc) = group_member_rect(card, j, scroll_row, vis_rows) {
                        if pt_in_rect(mrc, x, y) {
                            to = Some(crate::start_pins::reorder_index(member, j, x - mrc.left, mrc.right - mrc.left));
                            break;
                        }
                    }
                }
                let to = to.unwrap_or(member_count - 1);
                let mut layout = lock_pins();
                let old_pos: Vec<(String, f32, f32)> = match layout.items.get(group) {
                    Some(crate::start_pins::StartItem::Group { apps, .. }) => apps.iter().enumerate().filter_map(|(j, path)| {
                        let mrc = group_member_rect(card, j, scroll_row, vis_rows)?;
                        let key = group_member_glide_key(path);
                        if j == member {
                            Some((key, (x - (mrc.right - mrc.left) / 2) as f32, (y - sc(PIN_H) / 2) as f32))
                        } else {
                            let (gx, gy) = tile_glide_current(&key, now);
                            Some((key, mrc.left as f32 + gx, mrc.top as f32 + gy))
                        }
                    }).collect(),
                    _ => Vec::new(),
                };
                let changed = layout.reorder_in_group(group, member, to);
                if let Some(crate::start_pins::StartItem::Group { apps, .. }) = layout.items.get(group) {
                    seed_tile_glide(
                        &old_pos,
                        apps.iter().enumerate().filter_map(|(j, path)| {
                            let mrc = group_member_rect(card, j, scroll_row, vis_rows)?;
                            Some((group_member_glide_key(path), mrc.left, mrc.top))
                        }),
                        now,
                    );
                }
                if changed || d.dirty {
                    save_pins(&layout);
                }
            } else {
                let dissolved = {
                    let mut layout = lock_pins();
                    if layout.ungroup_item(group, member, None) || d.dirty {
                        save_pins(&layout);
                    }
                    !matches!(layout.items.get(group), Some(crate::start_pins::StartItem::Group { .. }))
                };
                if dissolved {
                    close_pin_group(hw, false);
                }
            }
        }
    }
    if FLY.get().is_some() {
        InvalidateRect(hw, null(), 0);
    }
}

