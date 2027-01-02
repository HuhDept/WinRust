//! Position and size miniature, including floating and segmented taskbars.
use crate::*;
use super::read_opt;
use winrust_common::style as st;

fn backgrounds(left: i32, right: i32, apps: (i32, i32), status: i32, pad: i32, segmented: bool) -> Vec<(i32, i32)> {
    if !segmented { return vec![(left, right)]; }
    let mut spans = vec![((apps.0 - pad).max(left), (apps.1 + pad).min(right))];
    if status > 0 { spans.push(((right - status).max(left), right)); }
    if spans.len() == 2 && spans[0].1 + pad >= spans[1].0 { spans[0].1 = right; spans.pop(); }
    spans
}

pub(super) unsafe fn paint_bar(dc: HDC, ink: &mut Ink, b: RECT, t: &Theme, p: &dyn Fn(i32) -> i32, rd: &dyn Fn(i32) -> i32) {
    let side = if st::tiling_top() { st::Side::Top } else { st::side() };
    let floating = side == st::Side::Bottom && (matches!(st::style(), st::Style::Dock | st::Style::Mac)
        || read_opt("topbar-float-dock.txt") != 0 || (st::autohide() && st::floating()));
    let segmented = read_opt("topbar-segments.txt") != 0 && !matches!(side, st::Side::Left | st::Side::Right)
        && !(floating && st::style() == st::Style::Mac);
    let fit = read_opt("topbar-fit-content.txt") != 0
        || (floating && !segmented && !matches!(st::style(), st::Style::Dock | st::Style::Mac));
    let spacing = match read_opt("topbar-spacing.txt") { 1 => 3, 2 => 5, 3 => 13, 4 => 18, _ => 8 };
    let ind = read_opt("topbar-indicator-style.txt");
    let attn = read_opt("topbar-attention.txt");
    let icon_px = match read_opt("topbar-app-icon-px.txt") { 16..=32 => (read_opt("topbar-app-icon-px.txt") as i32 * 3 / 4).clamp(13, 22), _ => (st::icon_size() as i32 * 18 / 100).clamp(13, 20) };
    let alpha = (st::bar_opacity() as f32 / 100.0).clamp(0.2, 1.0);
    let side_txt = match side {
        st::Side::Top => tr!("rust_settings.top_2"),
        st::Side::Left => tr!("rust_settings.left_2"),
        st::Side::Right => tr!("rust_settings.right_2"),
        st::Side::Bottom => tr!("rust_settings.bottom_2"),
    };
    let (sp_t, ic_t, alpha, fit_t) = fx::FX.with_borrow_mut(|f| (
        f.preview(3, spacing as f32, 16.0),
        f.preview(5, icon_px as f32, 16.0),
        f.preview(4, alpha, 14.0),
        f.preview(2, fit as u8 as f32, 14.0),
    ));
    let ic = p(ic_t.round() as i32);
    let sp = p(sp_t.round() as i32);
    let group_w = ic * 4 + sp * 3;
    let max_w = (b.right - b.left) - p(40);
    let fit_w = (group_w + p(36)).min(max_w);
    let default_w = if floating && !segmented { (max_w * 3 / 5).max(fit_w) } else { max_w };
    let bar_w = default_w + ((fit_w - default_w) as f32 * fit_t).round() as i32;
    let cx = (b.left + b.right) / 2;
    let bh = p(36);
    let top = b.bottom - p(if floating { 20 } else { 12 }) - bh;
    let bar = RECT { left: cx - bar_w / 2, top, right: cx + bar_w / 2, bottom: top + bh };
    let colors = [rgb(10, 132, 255), rgb(255, 159, 10), rgb(48, 209, 88), rgb(191, 90, 242)];
    let status = if bar_w > group_w + p(112) { p(48) } else { 0 };
    let bands = backgrounds(bar.left, bar.right, (cx - group_w / 2, cx + (group_w + 1) / 2), status, p(8), segmented);
    let tray_left = read_opt("topbar-tray-left.txt") != 0 && !matches!(side, st::Side::Left | st::Side::Right);
    let reflect = |x| if tray_left { bar.left + bar.right - x } else { x };
    unsafe {
        ink.body(11.5, &format!("{side_txt} · {}%", st::bar_opacity()), RECT { left: b.right - p(140), top: b.top + p(6), right: b.right - p(14), bottom: b.top + p(24) }, t.dim, DT_RIGHT);
        glass::with_canvas(dc, |g| {
            for &(left, right) in &bands {
                let (left, right) = if tray_left { (reflect(right), reflect(left)) } else { (left, right) };
                glass::fill_rounded_on(g, RECT { left, right, ..bar }, t.card, alpha, rd(if fit || floating || segmented { 18 } else { 10 }));
            }
            if status > 0 {
                for y in [top + p(12), top + p(21)] {
                    let (a, b) = (bar.right - status + p(10), bar.right - p(10));
                    let (left, right) = if tray_left { (reflect(b), reflect(a)) } else { (a, b) };
                    glass::fill_rounded_on(g, RECT { left, top: y, right, bottom: y + p(3) }, t.dim, 0.8, rd(2));
                }
            }
            for (i, c) in colors.iter().enumerate() {
                let x = cx - group_w / 2 + i as i32 * (ic + sp);
                let y = top + (bh - ic) / 2 - p(2);
                glass::fill_rounded_on(g, RECT { left: x, top: y, right: x + ic, bottom: y + ic }, *c, 0.9, rd(6));
                if i == 0 {
                    let (mw, mh) = match ind { 1 => (p(4), p(4)), 2 => (ic, p(3)), 3 => (0, 0), _ => (p(10), p(3)) };
                    if mw > 0 {
                        let mx = x + (ic - mw) / 2;
                        glass::fill_rounded_on(g, RECT { left: mx, top: bar.bottom - p(5), right: mx + mw, bottom: bar.bottom - p(5) + mh }, t.accent, 1.0, rd(4));
                    }
                } else if i == 1 && attn != 2 {
                    let ac = if attn == 1 { winrust_common::style::WARN } else { rgb(255, 168, 40) };
                    glass::fill_rounded_on(g, RECT { left: x + p(2), top: bar.bottom - p(6), right: x + ic - p(2), bottom: bar.bottom - p(3) }, ac, 0.95, rd(3));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::backgrounds;

    #[test]
    fn segmented_preview_replaces_the_strip_with_content_groups() {
        for scale in [1, 2, 3] {
            let args = (20 * scale, 620 * scale, (240 * scale, 400 * scale), 48 * scale, 8 * scale);
            let (left, right, apps, status, pad) = args;
            assert_eq!(backgrounds(left, right, apps, status, pad, false), [(left, right)]);
            assert_eq!(backgrounds(left, right, apps, status, pad, true),
                [(232 * scale, 408 * scale), (572 * scale, 620 * scale)]);
            // Floating the whole bar upwards changes no horizontal content or click-through gap.
            assert!(backgrounds(left, right, apps, status, pad, true)[0].1 < right - status);
        }
    }

    #[test]
    fn segmented_fitted_preview_merges_crowded_groups_and_keeps_icons_inside() {
        assert_eq!(backgrounds(20, 240, (30, 200), 48, 8, true), [(22, 240)]);
        assert_eq!(backgrounds(20, 180, (20, 180), 0, 8, true), [(20, 180)]);
    }
}
