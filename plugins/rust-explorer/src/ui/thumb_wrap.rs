//! Thumbnail card geometry, color styling, and explicit `\n`-separated label wrapping helpers.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

/// Visible painted card of an `LV_VIEW_ICON` thumbnail cell: insets horizontally by half of
/// `compact::cur().grid_gap_x` so adjacent cards always have a crisp clickable empty channel between them
/// for marquee drag-selection (ComCtl32 v6 always stretches `LVIR_BOUNDS` edge-to-edge to full `cx`).
pub(crate) fn thumb_card_rect(item: RECT) -> RECT {
    let gx = sc(compact::cur().grid_gap_x) / 2;
    let w = item.right - item.left;
    let inset_x = if w > gx * 2 + sc(32) { gx } else { 0 };
    rc(item.left + inset_x, item.top, item.right - inset_x, item.bottom)
}

/// Shared `(fill, optional_border)` colors for thumbnail cards and their expanded-label extension,
/// guaranteeing zero color seam across light mode, dark mode, hot-selected, and focused states.
pub(crate) fn thumb_card_colors(sel: bool, hot: bool, focus: bool, copied: bool) -> (u32, Option<u32>) {
    let base = listbg();
    let bg = card_bg(sel, hot, focus);
    let border = if copied {
        Some(mix(base, pal().accent, 0.55))
    } else if sel {
        Some(mix(base, if focus { pal().accent } else { pal().dim }, if hot { 0.62 } else { 0.48 }))
    } else if hot {
        Some(mix(base, pal().text, 0.14))
    } else {
        None
    };
    (bg, border)
}

/// Label under an unselected thumbnail: `name` wrapped to at most two explicit `\n`-separated lines fitting
/// `thumb_text_w()`, with a trailing `…` only when more than two lines are needed. Explicit `\n` breaks ensure
/// ComCtl32 always sizes `LVIR_BOUNDS` to the exact 2-line height even though `cx` includes the marquee gutter.
pub(crate) unsafe fn thumb_label(list: HWND, name: &str) -> String {
    let dc = GetDC(list);
    let old = SelectObject(dc, SendMessageW(list, WM_GETFONT, 0, 0) as HGDIOBJ);
    let (label, _, _) = wrap_thumb_text(dc, name, thumb_text_w(), Some(2));
    SelectObject(dc, old);
    ReleaseDC(list, dc);
    label
}

/// Complete label for a selected thumbnail: `name` wrapped into explicit `\n`-separated lines fitting
/// `thumb_text_w()` with NO truncation, so ComCtl32 sizes `LVIR_BOUNDS` accurately for 1–6 lines and
/// `draw_expanded_selected_label` seamlessly extends beyond ComCtl32's 6-line cap.
pub(crate) unsafe fn thumb_expanded_label(list: HWND, name: &str) -> String {
    let dc = GetDC(list);
    let old = SelectObject(dc, SendMessageW(list, WM_GETFONT, 0, 0) as HGDIOBJ);
    let (label, _, _) = wrap_thumb_text(dc, name, thumb_text_w(), None);
    SelectObject(dc, old);
    ReleaseDC(list, dc);
    label
}

/// Longest prefix of `chars` whose single-line pixel width fits within `max_w` (optional trailing `…`).
unsafe fn fit_line_prefix(dc: HDC, chars: &[char], max_w: i32, ellipsis: bool) -> usize {
    let fits = |k: usize| {
        let mut t: String = chars[..k].iter().collect();
        if ellipsis { t.push('…'); }
        label_width(dc, &t) <= max_w
    };
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(mid) { lo = mid; } else { hi = mid - 1; }
    }
    lo
}

/// Wraps `s` into explicit `\n`-separated lines each fitting within `max_w`, preferring space boundaries when
/// available and splitting long unspaced words cleanly at `max_w`. When `max_lines` is `Some(cap)` and text
/// exceeds `cap` lines, the final line ends with `…`. Returns `(wrapped_text, line_count, truncated)`.
pub(crate) unsafe fn wrap_thumb_text(dc: HDC, s: &str, max_w: i32, max_lines: Option<usize>) -> (String, usize, bool) {
    let max_w = max_w.max(1);
    if s.is_empty() { return (String::new(), 1, false); }
    let chars: Vec<char> = s.chars().collect();
    let mut lines: Vec<String> = Vec::new();
    let mut pos = 0usize;
    let mut truncated = false;
    while pos < chars.len() {
        let rem = &chars[pos..];
        let rem_str: String = rem.iter().collect();
        if label_width(dc, &rem_str) <= max_w {
            lines.push(rem_str);
            break;
        }
        let is_last = max_lines.is_some_and(|cap| lines.len() + 1 >= cap);
        if is_last {
            let k = fit_line_prefix(dc, rem, max_w, true);
            let mut line: String = rem[..k].iter().collect();
            let trimmed = line.trim_end().len();
            line.truncate(trimmed);
            line.push('…');
            lines.push(line);
            truncated = true;
            break;
        }
        let k = fit_line_prefix(dc, rem, max_w, false).max(1);
        if k >= rem.len() {
            lines.push(rem_str);
            break;
        }
        // Prefer breaking at whitespace, then after a natural delimiter (`-`, `_`, `.`, `&`, `+`, `/`,
        // `)`, `]`), or before an opening `[`/`(`, so stems and tags stay intact instead of splitting mid-word.
        let mut break_at = k;
        let mut skip_space = 0usize;
        if rem[k].is_whitespace() {
            skip_space = 1;
        } else if let Some(sp) = rem[..k].iter().rposition(|c| c.is_whitespace())
            && sp > 0
        {
            break_at = sp;
            skip_space = 1;
        } else if let Some(sp) = rem[..k].iter().rposition(|c| matches!(c, '-' | '_' | '.' | '&' | '+' | '/' | ')' | ']'))
            && sp + 1 >= k / 3
            && sp + 1 < k
        {
            break_at = sp + 1;
        } else if !matches!(rem[k], '[' | '(')
            && let Some(sp) = rem[..k].iter().rposition(|c| matches!(c, '[' | '('))
            && sp > 0
            && sp >= k / 3
        {
            break_at = sp;
        }
        let line: String = rem[..break_at].iter().collect();
        lines.push(line.trim_end().to_string());
        pos += break_at + skip_space;
        while pos < chars.len() && chars[pos].is_whitespace() { pos += 1; }
    }
    let count = lines.len().max(1);
    (lines.join("\n"), count, truncated)
}
