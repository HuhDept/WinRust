//! Design tokens for Settings and Shortcuts. Dimensions are logical pixels at 96 DPI.
//! Keep measurements, painting, scrolling and hit testing on the same tokens.
//! See docs/settings-design.md for ownership and verification.

pub mod space {
    pub const TIGHT: i32 = 4;
    pub const SMALL: i32 = 6;
    pub const COMPACT: i32 = 8;
    pub const CONTROL: i32 = 12;
    pub const PANEL: i32 = 16;
    pub const GROUP: i32 = 18;
    pub const PAGE: i32 = 24;
}

// Layout values imported at the crate root are used by both input and paint.
pub const SIDE: i32 = 264;
pub const HEAD: i32 = 84;
pub const ROWS_TOP: i32 = HEAD + space::TIGHT;
pub const COL_MAX: i32 = 860;
pub const ROW_H: i32 = 52;
pub const DETAIL_H: i32 = 34;
pub const DETAIL_INDENT: i32 = 26;
pub const SIDE_BTN: i32 = 34;
pub const FIELD_H: i32 = 32;
pub const FORM_PAD: i32 = space::GROUP;
pub const CONTROL_INSET: i32 = (ROW_H - FIELD_H) / 2;
pub const GROUP_EDGE: i32 = FORM_PAD - CONTROL_INSET;
// Align the side margins of a row highlight with its outer top/bottom margin.
pub const HIGHLIGHT_X: i32 = GROUP_EDGE + space::TIGHT;
pub const MENU_GROUP_H: i32 = FIELD_H + 2 * space::SMALL;
pub const PICK_ROW: i32 = 36;
pub const PICK_MAX: usize = 8;

pub mod nav {
    use super::*;
    pub const SEARCH: (i32, i32) = (54, 54 + FIELD_H);
    pub const TOP: i32 = SEARCH.1 + 10;
    pub const ITEM_H: i32 = 32;
    pub const ITEM_GAP: i32 = space::TIGHT;
    pub const ITEM_STEP: i32 = ITEM_H + ITEM_GAP;
    pub const FOOTER_H: i32 = 48;
    pub const GROUP_H: i32 = 22;
    pub const GROUP_GAP: i32 = space::SMALL;
    pub const ICON_SLOT: i32 = 36;
    pub const EXTERNAL: &str = "\u{E8A7}";
    pub const SEARCH_ICON: i32 = 30;
    pub const HINT_END: i32 = 10;
    pub const HINT_START: i32 = HINT_END + 40;
    pub const FOOTER_GAP: i32 = space::SMALL;
    pub const BACK_ICON: i32 = 24;
    pub const BACK_WIDTH: i32 = BACK_ICON + space::COMPACT;
    pub const BACK_SIZE: i32 = BACK_WIDTH + space::TIGHT;
}

pub mod panel {
    use super::*;
    pub const OVERVIEW_TOP: i32 = HEAD + 20;
    pub const OVERVIEW_GAP: i32 = 14;
    pub const OVERVIEW_PAD: i32 = space::PANEL;
    pub const TWO_COLUMNS: i32 = 600;
    pub const SOUND_H: i32 = 172;
    pub const POWER_H: i32 = 88;
    pub const DISPLAY_H: i32 = SOUND_H + OVERVIEW_GAP + POWER_H;
    pub const WIDE_H: i32 = 86;
    pub const PART_GAP: i32 = 10;
    pub const CARD_COLUMNS_AT: i32 = 620;
    pub const CARD_TOP: i32 = HEAD + space::CONTROL;
    pub const CARD_H: i32 = 92;
    pub const CARD_GAP: i32 = space::CONTROL;
}

pub mod control {
    use super::*;
    pub const TEXT_PAD: i32 = space::CONTROL;
    pub const ICON_SLOT: i32 = 34;
    pub const FIELD_MAX: i32 = 216;
    pub const LABEL_GAP: i32 = 10;
    pub const SWITCH_W: i32 = 40;
    pub const SWITCH_H: i32 = 20;
    pub const SWITCH_INSET: i32 = space::TIGHT;
    pub const SWITCH_SLOT: i32 = SWITCH_W + space::GROUP;
    pub const SLIDER_MAX: i32 = 240;
    pub const SLIDER_END: i32 = 76;
    pub const TRACK_H: i32 = 4;
    pub const THUMB_RADIUS: i32 = 10;
    pub const THUMB_NORMAL: i32 = 6;
    pub const THUMB_HOT: i32 = 8;
    pub const THUMB_HELD: i32 = 5;
    pub const HINT_INSET: i32 = 7;
    pub const LABEL_BOTTOM: i32 = ROW_H / 2 + 3;
    pub const HINT_TOP: i32 = ROW_H / 2 + 1;
}

pub mod scrollbar {
    // Scale width once, independently of the position of either pane.
    pub const WIDTH: i32 = 3;
    pub const INSET: i32 = 5;
    pub const HIT_WIDTH: i32 = WIDTH + 2 * INSET;
}

