//! Window sheet filtering for Aero Peek glass-sheet tracing.
//! Excludes cloaked windows, toolwindows, topbar/flyouts, self overlays and minimized.

/// A candidate window evaluated for inclusion in the Aero Peek sheet set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowCandidate {
    pub hwnd: isize,
    pub cloaked: bool,
    pub is_toolwindow: bool,
    pub is_topbar_or_flyout: bool,
    pub is_self_overlay: bool,
    pub minimized: bool,
    pub frame_bounds: (i32, i32, i32, i32),
}

/// Filters peek sheets, excluding windows that must not contribute to the
/// glass-sheet silhouette:
/// - cloaked (DWM-cloaked / invisible)
/// - toolwindows
/// - topbar or flyout windows (self)
/// - self overlays (0 auto-recursion DWM)
/// - minimized
///
/// Returns the `DWMWA_EXTENDED_FRAME_BOUNDS` rectangles of the remaining sheets.
pub fn filter_peek_sheets(candidates: &[WindowCandidate]) -> Vec<(i32, i32, i32, i32)> {
    candidates
        .iter()
        .filter(|c| {
            !c.cloaked
                && !c.is_toolwindow
                && !c.is_topbar_or_flyout
                && !c.is_self_overlay
                && !c.minimized
        })
        .map(|c| c.frame_bounds)
        .collect()
}
