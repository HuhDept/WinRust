use super::*;
fn px(v: i32, scale: f32) -> i32 {
    ((v as f32) * scale.max(1.0)).round() as i32
}

/// Ease-out cubic progress in `0.0..=1.0`.
pub(crate) fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t.clamp(0.0, 1.0);
    1.0 - inv * inv * inv
}

/// Ease-out cubic slide offset from `dist` down to `0` over `duration_ms`.
pub(crate) fn anim_offset(elapsed_ms: f32, duration_ms: f32, dist: i32) -> i32 {
    let e = ease_out_cubic(elapsed_ms / duration_ms.max(1.0));
    ((dist as f32) * (1.0 - e)).round() as i32
}

/// Interpolates between two rectangles using cubic ease-out (`t` in `0.0..=1.0`) in sub-pixel coordinates.
pub(crate) fn lerp_rect(a: Rect, b: Rect, t: f32) -> RectF {
    let e = ease_out_cubic(t);
    let mix = |x: i32, y: i32| x as f32 + (y - x) as f32 * e;
    RectF { left: mix(a.left, b.left), top: mix(a.top, b.top), right: mix(a.right, b.right), bottom: mix(a.bottom, b.bottom) }
}

/// Windows 11-style bottom accent indicator bar between `from` and `to` in sub-pixel coordinates.
/// `t` (0..=1) drives horizontal glide with mid-flight stretch (or appear/disappear);
/// `width_scale` (e.g. 0.55 while pressed, 1.0 resting) scales the bar width.
pub(crate) fn indicator_rect(from: Option<Rect>, to: Option<Rect>, t: f32, width_scale: f32, scale: f32) -> Option<RectF> {
    let t = t.clamp(0.0, 1.0);
    let e = ease_out_cubic(t);
    let base_w = 18.0 * scale * width_scale.clamp(0.0, 1.5);
    let ih = (3.0 * scale).max(2.0);
    let inset = (2.0 * scale).max(2.0);

    let (cx, bottom, w) = match (from, to) {
        (Some(a), Some(b)) => {
            let acx = (a.left + a.right) as f32 * 0.5;
            let bcx = (b.left + b.right) as f32 * 0.5;
            let cx = acx + (bcx - acx) * e;
            let bottom = a.bottom as f32 + (b.bottom - a.bottom) as f32 * e;
            let stretch = if a != b { (std::f32::consts::PI * t).sin() * 10.0 * scale } else { 0.0 };
            (cx, bottom, base_w + stretch)
        }
        (None, Some(b)) => ((b.left + b.right) as f32 * 0.5, b.bottom as f32, base_w * e),
        (Some(a), None) => ((a.left + a.right) as f32 * 0.5, a.bottom as f32, base_w * (1.0 - e)),
        (None, None) => return None,
    };

    if w < 1.5 {
        return None;
    }
    let left = cx - w * 0.5;
    let bot = bottom - inset;
    Some(RectF { left, top: bot - ih, right: left + w, bottom: bot })
}

/// Top capture pill bar centered near the top edge of `primary`: Photo | Video, Region | Window | Full, Close.
pub(crate) fn top_bar_layout(primary: Rect, scale: f32) -> TopBarLayout {
    let pad = px(6, scale);
    let gap = px(4, scale);
    let sep = px(13, scale);
    let btn_h = px(32, scale);
    let specs = [
        (TopAction::Video(false), px(86, scale), false),
        (TopAction::Video(true), px(86, scale), true),
        (TopAction::Mode(Mode::Region), px(86, scale), false),
        (TopAction::Mode(Mode::Window), px(90, scale), false),
        (TopAction::Mode(Mode::Full), px(68, scale), true),
        (TopAction::Close, px(32, scale), false),
    ];
    let total_w = pad * 2 + specs.iter().map(|s| s.1).sum::<i32>() + gap * 3 + sep * 2;
    let total_h = pad * 2 + btn_h;
    let left = primary.left + (primary.w() - total_w) / 2;
    let top = primary.top + px(14, scale);
    let bar = Rect { left, top, right: left + total_w, bottom: top + total_h };

    let mut x = left + pad;
    let y = top + pad;
    let mut items = [(TopAction::Close, Rect::default()); 6];
    let mut seps = [0; 2];
    let mut sep_i = 0;
    for (item, (act, w, has_sep)) in items.iter_mut().zip(specs) {
        let r = Rect { left: x, top: y, right: x + w, bottom: y + btn_h };
        *item = (act, r);
        if has_sep {
            seps[sep_i] = r.right + sep / 2;
            sep_i += 1;
        }
        x = r.right + if has_sep { sep } else { gap };
    }
    TopBarLayout { bar, items, seps }
}

