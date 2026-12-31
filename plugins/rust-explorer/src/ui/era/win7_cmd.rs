//! Windows 7 command bar: the labeled button strip ("Organize", "Include in library",
//! "Share with", "New folder") under the address box, drawn by hand at 30–32 DIP tall. Hit-testing
//! is logical, like the tasks pane: a table of rects, no child HWNDs.

#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use super::{era_fill_round, era_text};

/// Height of the Win7 command bar in device-independent pixels.
pub(crate) const WIN7_CMD_BAR_DIP: i32 = 31; // 30..=32 DIP, inside the classic range

pub fn win7_command_bar_h(_cw: i32) -> i32 { sc(WIN7_CMD_BAR_DIP) }

/// One button on the Win7 command bar: a glyph, a translated label, and whether it is enabled.
#[derive(Clone, Debug, PartialEq)]
pub struct Win7Command {
    pub label: String,
    pub glyph: &'static str,
    pub id: i32,
    pub enabled: bool,
}

/// The bar's own painter state: buttons laid out for the current width.
#[derive(Clone, Default)]
pub struct Win7CommandBar {
    pub buttons: Vec<Win7Command>,
    rects: Vec<RECT>,
}

impl Win7CommandBar {
    /// The default set of commands, as Windows 7 orders them.
    pub(crate) fn default_commands() -> Vec<Win7Command> {
        vec![
            Win7Command { label: "Organize".into(), glyph: "\u{E701}", id: 1, enabled: true },
            Win7Command { label: "Include in library".into(), glyph: "\u{E8E5}", id: 2, enabled: true },
            Win7Command { label: "Share with".into(), glyph: "\u{E72D}", id: 3, enabled: true },
            Win7Command { label: "New folder".into(), glyph: "\u{E8F4}", id: 4, enabled: true },
        ]
    }

    /// Lays the buttons out left to right inside `area` and keeps the result; returns the rects.
    pub(crate) fn layout(&mut self, area: RECT, scale: f32) -> Vec<RECT> {
        let sc = |v: i32| (v as f32 * scale).round() as i32;
        let pad = sc(8);
        let gap = sc(4);
        let mut x = area.left + pad;
        let mut rects = Vec::new();
        for b in &self.buttons {
            // the button is as wide as its label plus the glyph, with a lower bound so short
            // translations never clip
            let text_w = sc(8) * b.label.chars().count() as i32 + sc(24);
            let w = text_w.max(sc(74));
            if x + w > area.right - pad { break; } // overflow: the rest is dropped, the bar never clips
            rects.push(rc(x, area.top + sc(3), x + w, area.bottom - sc(3)));
            x += w + gap;
        }
        self.rects = rects.clone();
        rects
    }

    /// Pure painter: the bar's ground, each button's bevel and its label + glyph.
    pub(crate) unsafe fn paint(&self, dc: HDC, area: RECT, hot: i32, pressed: i32, scale: f32) {
        let sc = |v: i32| (v as f32 * scale).round() as i32;
        fill(dc, area, pal().bg, 0);
        fill(dc, rc(area.left, area.bottom - 1, area.right, area.bottom), pal().line, 0); // hairline above the list
        for (b, r) in self.buttons.iter().zip(&self.rects) {
            if r.right <= r.left { continue; }
            let is_hot = b.id == hot;
            let is_pressed = b.id == pressed;
            if is_hot || is_pressed {
                let c = if is_pressed { mix(pal().accent, pal().bg, 0.25) } else { mix(pal().hover, pal().accent, 0.12) };
                era_fill_round(dc, *r, c, sc(3));
                fill(dc, rc(r.left, r.bottom - 1, r.right, r.bottom), mix(pal().line, pal().accent, 0.4), 0);
            }
            let f = kept_font(12, 400, ui_face()) as HFONT;
            let of = SelectObject(dc, f);
            let fg = if b.enabled { pal().text } else { pal().dim };
            let glyph_r = rc(r.left + sc(6), r.top, r.left + sc(26), r.bottom);
            let label_r = rc(r.left + sc(26), r.top, r.right - sc(4), r.bottom);
            let fi = kept_font(14, 400, winrust_common::style::icon_face()) as HFONT;
            SelectObject(dc, fi);
            era_text(dc, b.glyph, glyph_r, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(dc, f);
            era_text(dc, &b.label, label_r, fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            SelectObject(dc, of);
        }
    }

    /// Which command id sits under `(x, y)`, or None. Empty rects never hit.
    pub(crate) fn hit(&self, x: i32, y: i32) -> Option<i32> {
        self.rects.iter().zip(&self.buttons).find(|(r, b)| r.right > r.left && b.enabled && x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, b)| b.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_height_is_within_the_win7_range() {
        assert!((30..=32).contains(&WIN7_CMD_BAR_DIP), "{} DIP", WIN7_CMD_BAR_DIP);
        assert_eq!(win7_command_bar_h(1000), sc(31));
    }

    #[test]
    fn layout_fits_and_hit_table_agrees() {
        let mut bar = Win7CommandBar { buttons: Win7CommandBar::default_commands(), ..Default::default() };
        let area = rc(0, 0, 700, 31);
        let rects = bar.layout(area, 1.0);
        assert_eq!(rects.len(), bar.buttons.len());
        for r in &rects {
            assert!(
                r.left >= area.left && r.right <= area.right,
                "a button escaped the bar: {}..{} outside {}..{}",
                r.left, r.right, area.left, area.right
            );
            assert!(r.bottom <= area.bottom && r.top >= area.top);
        }
        for (r, b) in rects.iter().zip(&bar.buttons) {
            assert_eq!(bar.hit(r.left + 2, r.top + 2), Some(b.id), "missed hit for {}", b.label);
        }
        assert_eq!(bar.hit(-5, 5), None);
        assert_eq!(bar.hit(area.right + 5, 5), None);
    }

    #[test]
    fn narrow_bar_never_clips_buttons() {
        let mut bar = Win7CommandBar { buttons: Win7CommandBar::default_commands(), ..Default::default() };
        let area = rc(0, 0, 160, 31); // room for only one button
        let rects = bar.layout(area, 1.0);
        assert!(rects.len() < bar.buttons.len(), "narrow bar should drop the rest");
        assert!(rects.iter().all(|r| r.right <= area.right));
    }

    #[test]
    fn disabled_buttons_never_hit() {
        let mut bar = Win7CommandBar { buttons: Win7CommandBar::default_commands(), ..Default::default() };
        let area = rc(0, 0, 700, 31);
        let rects = bar.layout(area, 1.0);
        bar.buttons[0].enabled = false;
        let r0 = rects[0];
        assert_eq!(bar.hit(r0.left + 2, r0.top + 2), None);
    }
}
