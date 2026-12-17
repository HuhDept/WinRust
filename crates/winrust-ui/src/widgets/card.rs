//! A selectable card (the installer's `Express` / `Custom` / `Safe mode` tiles): title,
//! description, a check mark when selected, hover and focus states.

use crate::dpi::{DpiScale, LogicalRect};
#[cfg(windows)]
use crate::theme::ThemeTokens;
#[cfg(windows)]
use crate::widgets::draw as d;
use crate::widgets::{PtP, WidgetState, is_activation_key};

#[derive(Clone, Debug)]
pub struct ModeCard {
    pub id: usize,
    pub rect: LogicalRect,
    pub title: String,
    pub desc: String,
    pub selected: bool,
    pub state: WidgetState,
}

impl ModeCard {
    pub fn new(
        id: usize,
        rect: LogicalRect,
        title: impl Into<String>,
        desc: impl Into<String>,
    ) -> ModeCard {
        ModeCard {
            id,
            rect,
            title: title.into(),
            desc: desc.into(),
            selected: false,
            state: WidgetState::default(),
        }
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
    pub fn on_release(&mut self, p: PtP, scale: DpiScale) -> bool {
        let activated = self.state.pressed && self.hit_test(p, scale);
        self.state.set_pressed(false);
        activated
    }
    /// `Space`/`Enter` select the focused card.
    pub fn on_key(&mut self, vk: u16) -> bool {
        self.state.focused && is_activation_key(vk)
    }
    pub fn blur(&mut self) {
        self.state.set_focused(false);
    }
    pub fn set_selected(&mut self, on: bool) {
        self.selected = on;
    }

    #[cfg(windows)]
    pub fn paint(
        &self,
        hdc: windows_sys::Win32::Graphics::Gdi::HDC,
        tokens: &ThemeTokens,
        scale: DpiScale,
    ) {
        let r = self.rect.to_physical(scale);
        let bg = if self.state.hover || self.state.focused {
            tokens.hover
        } else {
            tokens.bg
        };
        d::fill_rect(hdc, r, bg);
        // accent edge for the selected card
        let edge_w = if self.selected { 3 } else { 1 };
        d::draw_border(
            hdc,
            r,
            if self.selected {
                tokens.accent
            } else {
                tokens.line
            },
            edge_w,
        );
        let title_r = r.inset(16, 12);
        d::draw_text_rect(
            hdc,
            title_r,
            &self.title,
            tokens.text,
            d::TEXT_LEFT_ELLIPSIS,
        );
        let desc_r = desc_rect(r);
        d::draw_text_rect(hdc, desc_r, &self.desc, tokens.dim, d::TEXT_LEFT_ELLIPSIS);
        if self.selected {
            let tick_r = tick_rect(r);
            d::draw_text_rect(
                hdc,
                tick_r,
                "\u{2713}",
                tokens.accent,
                d::TEXT_CENTER_ELLIPSIS,
            );
        }
    }
}

#[cfg(windows)]
fn desc_rect(r: crate::widgets::RectP) -> crate::widgets::RectP {
    crate::widgets::RectP {
        left: r.left + 16,
        top: r.top + 34,
        right: r.right - 16,
        bottom: r.bottom - 8,
    }
}

#[cfg(windows)]
fn tick_rect(r: crate::widgets::RectP) -> crate::widgets::RectP {
    crate::widgets::RectP {
        left: r.right - 34,
        top: r.top + 8,
        right: r.right - 10,
        bottom: r.bottom - 8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> ModeCard {
        ModeCard::new(
            12,
            LogicalRect::new(0.0, 0.0, 200.0, 80.0),
            "Express",
            "Recommended",
        )
    }

    #[test]
    fn click_selects_via_release() {
        let scale = DpiScale::STANDARD;
        let mut c = card();
        assert!(c.on_press(PtP { x: 100, y: 40 }, scale));
        assert!(c.on_release(PtP { x: 100, y: 40 }, scale));
        c.set_selected(true);
        assert!(c.selected);
    }

    #[test]
    fn key_activation_requires_focus() {
        let mut c = card();
        assert!(!c.on_key(0x0D));
        c.state.set_focused(true);
        assert!(c.on_key(0x0D));
        assert!(c.on_key(0x20));
        assert!(!c.on_key(0x09));
    }

    #[test]
    fn hover_only_inside() {
        let scale = DpiScale::new(192); // 2x
        let mut c = card(); // logical 200x80 -> device 400x160
        assert!(c.on_move(PtP { x: 300, y: 100 }, scale)); // changed -> true
        assert!(c.state.hover);
        assert!(c.on_move(PtP { x: 500, y: 100 }, scale)); // changed -> true
        assert!(!c.state.hover);
    }
}