/// Expansion factor (`0.0..=1.0`) for one button on the compact Photo selection bar.
pub(crate) fn sel_button_expand(hover: SelHover, act: SelAction) -> f32 {
    if let Some((a, t)) = hover.cur && a == act {
        return ease_out_cubic(t);
    }
    if let Some((a, t)) = hover.prev && a == act {
        return 1.0 - ease_out_cubic(t);
    }
    0.0
}

/// Fallback expanded button width when no font measurement is available (host tests).
pub(crate) fn default_sel_width(act: SelAction, scale: f32) -> i32 {
    let base = match act {
        SelAction::Tool(Tool::Pen | Tool::Rect | Tool::Text) => 68,
        SelAction::Tool(Tool::Ellipse | Tool::Arrow) => 82,
        SelAction::Tool(Tool::Blur) => 70,
        SelAction::Tool(Tool::Redact) => 92,
        SelAction::Undo | SelAction::Clear => 32,
        SelAction::Scroll => 96,
        SelAction::Pin | SelAction::Edit | SelAction::Ocr => 66,
        SelAction::Save => 72,
        SelAction::Copy => 76,
        SelAction::Sound => 122,
        SelAction::Mic => 136,
        SelAction::Record => 112,
    };
    px(base, scale)
}

/// Floating selection action bar positioned below `sel` (flips above if near the bottom edge).
/// Photo mode keeps tools and secondary actions as compact icon squares that expand inline on hover,
/// while keeping `Copy` labeled as the primary action. Video mode stays labeled (Sound, Mic, Record).
pub(crate) fn selection_layout(
    sel: Rect, bounds: Rect, top_bar: Rect, video: bool, has_undo: bool, scale: f32,
    order: &[(SelAction, bool)], hover: SelHover, label_w: impl Fn(SelAction) -> i32,
) -> SelBarLayout {
    let pad = px(6, scale);
    let gap = px(4, scale);
    let sep = px(13, scale);
    let btn_h = px(32, scale);
    let compact = px(32, scale);
    let photo_w = |act: SelAction| -> i32 {
        match act {
            SelAction::Undo | SelAction::Clear => compact,
            SelAction::Copy => label_w(act).max(px(72, scale)),
            _ => {
                let k = sel_button_expand(hover, act);
                let full = label_w(act).max(compact);
                compact + ((full - compact) as f32 * k).round() as i32
            }
        }
    };
    let mut specs: Vec<(SelAction, i32, bool)> = Vec::with_capacity(15);
    if video {
        specs.push((SelAction::Sound, label_w(SelAction::Sound).max(px(96, scale)), false));
        specs.push((SelAction::Mic, label_w(SelAction::Mic).max(px(96, scale)), true));
        specs.push((SelAction::Record, label_w(SelAction::Record).max(px(88, scale)), true));
    } else {
        for (act, has_sep) in [
            (SelAction::Tool(Tool::Pen), false),
            (SelAction::Tool(Tool::Rect), false),
            (SelAction::Tool(Tool::Ellipse), false),
            (SelAction::Tool(Tool::Arrow), false),
            (SelAction::Tool(Tool::Text), false),
            (SelAction::Tool(Tool::Blur), false),
            (SelAction::Tool(Tool::Redact), !has_undo),
        ] {
            specs.push((act, photo_w(act), has_sep));
        }
        if has_undo {
            specs.push((SelAction::Undo, compact, true));
        }
        for (act, has_sep) in [
            (SelAction::Scroll, false),
            (SelAction::Pin, false),
            (SelAction::Edit, false),
            (SelAction::Save, false),
            (SelAction::Ocr, false),
            (SelAction::Copy, true),
        ] {
            specs.push((act, photo_w(act), has_sep));
        }
    }
    specs.push((SelAction::Clear, compact, false));
    if !video && !order.is_empty() {
        // Keep Undo with the tools and Clear at the end. New commands remain visible.
        let group = |act| match act {
            SelAction::Tool(_) => 0,
            SelAction::Undo => 1,
            SelAction::Clear => 3,
            _ => 2,
        };
        specs.retain(|(act, ..)| !order.contains(&(*act, false)));
        specs.sort_by_key(|(act, ..)| (group(*act), order.iter().position(|p| p.0 == *act).unwrap_or(order.len())));
        for i in 0..specs.len() - 1 {
            let next = specs[i + 1].0;
            specs[i].2 = (group(specs[i].0) < 2 && group(next) >= 2) || next == SelAction::Clear;
        }
    }

    let mut inner_w = 0;
    for (i, &(_, w, has_sep)) in specs.iter().enumerate() {
        inner_w += w;
        if i + 1 < specs.len() {
            inner_w += if has_sep { sep } else { gap };
        }
    }
    let total_w = pad * 2 + inner_w;
    let total_h = pad * 2 + btn_h;
    let margin = px(10, scale);

    let max_left = (bounds.right - total_w - margin).max(bounds.left + margin);
    let left = (sel.right - total_w).clamp(bounds.left + margin, max_left);
    let below = sel.bottom + margin;
    let above_y = sel.top - total_h - margin;
    let (top, above) = if below + total_h <= bounds.bottom - margin {
        (below, false)
    } else if above_y >= top_bar.bottom + margin {
        (above_y, true)
    } else {
        (
            (sel.bottom - total_h - margin).clamp(top_bar.bottom + margin, (bounds.bottom - total_h - margin).max(top_bar.bottom + margin)),
            false,
        )
    };
    let bar = Rect { left, top, right: left + total_w, bottom: top + total_h };

    let mut x = left + pad;
    let y = top + pad;
    let mut items = Vec::with_capacity(specs.len());
    let mut seps = [0; 2];
    let mut sep_i = 0;
    for (act, w, has_sep) in specs {
        let r = Rect { left: x, top: y, right: x + w, bottom: y + btn_h };
        items.push((act, r));
        if has_sep && sep_i < seps.len() {
            seps[sep_i] = r.right + sep / 2;
            sep_i += 1;
        }
        x = r.right + if has_sep { sep } else { gap };
    }
    SelBarLayout { bar, items, seps, above }
}

