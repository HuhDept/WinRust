//! The bar's pills as a `Scene`: surface, hover / pressed shade, hairline border, optional dot, text. Pure, tested.

use crate::layout::BarLayout;
use crate::scene::{Align, Item, Paint, Scene, Weight, inset_stroke};

/// What one pill shows: an optional colored dot, then a line of text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PillContent {
    pub text: String,
    pub dot: Option<Paint>,
    /// Text in `text.muted` instead of `text.primary`.
    pub muted: bool,
    /// Measure this text too and keep the wider, so a changing value (the clock) does not resize its pill.
    pub width_template: Option<String>,
}

/// Sizes in pixels for the current DPI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarStyle {
    pub scale: f32,
    pub font_px: f32,
    pub border_px: f32,
}

/// Radius of a pill's dot and the room it takes before the text.
pub fn dot_geometry(scale: f32) -> (f32, f32) {
    let r = (3.0 * scale).round();
    (r, 2.0 * r + (6.0 * scale).round())
}

/// `text_width` is the measured width of the text (the wider of text and template); adds the dot's room.
pub fn content_width(item: &PillContent, text_width: f32, scale: f32) -> f32 {
    (text_width + if item.dot.is_some() { dot_geometry(scale).1 } else { 0.0 }).ceil()
}

/// `widths[i]` is `content_width` of pill i; `hover[i]` its eased hover amount (0..=1).
pub fn bar_scene(
    layout: &BarLayout,
    items: &[PillContent],
    widths: &[f32],
    hover: &[f32],
    pressed: Option<usize>,
    style: BarStyle,
) -> Scene {
    let mut s = Scene { width: 0.0, height: layout.window_height, ..Default::default() };
    let (dot_r, dot_w) = dot_geometry(style.scale);
    for (i, (b, item)) in layout.pills.iter().zip(items).enumerate() {
        let b = *b;
        s.items.push(Item::Fill { bounds: b, radius: layout.radius, paint: Paint::Surface, alpha: 1.0 });
        if pressed == Some(i) {
            s.items.push(Item::Fill { bounds: b, radius: layout.radius, paint: Paint::Active, alpha: 1.0 });
        } else {
            let h = hover.get(i).copied().unwrap_or(0.0);
            if h > 0.0 {
                s.items.push(Item::Fill { bounds: b, radius: layout.radius, paint: Paint::Hover, alpha: h.min(1.0) });
            }
        }
        if style.border_px > 0.0 {
            let (sb, sr) = inset_stroke(b, layout.radius, style.border_px);
            s.items.push(Item::Stroke { bounds: sb, radius: sr, paint: Paint::Border, width: style.border_px });
        }
        let w = widths.get(i).copied().unwrap_or(0.0);
        // Centred content, never closer to the edge than the padding allows.
        let mut x = b.x + ((b.w - w) / 2.0).max(layout.pad_x.min(b.w / 2.0)).round();
        if let Some(paint) = item.dot {
            s.items.push(Item::Circle { cx: x + dot_r, cy: b.y + b.h / 2.0, r: dot_r, paint });
            x += dot_w;
        }
        s.items.push(Item::Text {
            bounds: crate::layout::Bounds { x, y: b.y, w: (b.right() - x).max(0.0), h: b.h },
            text: item.text.clone(),
            size_px: style.font_px,
            weight: Weight::Regular,
            align: Align::Start,
            paint: if item.muted { Paint::Muted } else { Paint::Primary },
        });
    }
    s.width = layout.pills.iter().map(|p| p.right()).fold(0.0, f32::max);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{self, Bounds};
    use crate::palette::LayoutTokens;

    fn style() -> BarStyle {
        BarStyle { scale: 1.0, font_px: 13.0, border_px: 1.0 }
    }

    fn two_pills() -> (BarLayout, Vec<PillContent>, Vec<f32>) {
        let items = vec![
            PillContent { text: "Start".into(), dot: Some(Paint::Accent), ..Default::default() },
            PillContent { text: "12:00".into(), muted: true, ..Default::default() },
        ];
        let widths = vec![content_width(&items[0], 40.0, 1.0), content_width(&items[1], 50.0, 1.0)];
        let l = layout::compute(&LayoutTokens::default(), 1.0, 800.0, [&widths[..1], &widths[1..], &[]]).unwrap();
        (l, items, widths)
    }

    fn fills(s: &Scene) -> Vec<(Paint, f32)> {
        s.items
            .iter()
            .filter_map(|i| match i {
                Item::Fill { paint, alpha, .. } => Some((*paint, *alpha)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn dot_adds_room() {
        let p = PillContent { dot: Some(Paint::Success), ..Default::default() };
        assert_eq!(content_width(&p, 40.2, 1.0), 41.0 + 12.0);
        assert_eq!(content_width(&PillContent::default(), 40.2, 1.0), 41.0);
    }

    #[test]
    fn plain_pills() {
        let (l, items, widths) = two_pills();
        let s = bar_scene(&l, &items, &widths, &[], None, style());
        assert_eq!(fills(&s), [(Paint::Surface, 1.0), (Paint::Surface, 1.0)]);
        assert_eq!(s.texts(), ["Start", "12:00"]);
        assert!(s.items.iter().any(|i| matches!(i, Item::Circle { paint: Paint::Accent, .. })));
        assert!(s.items.iter().any(|i| matches!(i, Item::Text { paint: Paint::Muted, .. })));
        // border on pixel centres
        let first_stroke = s.items.iter().find_map(|i| match i {
            Item::Stroke { bounds, .. } => Some(*bounds),
            _ => None,
        });
        assert_eq!(first_stroke.map(|b| b.x), Some(l.pills[0].x + 0.5));
    }

    #[test]
    fn hover_fades_and_press_wins() {
        let (l, items, widths) = two_pills();
        let s = bar_scene(&l, &items, &widths, &[0.4, 0.0], None, style());
        assert_eq!(fills(&s), [(Paint::Surface, 1.0), (Paint::Hover, 0.4), (Paint::Surface, 1.0)]);
        let s = bar_scene(&l, &items, &widths, &[1.0, 0.0], Some(0), style());
        assert_eq!(fills(&s), [(Paint::Surface, 1.0), (Paint::Active, 1.0), (Paint::Surface, 1.0)]);
    }

    #[test]
    fn text_starts_after_the_dot() {
        let (l, items, widths) = two_pills();
        let s = bar_scene(&l, &items, &widths, &[], None, style());
        let (circle_x, text_x) = (
            s.items.iter().find_map(|i| if let Item::Circle { cx, .. } = i { Some(*cx) } else { None }).unwrap(),
            s.items.iter().find_map(|i| if let Item::Text { bounds, .. } = i { Some(bounds.x) } else { None }).unwrap(),
        );
        assert_eq!(text_x - (circle_x - 3.0), 12.0);
        let p: Bounds = l.pills[0];
        assert!(circle_x - 3.0 >= p.x + l.pad_x - 0.5, "content keeps the padding");
    }
}
