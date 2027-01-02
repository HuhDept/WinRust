//! Taskbar position previews fit the primary display inside four equal click targets.

use crate::*;
use winrust_common::style as st;

fn pos_card_x(i: usize, left: i32, right: i32, dpi: i32) -> (i32, i32) {
    let p = |v: i32| v * dpi / 96;
    let gap = p(space::CONTROL);
    let cw = ((right - left - p(2 * FORM_PAD) - gap * 3) / 4).max(1);
    let x = left + p(FORM_PAD) + i as i32 * (cw + gap);
    (x, x + cw)
}

pub(crate) fn pick_position(x: i32, left: i32, right: i32, dpi: i32) {
    if let Some(i) = (0..4).find(|&i| { let (a, b) = pos_card_x(i, left, right, dpi); x >= a && x < b }) {
        look::choose(0, i);
    }
}

/// Fit the screen inside the available slot without stretching a portrait or ultrawide monitor.
fn fit_screen(slot: RECT, width: i32, height: i32) -> RECT {
    let (w, h) = if width > 0 && height > 0 { (width, height) } else { (16, 9) };
    let scale = ((slot.right - slot.left) as f64 / w as f64).min((slot.bottom - slot.top) as f64 / h as f64);
    let (w, h) = ((scale * w as f64).round() as i32, (scale * h as f64).round() as i32);
    let left = (slot.left + slot.right - w) / 2;
    let top = (slot.top + slot.bottom - h) / 2;
    RECT { left, top, right: left + w, bottom: top + h }
}

#[test]
fn screen_fits_the_slot_and_preserves_primary_aspect() {
    for dpi in [96, 120, 144, 192] {
        for width in [368, 698, 900] {
            let (l, r) = pos_card_x(0, 0, width * dpi / 96, dpi);
            let slot = RECT { left: l, top: 0, right: r, bottom: 72 * dpi / 96 };
            for (w, h) in [(3840,2160), (3440,1440), (5120,1440), (1080,1920), (1280,1024), (0,0)] {
                let m = fit_screen(slot, w, h);
                let (w, h) = if w == 0 { (16,9) } else { (w,h) };
                assert!(m.left >= l && m.right <= r && m.top >= 0 && m.bottom <= slot.bottom);
                assert!(((m.right - m.left) * h - (m.bottom - m.top) * w).abs() <= w.max(h));
            }
        }
    }
}

pub(crate) unsafe fn paint_position(dc: HDC, ink: &mut Ink, r: RECT, t: &Theme, dpi: i32) {
    let p = |v: i32| v * dpi / 96;
    let rd = |v: i32| if t.square { 0 } else { p(v) };
    let cur = [st::Side::Bottom, st::Side::Top, st::Side::Left, st::Side::Right]
        .iter().position(|&s| s == if st::tiling_top() { st::Side::Top } else { st::side() }).unwrap_or(0);
    let names = [
        tr!("rust_settings.bottom"),
        tr!("rust_settings.top"),
        tr!("rust_settings.left"),
        tr!("rust_settings.right"),
    ];
    let scr_bg = t.field();
    let screen = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    for (i, &name) in names.iter().enumerate() {
        let (x0, x1) = pos_card_x(i, r.left, r.right, dpi);
        let slot = RECT { left: x0, top: r.top + p(4), right: x1, bottom: r.top + p(76) };
        let mut mon = fit_screen(slot, screen.0, screen.1);
        let dy = (slot.bottom - mon.bottom) / 2;
        mon.top += dy;
        mon.bottom += dy;
        let short = (mon.right - mon.left).min(mon.bottom - mon.top);
        let thickness = (short / 5).clamp(p(5), p(12));
        let sel = i == cur;
        let strip_col = if sel { t.accent } else { t.dim };
        let dot_col = if sel { t.on_accent } else { t.bg };
        let inner = mon;
        let (bar, horiz) = match i {
            0 => (RECT { top: inner.bottom - thickness, ..inner }, true),
            1 => (RECT { bottom: inner.top + thickness, ..inner }, true),
            2 => (RECT { right: inner.left + thickness, ..inner }, false),
            _ => (RECT { left: inner.right - thickness, ..inner }, false),
        };
        unsafe {
            glass::with_canvas(dc, |g| {
                glass::fill_rounded_on(g, inner, scr_bg, 1.0, rd(11));
                // A window with a title bar makes the selected edge legible even on narrow screens.
                let pane = inset(inner, thickness + (short / 12).max(1));
                if pane.right > pane.left && pane.bottom > pane.top {
                    glass::fill_rounded_on(g, pane, t.fg, 0.08, rd(4));
                    glass::fill_rounded_on(g, RECT { bottom: pane.top + p(6).min((pane.bottom - pane.top) / 3), ..pane }, t.fg, 0.16, rd(3));
                }
                glass::fill_rounded_on(g, bar, strip_col, 1.0, rd(6));
                let d = (thickness / 3).max(1);
                let gap = (d * 3 / 4).max(1);
                let span = d * 5 + gap * 4;
                for k in 0..5 {
                    let dot = if horiz {
                        let dx = (bar.left + bar.right - span) / 2 + k * (d + gap);
                        let dy = (bar.top + bar.bottom - d) / 2;
                        RECT { left: dx, top: dy, right: dx + d, bottom: dy + d }
                    } else {
                        let dx = (bar.left + bar.right - d) / 2;
                        let dy = (bar.top + bar.bottom - span) / 2 + k * (d + gap);
                        RECT { left: dx, top: dy, right: dx + d, bottom: dy + d }
                    };
                    glass::fill_rounded_on(g, dot, dot_col, 0.92, rd(1));
                }
            });
            ink.body(type_scale::HELPER, name, RECT { left: x0, top: mon.bottom + p(4), right: x1, bottom: mon.bottom + p(24) }, if sel { t.fg } else { t.dim }, DT_CENTER);
        }
    }
}

