//! Charms bar: Win8/8.1-style side bar (hot corners, Win+C, clock toast) painted on the chosen monitor.
//! Pure geometry + state machine here; Win32 window creation lives in wnd.rs.

use super::*;

mod gesture;
mod actions;
mod clock_toast;
mod paint;
mod wnd;

pub use actions::*;
pub use clock_toast::*;
pub use gesture::{CornerKind, CornerSample, GestureStep, HotCornerState};
pub use wnd::{hide, is_open, on_hot_corner_timer, show, show_toast, toggle};
