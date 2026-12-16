//! Widgets: shared state types and drawing helpers, then the concrete controls.
//!
//! Geometry lives in logical pixels ([`crate::dpi::LogicalRect`]); hit testing happens in
//! device pixels because the mouse arrives in those. Paint helpers are `#[cfg(windows)]`;
//! state machines are pure and unit tested everywhere.

pub mod button;
pub mod card;
pub mod text_input;
pub mod toggle_row;
pub mod virtual_list;

pub use button::{Button, ButtonKind};
pub use card::ModeCard;
pub use text_input::TextInput;
pub use toggle_row::ToggleRow;
pub use virtual_list::VirtualList;

/// A point in device pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PtP {
    pub x: i32,
    pub y: i32,
}

/// A rectangle in device pixels (Win32 layout).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RectP {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectP {
    pub const EMPTY: RectP = RectP {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }
    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }
    pub fn contains(&self, p: PtP) -> bool {
        p.x >= self.left && p.x < self.right && p.y >= self.top && p.y < self.bottom
    }
    /// Shrink by `dx`/`dy` on each side (device pixels).
    pub fn inset(&self, dx: i32, dy: i32) -> RectP {
        let left = self.left + dx;
        let top = self.top + dy;
        RectP {
            left,
            top,
            right: (self.right - dx).max(left),
            bottom: (self.bottom - dy).max(top),
        }
    }
}

/// Mouse activity, translated from `WM_*` in [`crate::window`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MouseEv {
    Move,
    LeftDown,
    LeftUp,
    LeftDouble,
    Wheel { delta: i32 },
    Leave,
}

/// Hover/press/focus bookkeeping shared by every interactive widget.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WidgetState {
    pub hover: bool,
    pub pressed: bool,
    pub focused: bool,
}

impl WidgetState {
    /// Returns `true` when the hover state changed (the caller repaints).
    pub fn set_hover(&mut self, on: bool) -> bool {
        if self.hover != on {
            self.hover = on;
            true
        } else {
            false
        }
    }
    pub fn set_pressed(&mut self, on: bool) {
        self.pressed = on;
    }
    pub fn set_focused(&mut self, on: bool) -> bool {
        if self.focused != on {
            self.focused = on;
            true
        } else {
            false
        }
    }
}

/// `Space` or `Enter` activates a focused widget.
pub fn is_activation_key(vk: u16) -> bool {
    vk == 0x20 /* VK_SPACE */ || vk == 0x0D /* VK_RETURN */
}

#[cfg(windows)]
mod draw {
    use windows_sys::Win32::Foundation::COLORREF;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateSolidBrush, DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
        DeleteObject, DrawTextW, FillRect, HDC, SetBkMode, SetTextColor, TRANSPARENT,
    };

    use super::RectP;
    use crate::render::gdi::OwnedPen;

    pub const TEXT_CENTER: u32 = DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX;
    pub const TEXT_CENTER_ELLIPSIS: u32 = TEXT_CENTER | DT_END_ELLIPSIS;
    pub const TEXT_LEFT: u32 = DT_SINGLELINE | DT_NOPREFIX;
    pub const TEXT_LEFT_ELLIPSIS: u32 = TEXT_LEFT | DT_END_ELLIPSIS;

    pub fn fill_rect(hdc: HDC, rect: RectP, color: COLORREF) {
        unsafe {
            let brush = CreateSolidBrush(color);
            let r = windows_sys::Win32::Foundation::RECT {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            };
            FillRect(hdc, &r, brush);
            DeleteObject(brush);
        }
    }

    /// Rectangle outline of `width` device pixels, inside `rect`.
    pub fn draw_border(hdc: HDC, rect: RectP, color: COLORREF, width: i32) {
        let _pen = OwnedPen::select(hdc, width.max(1), color);
        unsafe {
            windows_sys::Win32::Graphics::Gdi::Rectangle(
                hdc,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
            );
        }
    }

    /// Text drawn inside `rect` with the currently selected font; `flags` are `DT_*` bits.
    pub fn draw_text_rect(hdc: HDC, rect: RectP, s: &str, color: COLORREF, flags: u32) {
        unsafe {
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, color);
            let wide = crate::text::WideStr::new(s);
            let mut r = windows_sys::Win32::Foundation::RECT {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            };
            DrawTextW(hdc, wide.as_ptr(), -1, &mut r, flags);
        }
    }

    /// Convenience: fill + single centered text.
    pub fn fill_and_center_text(hdc: HDC, rect: RectP, bg: COLORREF, s: &str, color: COLORREF) {
        fill_rect(hdc, rect, bg);
        draw_text_rect(hdc, rect, s, color, TEXT_CENTER_ELLIPSIS);
    }
}

#[cfg(windows)]
pub use draw::{
    TEXT_CENTER, TEXT_CENTER_ELLIPSIS, TEXT_LEFT, TEXT_LEFT_ELLIPSIS, draw_border, draw_text_rect,
    fill_and_center_text, fill_rect,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_contains_and_inset() {
        let r = RectP {
            left: 10,
            top: 10,
            right: 110,
            bottom: 50,
        };
        assert!(r.contains(PtP { x: 10, y: 10 }));
        assert!(r.contains(PtP { x: 109, y: 49 }));
        assert!(!r.contains(PtP { x: 110, y: 49 }));
        let i = r.inset(5, 5);
        assert_eq!((i.left, i.top, i.right, i.bottom), (15, 15, 105, 45));
        let neg = r.inset(100, 0);
        assert!(neg.right >= neg.left);
    }

    #[test]
    fn activation_keys() {
        assert!(is_activation_key(0x20));
        assert!(is_activation_key(0x0D));
        assert!(!is_activation_key(0x09)); // Tab navigates, never activates
    }

    #[test]
    fn widget_state_reports_changes_once() {
        let mut s = WidgetState::default();
        assert!(s.set_hover(true));
        assert!(!s.set_hover(true));
        assert!(s.set_focused(true));
        s.set_pressed(true);
        assert!(s.pressed);
    }
}