/// 0 Restart, 1 Hibernate, 2 Shut down, by the number the bar reads (`pill_keys` in topbar's power/actions.rs).
pub(super) const POWER_ORDERS: [[u8; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 1, 0], [2, 0, 1]];

pub(super) fn shift_power_order(order_id: u32, slot: usize) -> u32 {
    let mut seq = POWER_ORDERS[order_id.min(5) as usize];
    let s = slot.min(2);
    seq.swap(s, (s + 1) % 3);
    POWER_ORDERS.iter().position(|o| *o == seq).unwrap_or(0) as u32
}

fn power_pill_rect(i: usize, inner_right: i32, r: RECT, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    let (pw, gap) = (p(96), p(8));
    let start = inner_right - (pw * 3 + gap * 2);
    let left = start + i as i32 * (pw + gap);
    RECT { left, top: r.top + p(10), right: left + pw, bottom: r.bottom - p(10) }
}

pub(crate) fn click_power_order(x: i32, left: i32, right: i32, dpi: i32) {
    let p = |v: i32| v * dpi / 96;
    let r = RECT { left: 0, top: 0, right: 0, bottom: p(ROW_H) };
    if let Some(slot) = (0..3).find(|&i| { let pr = power_pill_rect(i, right - p(FORM_PAD), r, dpi); x >= pr.left && x < pr.right }) {
        let next = shift_power_order(super::read_opt("topbar-power-order.txt"), slot);
        super::write_opt("topbar-power-order.txt", next, 0);
    }
    let _ = left;
}

pub(crate) fn power_order_title() -> &'static str {
    tr!("rust_settings.power_button_order")
}

pub(crate) unsafe fn paint_power_order(dc: HDC, ink: &mut Ink, r: RECT, t: &Theme, dpi: i32) {
    let p = |v: i32| v * dpi / 96;
    let rd = |v: i32| if t.square { 0 } else { p(v) };
    let inner = RECT { left: r.left + p(FORM_PAD), right: r.right - p(FORM_PAD), ..r };
    let first_pr = power_pill_rect(0, inner.right, r, dpi);
    let lr = RECT { left: inner.left, right: (first_pr.left - p(10)).max(inner.left), ..inner };
    let title = power_order_title();
    let hint = tr!("rust_settings.click_a_button_to_move_it_right");
    let seq = POWER_ORDERS[super::read_opt("topbar-power-order.txt").min(5) as usize];
    let faces = [
        ("\u{E777}", tr!("rust_settings.restart")),
        ("\u{E823}", tr!("rust_settings.hibernate_2")),
        ("\u{E7E8}", tr!("rust_settings.shut_down_2")),
    ];
    let (pw, gap) = (p(96), p(8));
    let start = inner.right - (pw * 3 + gap * 2);
    let mut items: Vec<(u8, f32, bool, RECT)> = (0..3u8).map(|id| {
        let target = seq.iter().position(|&x| x == id).unwrap_or(0) as f32;
        let cur = fx::FX.with_borrow_mut(|f| f.preview(8 + id as usize, target, 18.0));
        let left = start + (cur * (pw + gap) as f32).round() as i32;
        let moving = (cur - target).abs() > 0.02;
        (id, cur, moving, RECT { left, top: r.top + p(10), right: left + pw, bottom: r.bottom - p(10) })
    }).collect();
    // Draw moving pills last so a sliding pill passes in front cleanly.
    items.sort_by_key(|x| x.2);
    unsafe {
        draw::row_label(ink, title, Some(hint), r, lr, t.fg, t.dim, &p);
        glass::with_canvas(dc, |g| {
            for &(_, _, moving, pr) in &items {
                glass::field(g, pr, t, rd(12), if moving { 1.0 } else { 0.0 });
            }
        });
        for (id, _, _, pr) in items {
            let (glyph, lbl) = faces[id as usize];
            ink.icon(glyph_size::POWER, glyph, RECT { left: pr.left + p(8), right: pr.left + p(24), ..pr }, if id == 2 { t.bad } else { t.accent }, DT_CENTER);
            ink.body(type_scale::CAPTION, lbl, RECT { left: pr.left + p(25), right: pr.right - p(6), ..pr }, t.fg, DT_LEFT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_order_pills_cycle_cleanly() {
        assert_eq!(shift_power_order(0, 0), 2); // [R,H,S] -> [H,R,S]
        assert_eq!(shift_power_order(0, 1), 1); // [R,H,S] -> [R,S,H]
        assert_eq!(shift_power_order(0, 2), 4); // [R,H,S] -> [S,H,R]
        assert_eq!(shift_power_order(4, 1), 5); // [S,H,R] -> [S,R,H]
    }
}
