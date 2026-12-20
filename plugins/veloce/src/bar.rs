//! The bar's pills as a `Scene`: surface, hover / pressed shade, hairline border, optional dot, text. Pure, tested.

use crate::layout::BarLayout;
use crate::scene::{Align, Font, Item, Paint, Scene, Weight, inset_stroke};

/// What one pill shows: an optional colored dot, an optional icon, then a line of text (may be empty).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PillContent {
    pub text: String,
    pub dot: Option<Paint>,
    /// A glyph of the icon font and its color.
    pub icon: Option<(char, Paint)>,
    /// Text in `text.muted` instead of `text.primary`.
    pub muted: bool,
    /// Measure this text too and keep the wider, so a changing value (the clock) does not resize its pill.
    pub width_template: Option<String>,
    /// A row of pictures from the renderer's cache, in place of the icon (the tray). Key 0 is an empty slot.
    pub images: Vec<u64>,
    /// A row of icon-font glyphs, each in its own color, in place of the icon (the status pill).
    pub glyphs: Vec<(char, Paint)>,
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

/// Icons are drawn this much larger than the text.
pub const ICON_SCALE: f32 = 1.15;

/// Room between an icon and the text after it.
pub fn icon_gap(scale: f32) -> f32 {
    (6.0 * scale).round()
}

/// Side of one picture in a row of `images`, and the room between two.
pub fn image_size(scale: f32) -> (f32, f32) {
    ((16.0 * scale).round(), (8.0 * scale).round())
}

/// The square cell one glyph of a `glyphs` row is centred in, and the room between two cells. Icon glyphs are about
/// one em wide, so a fixed cell keeps the pill from changing width when the icons change.
pub fn glyph_cell(font_px: f32, scale: f32) -> (f32, f32) {
    ((font_px * ICON_SCALE * 1.2).round(), (4.0 * scale).round())
}

/// Width of a row of `n` glyphs.
pub fn glyphs_width(n: usize, font_px: f32, scale: f32) -> f32 {
    let (cell, gap) = glyph_cell(font_px, scale);
    if n == 0 { 0.0 } else { n as f32 * cell + (n - 1) as f32 * gap }
}

/// Width of a row of `n` pictures.
pub fn images_width(n: usize, scale: f32) -> f32 {
    let (size, gap) = image_size(scale);
    if n == 0 { 0.0 } else { n as f32 * size + (n - 1) as f32 * gap }
}

/// Where a pill's content starts: centred, never closer to the edge than the padding allows.
fn content_x(b: crate::layout::Bounds, content_w: f32, pad_x: f32) -> f32 {
    b.x + ((b.w - content_w) / 2.0).max(pad_x.min(b.w / 2.0)).round()
}

/// Where each picture of pill `b`'s `images` row is drawn, in bar coordinates. For clicks on one of them.
pub fn image_slots(b: crate::layout::Bounds, item: &PillContent, m: Measured, pad_x: f32, scale: f32) -> Vec<crate::layout::Bounds> {
    let (size, gap) = image_size(scale);
    let mut x = content_x(b, content_width(item, m, scale), pad_x);
    if item.dot.is_some() {
        x += dot_geometry(scale).1;
    }
    let y = (b.y + (b.h - size) / 2.0).round();
    (0..item.images.len()).map(|i| crate::layout::Bounds { x: x + i as f32 * (size + gap), y, w: size, h: size }).collect()
}

/// The texts a `width_template` stands for: its digits all replaced by each digit in turn, and "PM" also as "AM".
/// Digits are not all equally wide in every font ("00:00:00" was a pixel narrower than some times), so the pill is
/// sized for the widest of these and keeps its width while the value changes.
pub fn template_variants(template: &str) -> Vec<String> {
    let mut bases = vec![template.to_string()];
    if template.contains("PM") {
        bases.push(template.replace("PM", "AM"));
    }
    let mut out = Vec::new();
    for b in &bases {
        if b.chars().any(|c| c.is_ascii_digit()) {
            for d in '0'..='9' {
                out.push(b.chars().map(|c| if c.is_ascii_digit() { d } else { c }).collect());
            }
        } else {
            out.push(b.clone());
        }
    }
    out
}

