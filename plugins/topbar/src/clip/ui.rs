//! topbar: pure layout, hit-testing, and geometry for the Win+Shift+S snip overlay (host-tested, no Win32 calls).

/// Capture mode selected on the top pill bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    Region,
    Window,
    Full,
}

/// Inline annotation tool on the floating selection action bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tool {
    Pen,
    Rect,
    Arrow,
    Blur,
}

/// Action on the top capture pill bar (Region | Window | Full | Close).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TopAction {
    Mode(Mode),
    Close,
}

/// Action on the floating selection toolbar (Icons + Labels).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SelAction {
    Tool(Tool),
    Undo,
    Pin,
    Edit,
    Save,
    Copy,
    Clear,
}

/// Axis-aligned pixel rectangle (right/bottom exclusive), in overlay-local coordinates.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub(crate) fn from_corners(a: (i32, i32), b: (i32, i32)) -> Self {
        Self { left: a.0.min(b.0), top: a.1.min(b.1), right: a.0.max(b.0), bottom: a.1.max(b.1) }
    }

    pub(crate) fn w(self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub(crate) fn h(self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    pub(crate) fn contains(self, pt: (i32, i32)) -> bool {
        pt.0 >= self.left && pt.0 < self.right && pt.1 >= self.top && pt.1 < self.bottom
    }

    pub(crate) fn clamp_to(self, bounds: Rect) -> Self {
        let left = self.left.clamp(bounds.left, bounds.right);
        let top = self.top.clamp(bounds.top, bounds.bottom);
        let right = self.right.clamp(left, bounds.right);
        let bottom = self.bottom.clamp(top, bounds.bottom);
        Self { left, top, right, bottom }
    }
}

/// One inline annotation stroke recorded in overlay-local coordinates.
#[derive(Clone, Debug)]
pub(crate) enum Stroke {
    Pen(Vec<(i32, i32)>),
    Rect((i32, i32), (i32, i32)),
    Arrow((i32, i32), (i32, i32)),
    Blur((i32, i32), (i32, i32)),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TopBarLayout {
    pub bar: Rect,
    pub items: [(TopAction, Rect); 4],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SelBarLayout {
    pub bar: Rect,
    pub items: [(SelAction, Rect); 10],
}

fn px(v: i32, scale: f32) -> i32 {
    ((v as f32) * scale.max(1.0)).round() as i32
}

/// Top capture pill bar centered near the top edge of `primary`: Region | Window | Full | Close.
pub(crate) fn top_bar_layout(primary: Rect, scale: f32) -> TopBarLayout {
    let pad = px(6, scale);
    let gap = px(4, scale);
    let sep = px(9, scale);
    let btn_h = px(30, scale);
    let widths = [px(78, scale), px(82, scale), px(62, scale), px(30, scale)];
    let total_w = pad * 2 + widths.iter().sum::<i32>() + gap * 2 + sep;
    let total_h = pad * 2 + btn_h;
    let left = primary.left + (primary.w() - total_w) / 2;
    let top = primary.top + px(14, scale);
    let bar = Rect { left, top, right: left + total_w, bottom: top + total_h };

    let mut x = left + pad;
    let y = top + pad;
    let r0 = Rect { left: x, top: y, right: x + widths[0], bottom: y + btn_h };
    x = r0.right + gap;
    let r1 = Rect { left: x, top: y, right: x + widths[1], bottom: y + btn_h };
    x = r1.right + gap;
    let r2 = Rect { left: x, top: y, right: x + widths[2], bottom: y + btn_h };
    x = r2.right + sep;
    let r3 = Rect { left: x, top: y, right: x + widths[3], bottom: y + btn_h };

    TopBarLayout {
        bar,
        items: [
            (TopAction::Mode(Mode::Region), r0),
            (TopAction::Mode(Mode::Window), r1),
            (TopAction::Mode(Mode::Full), r2),
            (TopAction::Close, r3),
        ],
    }
}

/// Floating selection action bar positioned below `sel` (flips above if near the bottom edge).
/// Uses Icons + Labels for all primary tools and actions.
pub(crate) fn sel_bar_layout(sel: Rect, bounds: Rect, top_bar: Rect, scale: f32) -> SelBarLayout {
    let pad = px(5, scale);
    let gap = px(3, scale);
    let sep = px(9, scale);
    let btn_h = px(30, scale);
    let specs: [(SelAction, i32, bool); 10] = [
        (SelAction::Tool(Tool::Pen), px(54, scale), false),
        (SelAction::Tool(Tool::Rect), px(54, scale), false),
        (SelAction::Tool(Tool::Arrow), px(64, scale), false),
        (SelAction::Tool(Tool::Blur), px(56, scale), true),
        (SelAction::Undo, px(30, scale), false),
        (SelAction::Pin, px(52, scale), false),
        (SelAction::Edit, px(54, scale), false),
        (SelAction::Save, px(58, scale), false),
        (SelAction::Copy, px(66, scale), false),
        (SelAction::Clear, px(30, scale), false),
    ];
    let mut inner_w = 0;
    for (i, &(_, w, has_sep)) in specs.iter().enumerate() {
        inner_w += w;
        if i + 1 < specs.len() {
            inner_w += if has_sep { sep } else { gap };
        }
    }
    let total_w = pad * 2 + inner_w;
    let total_h = pad * 2 + btn_h;
    let margin = px(8, scale);

    let max_left = (bounds.right - total_w - margin).max(bounds.left + margin);
    let left = (sel.right - total_w).clamp(bounds.left + margin, max_left);
    let below = sel.bottom + margin;
    let above = sel.top - total_h - margin;
    let top = if below + total_h <= bounds.bottom - margin {
        below
    } else if above >= top_bar.bottom + margin {
        above
    } else {
        (sel.bottom - total_h - margin).clamp(top_bar.bottom + margin, (bounds.bottom - total_h - margin).max(top_bar.bottom + margin))
    };
    let bar = Rect { left, top, right: left + total_w, bottom: top + total_h };

    let mut x = left + pad;
    let y = top + pad;
    let mut items = [(SelAction::Clear, Rect::default()); 10];
    for (i, &(act, w, has_sep)) in specs.iter().enumerate() {
        let r = Rect { left: x, top: y, right: x + w, bottom: y + btn_h };
        items[i] = (act, r);
        x = r.right + if has_sep { sep } else { gap };
    }
    SelBarLayout { bar, items }
}

/// Position of the `W x H` dimension badge above the selection's top-left corner.
pub(crate) fn dim_chip_rect(sel: Rect, bounds: Rect, top_bar: Rect, scale: f32) -> Rect {
    let w = px(78, scale);
    let h = px(22, scale);
    let margin = px(6, scale);
    let max_left = (bounds.right - w - margin).max(bounds.left + margin);
    let left = sel.left.clamp(bounds.left + margin, max_left);
    let preferred = sel.top - h - margin;
    let top = if preferred >= top_bar.bottom + margin { preferred } else { (sel.top + margin).min(bounds.bottom - h - margin) };
    Rect { left, top, right: left + w, bottom: top + h }
}

pub(crate) fn hit_top_bar(layout: &TopBarLayout, pt: (i32, i32)) -> Option<TopAction> {
    layout.items.iter().find(|(_, r)| r.contains(pt)).map(|(a, _)| *a)
}

pub(crate) fn hit_sel_bar(layout: &SelBarLayout, pt: (i32, i32)) -> Option<SelAction> {
    layout.items.iter().find(|(_, r)| r.contains(pt)).map(|(a, _)| *a)
}

/// First (topmost Z-order) window rectangle containing `pt`.
pub(crate) fn window_at(windows: &[Rect], pt: (i32, i32)) -> Option<Rect> {
    windows.iter().copied().find(|r| r.contains(pt))
}

/// Two wing tip coordinates for an arrowhead pointing from `a` to `b`.
pub(crate) fn arrow_wings(a: (i32, i32), b: (i32, i32), head_len: f32) -> [(f32, f32); 2] {
    let angle = ((b.1 - a.1) as f32).atan2((b.0 - a.0) as f32);
    let spread = std::f32::consts::FRAC_PI_6;
    let (bx, by) = (b.0 as f32, b.1 as f32);
    [
        (bx - head_len * (angle - spread).cos(), by - head_len * (angle - spread).sin()),
        (bx - head_len * (angle + spread).cos(), by - head_len * (angle + spread).sin()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_bar_centers_on_primary_and_hits_every_mode() {
        let primary = Rect { left: 1920, top: 0, right: 3840, bottom: 1080 };
        let tb = top_bar_layout(primary, 1.0);
        let center_x = (tb.bar.left + tb.bar.right) / 2;
        assert!((center_x - 2880).abs() <= 1);
        for (act, r) in tb.items {
            assert_eq!(hit_top_bar(&tb, ((r.left + r.right) / 2, (r.top + r.bottom) / 2)), Some(act));
        }
        assert_eq!(hit_top_bar(&tb, (0, 0)), None);
    }

    #[test]
    fn sel_bar_flips_above_near_bottom_and_clamps_horizontally() {
        let bounds = Rect { left: 0, top: 0, right: 1280, bottom: 720 };
        let tb = top_bar_layout(bounds, 1.0);

        let mid = Rect { left: 200, top: 200, right: 600, bottom: 400 };
        let sb_mid = sel_bar_layout(mid, bounds, tb.bar, 1.0);
        assert!(sb_mid.bar.top > mid.bottom);
        assert!(sb_mid.bar.left >= bounds.left && sb_mid.bar.right <= bounds.right);

        let low = Rect { left: 10, top: 500, right: 200, bottom: 710 };
        let sb_low = sel_bar_layout(low, bounds, tb.bar, 1.0);
        assert!(sb_low.bar.bottom <= low.top);
        assert!(sb_low.bar.left >= bounds.left);

        for (act, r) in sb_low.items {
            assert_eq!(hit_sel_bar(&sb_low, ((r.left + r.right) / 2, (r.top + r.bottom) / 2)), Some(act));
        }
    }

    #[test]
    fn rect_normalization_and_window_hit_order() {
        let r = Rect::from_corners((300, 200), (100, 50));
        assert_eq!(r, Rect { left: 100, top: 50, right: 300, bottom: 200 });
        assert_eq!((r.w(), r.h()), (200, 150));

        let front = Rect { left: 100, top: 100, right: 300, bottom: 300 };
        let back = Rect { left: 50, top: 50, right: 400, bottom: 400 };
        assert_eq!(window_at(&[front, back], (150, 150)), Some(front));
        assert_eq!(window_at(&[front, back], (70, 70)), Some(back));
        assert_eq!(window_at(&[front, back], (10, 10)), None);
    }

    #[test]
    fn arrow_wings_point_backwards_from_tip() {
        let [w1, w2] = arrow_wings((0, 0), (100, 0), 12.0);
        assert!(w1.0 < 100.0 && w2.0 < 100.0);
        assert!((w1.1 + w2.1).abs() < 0.01);
    }
}