/// Position and dynamic width of the `W × H` size tag.
/// Prefers outside the selection (above, then below, then right/left), falling back inside only for full-screen captures.
pub(crate) fn dim_chip_rect(sel: Rect, bounds: Rect, top_bar: Rect, scale: f32) -> Rect {
    let digits = sel.w().to_string().len() + sel.h().to_string().len();
    let w = px(((digits as i32 + 3) * 8 + 20).max(86), scale);
    let h = px(24, scale);
    let margin = px(8, scale);
    let max_left = (bounds.right - w - margin).max(bounds.left + margin);
    let max_top = (bounds.bottom - h - margin).max(bounds.top + margin);
    let left = sel.left.clamp(bounds.left + margin, max_left);
    let tb_pad = Rect { left: top_bar.left - margin, top: top_bar.top - margin, right: top_bar.right + margin, bottom: top_bar.bottom + margin };

    // 1. Outside above
    let above = Rect { left, top: sel.top - h - margin, right: left + w, bottom: sel.top - margin };
    if above.top >= bounds.top + margin && !above.intersects(tb_pad) {
        return above;
    }
    // 2. Outside below
    let below = Rect { left, top: sel.bottom + margin, right: left + w, bottom: sel.bottom + margin + h };
    if below.bottom <= bounds.bottom - margin && !below.intersects(tb_pad) {
        return below;
    }
    // 3. Outside right or left (for tall windows spanning top to bottom)
    let side_top = (sel.top + margin).clamp(bounds.top + margin, max_top);
    let right_out = Rect { left: sel.right + margin, top: side_top, right: sel.right + margin + w, bottom: side_top + h };
    if right_out.right <= bounds.right - margin && !right_out.intersects(tb_pad) {
        return right_out;
    }
    let left_out = Rect { left: sel.left - w - margin, top: side_top, right: sel.left - margin, bottom: side_top + h };
    if left_out.left >= bounds.left + margin && !left_out.intersects(tb_pad) {
        return left_out;
    }
    // 4. Inside top-left corner (full-screen or edge-to-edge capture)
    let in_left = (sel.left + margin).clamp(bounds.left + margin, max_left);
    let mut in_top = (sel.top + margin).clamp(bounds.top + margin, max_top);
    let inside = Rect { left: in_left, top: in_top, right: in_left + w, bottom: in_top + h };
    if inside.intersects(tb_pad) {
        in_top = (top_bar.bottom + margin).min(max_top);
    }
    Rect { left: in_left, top: in_top, right: in_left + w, bottom: in_top + h }
}