/// Measured widths of a pill's parts in pixels: its icon (0 without one) and its text (the wider of text and
/// template; 0 when empty).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measured {
    pub icon: f32,
    pub text: f32,
}

/// The pill's content width: dot, icon, gap, text.
pub fn content_width(item: &PillContent, m: Measured, scale: f32) -> f32 {
    let dot = if item.dot.is_some() { dot_geometry(scale).1 } else { 0.0 };
    let gap = if m.icon > 0.0 && m.text > 0.0 { icon_gap(scale) } else { 0.0 };
    (dot + m.icon + gap + m.text).ceil()
}

/// `measured[i]` are pill i's measured parts; `hover[i]` its eased hover amount (0..=1).
pub fn bar_scene(
    layout: &BarLayout,
    items: &[PillContent],
    measured: &[Measured],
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
        let m = measured.get(i).copied().unwrap_or_default();
        let w = content_width(item, m, style.scale);
        let mut x = content_x(b, w, layout.pad_x);
        if let Some(paint) = item.dot {
            s.items.push(Item::Circle { cx: x + dot_r, cy: b.y + b.h / 2.0, r: dot_r, paint });
            x += dot_w;
        }
        if !item.images.is_empty() {
            for (slot, &image) in image_slots(b, item, m, layout.pad_x, style.scale).iter().zip(&item.images) {
                if image != 0 {
                    s.items.push(Item::Image { bounds: *slot, image });
                }
            }
            x += m.icon + if m.text > 0.0 { icon_gap(style.scale) } else { 0.0 };
        } else if !item.glyphs.is_empty() {
            let (cell, gap) = glyph_cell(style.font_px, style.scale);
            for (k, (glyph, paint)) in item.glyphs.iter().enumerate() {
                s.items.push(Item::Text {
                    bounds: crate::layout::Bounds { x: x + k as f32 * (cell + gap), y: b.y, w: cell, h: b.h },
                    text: glyph.to_string(),
                    font: Font::Icons,
                    size_px: style.font_px * ICON_SCALE,
                    weight: Weight::Regular,
                    align: Align::Center,
                    paint: *paint,
                });
            }
            x += m.icon + if m.text > 0.0 { icon_gap(style.scale) } else { 0.0 };
        } else if let Some((glyph, paint)) = item.icon {
            s.items.push(Item::Text {
                bounds: crate::layout::Bounds { x, y: b.y, w: m.icon.ceil().max(1.0), h: b.h },
                text: glyph.to_string(),
                font: Font::Icons,
                size_px: style.font_px * ICON_SCALE,
                weight: Weight::Regular,
                align: Align::Start,
                paint,
            });
            x += m.icon + if m.text > 0.0 { icon_gap(style.scale) } else { 0.0 };
        }
        if item.text.is_empty() {
            continue;
        }
        s.items.push(Item::Text {
            bounds: crate::layout::Bounds { x, y: b.y, w: (b.right() - x).max(0.0), h: b.h },
            text: item.text.clone(),
            font: Font::Ui,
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

    fn text(w: f32) -> Measured {
        Measured { icon: 0.0, text: w }
    }

    fn two_pills() -> (BarLayout, Vec<PillContent>, Vec<Measured>) {
        let items = vec![
            PillContent { text: "Start".into(), dot: Some(Paint::Accent), ..Default::default() },
            PillContent { text: "12:00".into(), muted: true, ..Default::default() },
        ];
        let measured = vec![text(40.0), text(50.0)];
        let widths: Vec<f32> = items.iter().zip(&measured).map(|(i, m)| content_width(i, *m, 1.0)).collect();
        let l = layout::compute(&LayoutTokens::default(), 1.0, 800.0, [&widths[..1], &widths[1..], &[]]).unwrap();
        (l, items, measured)
    }

    #[test]
    fn a_glyph_row_draws_each_glyph_in_its_own_cell() {
        let item = PillContent { glyphs: vec![('a', Paint::Primary), ('b', Paint::Danger), ('c', Paint::Success)], ..Default::default() };
        let icon = glyphs_width(3, 13.0, 1.0);
        let (cell, gap) = glyph_cell(13.0, 1.0);
        assert_eq!(icon, 3.0 * cell + 2.0 * gap);
        let m = Measured { icon, text: 0.0 };
        let l = layout::compute(&LayoutTokens::default(), 1.0, 800.0, [&[], &[], &[content_width(&item, m, 1.0)]]).unwrap();
        let s = bar_scene(&l, &[item], &[m], &[0.0], None, style());
        let glyphs: Vec<(f32, Paint)> = s.items.iter().filter_map(|i| match i {
            Item::Text { bounds, font: Font::Icons, paint, .. } => Some((bounds.x, *paint)),
            _ => None,
        }).collect();
        assert_eq!(glyphs.len(), 3);
        assert_eq!(glyphs[1].0 - glyphs[0].0, cell + gap);
        assert_eq!(glyphs[1].1, Paint::Danger);
        assert_eq!(glyphs_width(0, 13.0, 1.0), 0.0);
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
        assert_eq!(content_width(&p, text(40.2), 1.0), 41.0 + 12.0);
        assert_eq!(content_width(&PillContent::default(), text(40.2), 1.0), 41.0);
    }

    #[test]
    fn icon_then_text() {
        let p = PillContent { text: "42%".into(), icon: Some(('\u{E995}', Paint::Primary)), ..Default::default() };
        let m = Measured { icon: 15.0, text: 25.0 };
        assert_eq!(content_width(&p, m, 1.0), 15.0 + 6.0 + 25.0);
        let only = PillContent { icon: Some(('\u{E701}', Paint::Primary)), ..Default::default() };
        assert_eq!(content_width(&only, Measured { icon: 15.0, text: 0.0 }, 1.0), 15.0);

        let l = layout::compute(&LayoutTokens::default(), 1.0, 800.0, [&[], &[], &[46.0, 15.0]]).unwrap();
        let s = bar_scene(&l, &[p, only], &[m, Measured { icon: 15.0, text: 0.0 }], &[], None, style());
        let texts: Vec<(Font, f32, String)> = s
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Text { font, bounds, text, .. } => Some((*font, bounds.x, text.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(texts.len(), 3, "an icon-only pill draws no empty text: {texts:?}");
        assert_eq!(texts[0].0, Font::Icons);
        assert_eq!(texts[1], (Font::Ui, texts[0].1 + 15.0 + 6.0, "42%".to_string()));
        assert_eq!(texts[2].0, Font::Icons);
    }

    #[test]
    fn a_row_of_pictures() {
        let p = PillContent { images: vec![11, 0, 13], ..Default::default() };
        let m = Measured { icon: images_width(3, 1.0), text: 0.0 };
        assert_eq!(m.icon, 3.0 * 16.0 + 2.0 * 8.0);
        let l = layout::compute(&LayoutTokens::default(), 1.0, 800.0, [&[], &[], &[content_width(&p, m, 1.0)]]).unwrap();
        let s = bar_scene(&l, std::slice::from_ref(&p), &[m], &[], None, style());
        let images: Vec<(f32, u64)> =
            s.items.iter().filter_map(|i| if let Item::Image { bounds, image } = i { Some((bounds.x, *image)) } else { None }).collect();
        let slots = image_slots(l.pills[0], &p, m, l.pad_x, 1.0);
        assert_eq!(slots.len(), 3);
        assert_eq!(images, [(slots[0].x, 11), (slots[2].x, 13)], "an empty slot draws nothing but keeps its place");
        assert_eq!(slots[1].x - slots[0].x, 24.0);
        assert!(slots[0].x >= l.pills[0].x && slots[2].right() <= l.pills[0].right());
        assert_eq!(images_width(0, 2.0), 0.0);
    }

    #[test]
    fn templates_cover_every_digit() {
        let v = template_variants("00:00 PM");
        assert_eq!(v.len(), 20);
        assert!(v.contains(&"11:11 PM".to_string()) && v.contains(&"88:88 AM".to_string()));
        assert_eq!(template_variants("CPU"), ["CPU"]);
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
