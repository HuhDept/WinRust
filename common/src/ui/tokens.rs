//! Dimensions are logical pixels at 96 DPI. Keep painting and hit testing in sync.
//! See docs/task-manager-audit.md for layout and verification.

pub mod space {
    pub const TIGHT: i32 = 4;
    pub const SMALL: i32 = 6;
    pub const COMPACT: i32 = 8;
    pub const CONTROL: i32 = 12;
    pub const PANEL: i32 = 16;
    pub const GROUP: i32 = 18;
    pub const PAGE: i32 = 24;
}

pub const SIDE: i32 = 264;
pub const HEAD: i32 = 84;
pub const COL_MAX: i32 = 860;
pub const ROW_H: i32 = 52;
pub const FIELD_H: i32 = 32;
pub const FORM_PAD: i32 = space::GROUP;
pub const CONTROL_INSET: i32 = (ROW_H - FIELD_H) / 2;
pub const GROUP_EDGE: i32 = FORM_PAD - CONTROL_INSET;
// Align the side margins of a row highlight with its outer top/bottom margin.
pub const HIGHLIGHT_X: i32 = GROUP_EDGE + space::TIGHT;
pub const PICK_ROW: i32 = 36;

pub mod nav {
    use super::*;
    pub const SEARCH: (i32, i32) = (54, 54 + FIELD_H);
    pub const TOP: i32 = SEARCH.1 + 10;
    pub const ITEM_H: i32 = 32;
    pub const ITEM_GAP: i32 = space::TIGHT;
    pub const ITEM_STEP: i32 = ITEM_H + ITEM_GAP;
    pub const ICON_SLOT: i32 = 36;
}

pub mod panel {
    use super::*;
    pub const PART_GAP: i32 = 10;
    pub const CARD_GAP: i32 = space::CONTROL;
}

pub mod control {
    use super::*;
    pub const TEXT_PAD: i32 = space::CONTROL;
    pub const ICON_SLOT: i32 = 34;
    pub const LABEL_GAP: i32 = 10;
    pub const SWITCH_W: i32 = 40;
    pub const SWITCH_H: i32 = 20;
    pub const SWITCH_INSET: i32 = space::TIGHT;
}

pub mod scrollbar {
    // Scale width once, independently of the position of either pane.
    pub const WIDTH: i32 = 3;
    pub const INSET: i32 = 5;
    pub const HIT_WIDTH: i32 = WIDTH + 2 * INSET;
}

pub mod dialog {
    use super::*;
    pub const WIDTH: i32 = 464;
    pub const BUTTON: i32 = FIELD_H * 3;
}

/// GDI+ helpers accept diameters, not radii. Square themes resolve these to zero.
pub mod diameter {
    pub const GROUP: i32 = 16;
    pub const CONTROL: i32 = 10;
    pub const SMALL_BUTTON: i32 = 8;
}

pub mod surface {
    pub const CLOSE_HOVER: u32 = crate::style::rgb(196, 43, 28);
    pub const ON_CLOSE: u32 = crate::style::rgb(255, 255, 255);
    pub const CAPTION_HOVER: f32 = 0.12;
    pub const CAPTION_PRESSED: f32 = 0.6;
    // The compositor scales the system border. Keep its color near the canvas.
    pub const WINDOW_EDGE: f32 = 0.08;
    pub const GROUP: f32 = 0.07;
    pub const FIELD_LIGHT: f32 = 0.085;
    pub const FIELD_DARK: f32 = 0.105;
    pub const BANNER_DARK: f32 = 0.077;
    pub const OPTION_HOVER: f32 = 0.075;
    pub const ROW_HOVER: f32 = 0.055;
    pub const NAV_SELECTION: f32 = 0.085;
    pub const RULE: f32 = 0.09;
    // Leave a small margin over the minimum to accommodate channel rounding.
    pub const TEXT_TARGET: f32 = 4.6;
    pub const CONTROL_TARGET: f32 = 3.1;
}

pub mod type_scale {
    #[derive(Clone, Copy)]
    pub struct Size(f32);
    impl Size {
        pub const fn px(self) -> f32 { self.0 }
    }
    pub const REGULAR: i32 = 400;
    pub const SEMIBOLD: i32 = 600;
    pub const PAGE: Size = Size(25.0);
    pub const SECTION: Size = Size(17.0);
    pub const APP_TITLE: Size = Size(16.0);
    pub const BODY: Size = Size(14.5);
    pub const COMPACT: Size = Size(13.5);
    pub const HELPER: Size = Size(12.5);
}

pub mod glyph_size {
    #[derive(Clone, Copy)]
    pub struct Size(f32);
    impl Size {
        pub const fn px(self) -> f32 { self.0 }
    }
    pub const CAPTION: Size = Size(10.0);
    pub const CHECK: Size = Size(13.0);
    pub const NAV: Size = Size(16.0);
}

/// Bottom prompts, notifications and the display-mode countdown.
pub mod banner {
    pub const WIDTH: i32 = 620;
}

pub mod text_entry {
    use super::*;
    pub const APPS_SEARCH_W: i32 = 320;
    pub const UNDERLINE: i32 = space::TIGHT / 2;
}