/// Minimum axis length that keeps natural button widths and the right-hand controls clear.
pub(crate) const fn content_width(
    compact_n: i32,
    labeled_n: i32,
    gap: i32,
    icon_max: i32,
    label_max: i32,
    left: i32,
    right: i32,
    align_left: bool,
) -> i32 {
    let compact_n = if compact_n > 0 { compact_n } else { 0 };
    let labeled_n = if labeled_n > 0 { labeled_n } else { 0 };
    let count = compact_n + labeled_n;
    let gap_n = if count > 1 { count - 1 } else { 0 };
    let buttons = compact_n * icon_max + labeled_n * label_max + gap_n * gap;
    if align_left {
        left + buttons + right
    } else if left > right {
        left * 2 + buttons
    } else {
        right * 2 + buttons
    }
}

pub(crate) const fn centered_x(screen_w: i32, content_w: i32) -> i32 {
    (screen_w - content_w) / 2
}

pub(crate) const fn fitted_width(screen_w: i32, content_w: i32, min_w: i32) -> i32 {
    let screen_w = if screen_w > 0 { screen_w } else { 0 };
    let content_w = if content_w < screen_w { content_w } else { screen_w };
    let min_w = if min_w < screen_w { min_w } else { screen_w };
    let min_w = if min_w > 0 { min_w } else { 0 };
    if content_w > min_w { content_w } else { min_w }
}
