//! A settings row with title, dim description and a trailing switch. `Space`/`Enter` toggle a
//! focused row; locked rows (installed system components) never toggle.

use crate::dpi::{DpiScale, LogicalPx, LogicalRect};
#[cfg(windows)]
use crate::theme::ThemeTokens;
#[cfg(windows)]
use crate::widgets::draw as d;
use crate::widgets::{PtP, WidgetState, is_activation_key};

#[derive(Clone, Debug)]
pub struct ToggleRow {
    pub id: usize,
    pub rect: LogicalRect,
    pub title: String,
    pub desc: String,
    pub checked: bool,
    pub locked: bool,
    pub state: WidgetState,
}

/// The switch's geometry: a `w x h` logical pill at the right edge of the row.
#[cfg_attr(not(windows), allow(dead_code))]
const SWITCH_W: f32 = 40.0;
#[cfg_attr(not(windows), allow(dead_code))]
const SWITCH_H: f32 = 20.0;

impl ToggleRow {
    pub fn new(
        id: usize,
        rect: LogicalRect,
        title: impl Into<String>,
        desc: impl Into<String>,
    ) -> ToggleRow {
        ToggleRow {
            id,
            rect,
            title: title.into(),
            desc: desc.into(),
            checked: false,
            locked: false,
            state: WidgetState::default(),
        }
    }

    pub fn with_state(mut self, checked: bool, locked: bool) -> ToggleRow {
        self.checked = checked;
        self.locked = locked;
        self
    }

    pub fn hit_test(&self, p: PtP, scale: DpiScale) -> bool {
        self.rect.contains_physical(p, scale)
    }
    pub fn on_move(&mut self, p: PtP, scale: DpiScale) -> bool {
        self.state.set_hover(self.hit_test(p, scale))
    }
    pub fn on_press(&mut self, p: PtP, scale: DpiScale) -> bool {
        let hit = self.hit_test(p, scale);
        self.state.set_pressed(hit);
        if hit {
            self.state.set_focused(true);
        }
        hit
    }
    /// `LeftUp` toggles when the click lands inside (and the row is not locked).
    pub fn on_release(&mut self, p: PtP, scale: DpiScale) -> bool {
        let clicked = self.state.pressed && self.hit_test(p, scale);
        self.state.set_pressed(false);
        if clicked {
            return self.toggle();
        }
        false
    }
    pub fn on_key(&mut self, vk: u16) -> bool {
        self.state.focused && is_activation_key(vk) && self.toggle()
    }
    pub fn blur(&mut self) {
        self.state.set_focused(false);
    }

    /// Flip `checked` unless locked; returns `true` when the value changed.
    pub fn toggle(&mut self) -> bool {
        if self.locked {
            return false;
        }
        self.checked = !self.checked;
        true
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn switch_rect(&self, scale: DpiScale) -> crate::widgets::RectP {
        let w = self.scale_switch_width(scale);
        let h = scale.to_physical(LogicalPx(SWITCH_H)).0;
        crate::widgets::RectP {
            left: self.rect.to_physical(scale).right - w - 14,
            top: (self.rect.to_physical(scale).top + self.rect.to_physical(scale).bottom) / 2
                - h / 2,
            right: self.rect.to_physical(scale).right - 14,
            bottom: (self.rect.to_physical(scale).top + self.rect.to_physical(scale).bottom) / 2
                + h / 2,
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn scale_switch_width(&self, scale: DpiScale) -> i32 {
        scale.to_physical(LogicalPx(SWITCH_W)).0
    }

    #[cfg(windows)]
    pub fn paint(
        &self,
        hdc: windows_sys::Win32::Graphics::Gdi::HDC,
        tokens: &ThemeTokens,
        scale: DpiScale,
    ) {
        let r = self.rect.to_physical(scale);
        if self.state.hover {
            d::fill_rect(hdc, r, tokens.hover);
        }
        let title_r = crate::widgets::RectP {
            left: r.left + 16,
            top: r.top + 4,
            right: r.right - self.scale_switch_width(scale) - 20,
            bottom: (r.top + r.bottom) / 2,
        };
        d::draw_text_rect(
            hdc,
            title_r,
            &self.title,
            if self.locked { tokens.dim } else { tokens.text },
            d::TEXT_LEFT_ELLIPSIS,
        );
        let desc_r = crate::widgets::RectP {
            left: r.left + 16,
            top: (r.top + r.bottom) / 2,
            right: title_r.right,
            bottom: r.bottom - 4,
        };
        d::draw_text_rect(hdc, desc_r, &self.desc, tokens.dim, d::TEXT_LEFT_ELLIPSIS);

        let sw = self.switch_rect(scale);
        let (knob_fill, knob_text) = if self.checked {
            (tokens.accent, tokens.on_accent)
        } else {
            (tokens.bg, tokens.dim)
        };
        d::fill_rect(hdc, sw, knob_fill);
        d::draw_border(
            hdc,
            sw,
            if self.locked { tokens.dim } else { tokens.line },
            1,
        );
        let mark = if self.checked { "\u{2713}" } else { "" };
        d::draw_text_rect(hdc, sw, mark, knob_text, d::TEXT_CENTER_ELLIPSIS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> ToggleRow {
        ToggleRow::new(
            14,
            LogicalRect::new(0.0, 100.0, 600.0, 44.0),
            "Desktop icons",
            "Keep the old ones",
        )
        .with_state(false, false)
    }

    #[test]
    fn click_toggles_when_unlocked() {
        let scale = DpiScale::STANDARD;
        let mut r = row();
        assert!(r.on_press(PtP { x: 100, y: 120 }, scale));
        assert!(r.on_release(PtP { x: 100, y: 120 }, scale));
        assert!(r.checked);
        assert!(!r.on_release(PtP { x: 100, y: 120 }, scale)); // no press pending
    }

    #[test]
    fn locked_rows_never_toggle() {
        let mut r = row().with_state(true, true);
        assert!(!r.toggle());
        assert!(r.checked);
        let scale = DpiScale::STANDARD;
        assert!(r.on_press(PtP { x: 100, y: 120 }, scale));
        assert!(!r.on_release(PtP { x: 100, y: 120 }, scale));
        assert!(r.checked);
    }

    #[test]
    fn key_toggle_needs_focus() {
        let mut r = row();
        assert!(!r.on_key(0x20));
        r.state.set_focused(true);
        assert!(r.on_key(0x20));
        assert!(r.checked);
    }

    #[test]
    fn switch_geometry_follows_dpi() {
        let r = row();
        let s1 = r.switch_rect(DpiScale::STANDARD);
        let s2 = r.switch_rect(DpiScale::new(192));
        assert!(s2.width() > s1.width());
        assert_eq!(s1.height(), 20);
        assert_eq!(s2.height(), 40);
    }
}