pub mod capacity {
    use super::*;
    pub const HEIGHT: i32 = 3;
    pub const GAP: i32 = space::TIGHT;
    pub const NAME_MIN: i32 = 116;
    pub const TRACK_ALPHA: f32 = 0.14;
    pub const USED_ALPHA: f32 = 0.80;
    pub const WARNING: f64 = 0.92;
}

pub mod dialog {
    use super::*;
    pub const WIDTH: i32 = 464;
    pub const BUTTON: i32 = FIELD_H * 3;
    pub const SPECTRUM: i32 = FIELD_H * 5;
    pub const HUE: i32 = space::PANEL;
    pub const MARKER: i32 = space::COMPACT;
    pub const FOCUS_WIDTH: i32 = FIELD_H;
    pub const FOCUS_GAP: i32 = space::SMALL / 2;
}

pub mod font_picker {
    use super::*;
    pub use super::dialog::{WIDTH, BUTTON};
    pub const PREVIEW: i32 = 2 * ROW_H - space::CONTROL;
    pub const ROWS: i32 = 6;
}

pub mod popup {
    use super::*;
    pub const PAD: i32 = space::SMALL;
    pub const GAP: i32 = space::TIGHT;
    pub const VIEW_MARGIN: i32 = space::CONTROL;

    // Scale the whole offset once. Rounding each row separately drifts at custom DPI.
    pub fn item_edge(index: usize, dpi: i32) -> i32 {
        (PAD + PICK_ROW * index as i32) * dpi / 96
    }
    pub const MIN_W: i32 = 150;
    pub const MAX_W: i32 = 400;
    pub const EXTRA_W: i32 = control::TEXT_PAD + control::ICON_SLOT + control::LABEL_GAP;
    pub const OPEN_MS: u32 = 180;
    pub const SHADOW_Y: i32 = 3;
    pub const SHADOW_SPREAD: i32 = 10;
    pub const LIGHT_STEP: f32 = 0.0018;
    pub const DARK_STEP: f32 = 0.0032;
}

/// GDI+ helpers accept diameters, not radii. Square themes resolve these to zero.
pub mod diameter {
    pub const GROUP: i32 = 16;
    pub const OVERVIEW: i32 = 18;
    pub const CONTROL: i32 = 10;
    pub const SMALL_BUTTON: i32 = 8;
    pub const MENU_ITEM: i32 = 7;
    pub const FOCUS: i32 = 20;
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
    pub const CLOCK: Size = Size(15.0);
    pub const BODY: Size = Size(14.5);
    pub const LINK: Size = Size(14.0);
    pub const COMPACT: Size = Size(13.5);
    pub const DETAIL: Size = Size(13.0);
    pub const HELPER: Size = Size(12.5);
    pub const CAPTION: Size = Size(12.0);
    pub const PREVIEW_LABEL: Size = Size(11.5);
    pub const BADGE: Size = Size(11.0);
    pub const PREVIEW: Size = Size(9.5);
    pub const PREVIEW_SMALL: Size = Size(8.5);
    pub const FONT_SAMPLE: i32 = 24;
    pub const SECURITY_TITLE: [f32; 6] = [COMPACT.px(), HELPER.px(), PREVIEW_LABEL.px(), 10.5, 10.0, 9.0];
}

pub mod glyph_size {
    #[derive(Clone, Copy)]
    pub struct Size(f32);
    impl Size {
        pub const fn px(self) -> f32 { self.0 }
    }
    pub const MINI_ARROW: Size = Size(9.0);
    pub const CAPTION: Size = Size(10.0);
    pub const PREVIEW: Size = Size(10.5);
    pub const SMALL: Size = Size(11.0);
    pub const POWER: Size = Size(11.5);
    pub const CHEVRON: Size = Size(12.0);
    pub const CHECK: Size = Size(13.0);
    pub const ACTION: Size = Size(14.0);
    pub const BUTTON: Size = Size(15.0);
    pub const NAV: Size = Size(16.0);
    pub const TILE: Size = Size(18.0);
    pub const CATEGORY: Size = Size(19.0);
}

/// Bottom prompts, notifications and the display-mode countdown.
pub mod banner {
    use super::*;
    pub const WIDTH: i32 = 620;
    pub const LABEL: i32 = 2 * space::GROUP + space::COMPACT;
    pub const TITLE: i32 = space::GROUP + space::TIGHT;
    pub const PROMPT_HEIGHT: i32 = 2 * FORM_PAD + TITLE + space::COMPACT + FIELD_H;
    pub const HEIGHT: i32 = 2 * FORM_PAD + LABEL + space::CONTROL + FIELD_H;
    pub const MESSAGE_H: i32 = 2 * FORM_PAD + LABEL;
    pub const ACTION_W: i32 = 180;
}

pub mod text_entry {
    use super::*;
    pub const APPS_SEARCH_W: i32 = 320;
    pub const UNDERLINE: i32 = space::TIGHT / 2;
}
