//! A GDI button: hover/press/focus states, `Space`/`Enter` activation, three kinds.

use crate::dpi::{DpiScale, LogicalRect};
use crate::theme::ThemeTokens;
#[cfg(windows)]
use crate::widgets::draw as d;
use crate::widgets::{PtP, WidgetState, is_activation_key};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonKind {
    /// Accent fill, `on_accent` text — the primary action.
    Primary,
    /// Thin border, theme text — secondary actions.
    Ghost,
    /// `BAD`-coloured border — destructive actions.
    Danger,
}

#[derive(Clone, Debug)]
pub struct Button {
    pub id: usize,
    pub rect: LogicalRect,
    pub label: String,
    pub kind: ButtonKind,
    pub state: WidgetState,
}

impl Button {
    pub fn new(id: usize, rect: LogicalRect, label: impl Into<String>, kind: ButtonKind) -> Button {
        Button {
            id,
            rect,
            label: label.into(),
            kind,
            state: WidgetState::default(),
        }
    }

    pub fn hit_test(&self, p: PtP, scale: DpiScale) -> bool {
        self.rect.contains_physical(p, scale)
    }

    /// Returns `true` when the hover state changed (caller repaints).
    pub fn on_move(&mut self, p: PtP, scale: DpiScale) -> bool {
        let hit = self.hit_test(p, scale);
        self.state.set_hover(hit)
    }

    /// `LeftDown`: press if inside. Returns `true` when state changed.
    pub fn on_press(&mut self, p: PtP, scale: DpiScale) -> bool {
        let hit = self.hit_test(p, scale);
        self.state.set_pressed(hit);
        if hit {
            self.state.set_focused(true);
        }
        hit
    }

    /// `LeftUp`: activates when the press started inside and the release lands inside too.
    pub fn on_release(&mut self, p: PtP, scale: DpiScale) -> bool {
        let activated = self.state.pressed && self.hit_test(p, scale);
        self.state.set_pressed(false);
        activated
    }

    /// Keyboard activation on `Space`/`Enter` while focused.
    pub fn on_key(&mut self, vk: u16) -> bool {
        self.state.focused && is_activation_key(vk)
    }

    /// Release focus (e.g. when another widget takes it).
    pub fn blur(&mut self) {
        self.state.set_focused(false);
    }

    /// Colors for the current state.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn colors(&self, tokens: &ThemeTokens) -> (u32, u32, u32) {
        // (fill, border, text)
        let focus_ring = if self.state.focused {
            Some(tokens.accent)
        } else {
            None
        };
        let fill = if self.state.pressed {
            match self.kind {
                ButtonKind::Primary => tokens.active,
                _ => tokens.active,
            }
        } else if self.state.hover {
            match self.kind {
                ButtonKind::Primary => tokens.accent,
                _ => tokens.hover,
            }
        } else {
            match self.kind {
                ButtonKind::Primary => tokens.accent,
                _ => tokens.bg,
            }
        };
        let border = match (self.kind, focus_ring) {
            (_, Some(accent)) => accent,
            (ButtonKind::Ghost, None) => tokens.line,
            (ButtonKind::Danger, None) => crate::theme::BAD,
            (ButtonKind::Primary, None) => tokens.accent,
        };
        let text = match self.kind {
            ButtonKind::Primary => tokens.on_accent,
            _ => tokens.text,
        };
        (fill, border, text)
    }

    #[cfg(windows)]
    pub fn paint(
        &self,
        hdc: windows_sys::Win32::Graphics::Gdi::HDC,
        tokens: &ThemeTokens,
        scale: DpiScale,
    ) {
        let r = self.rect.to_physical(scale);
        let (fill, border, text) = self.colors(tokens);
        d::fill_rect(hdc, r, fill);
        d::draw_border(hdc, r, border, if self.state.focused { 2 } else { 1 });
        d::draw_text_rect(
            hdc,
            r.inset(8, 0),
            &self.label,
            text,
            d::TEXT_CENTER_ELLIPSIS,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeId;

    fn button() -> Button {
        Button::new(
            11,
            LogicalRect::new(10.0, 10.0, 100.0, 30.0),
            "Express",
            ButtonKind::Primary,
        )
    }

    #[test]
    fn press_release_activates_once() {
        let scale = DpiScale::STANDARD;
        let mut b = button();
        assert!(b.on_press(PtP { x: 50, y: 25 }, scale));
        assert!(!b.on_release(PtP { x: 500, y: 25 }, scale)); // slid off: no activation
        assert!(b.on_press(PtP { x: 50, y: 25 }, scale));
        assert!(b.on_release(PtP { x: 50, y: 25 }, scale));
        assert!(!b.state.pressed);
    }

    #[test]
    fn keyboard_activation_needs_focus() {
        let mut b = button();
        assert!(!b.on_key(0x20)); // no focus yet
        b.state.set_focused(true);
        assert!(b.on_key(0x20)); // Space
        assert!(b.on_key(0x0D)); // Enter
        assert!(!b.on_key(0x09)); // Tab never activates
        b.blur();
        assert!(!b.on_key(0x20));
    }

    #[test]
    fn primary_uses_accent_tokens() {
        let b = button();
        let tokens = ThemeId::Ruby.tokens();
        let (fill, _border, text) = b.colors(&tokens);
        assert_eq!(fill, tokens.accent);
        assert_eq!(text, tokens.on_accent);
    }

    #[test]
    fn ghost_hover_changes_fill() {
        let mut ghost = Button::new(
            1,
            LogicalRect::new(0.0, 0.0, 10.0, 10.0),
            "b",
            ButtonKind::Ghost,
        );
        let tokens = ThemeId::Terminal.tokens();
        assert_eq!(ghost.colors(&tokens).0, tokens.bg);
        assert!(ghost.on_move(PtP { x: 5, y: 5 }, DpiScale::STANDARD));
        assert_eq!(ghost.colors(&tokens).0, tokens.hover);
    }
}
