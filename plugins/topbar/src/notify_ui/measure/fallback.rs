//! Card measurement when no device context is available.

use super::*;

fn est_wrap_lines(text: &str, avail_w: i32, px: i32, scale: f32, max_lines: i32) -> i32 {
    if text.is_empty() || avail_w <= 0 { return 0; }
    let mut lines = 0i32;
    for para in text.split('\n') {
        let pw = est_text_w(para, px, scale);
        lines += (pw.max(1) + avail_w - 1) / avail_w;
        if lines >= max_lines { return max_lines; }
    }
    lines.clamp(1, max_lines)
}

pub(crate) fn estimate_card_height(card: &ToastCard, width: i32, scale: f32) -> i32 {
    fallback_measure(card, width, scale).height
}

pub(crate) fn fallback_measure(card: &ToastCard, width: i32, scale: f32) -> CardMeasure {
    let is_shot = card.source.is_screenshot();
    let pad_x = s(PAD_X, scale);
    let meta_h = s(16, scale);
    let time_w = est_text_w(&card.time, 12, scale);
    let time_left = header_button_rect([0, 0, width, 0], scale, false)[0] - s(TIME_CLOSE_GAP, scale) - time_w;
    let text_w = body_text_width(width, scale, is_shot);
    let title_w = if is_shot {
        (time_left - pad_x - s(22, scale) - s(TITLE_TIME_GAP, scale)).max(s(80, scale))
    } else {
        text_w
    };
    let title_limit = title_line_limit(card);
    let body_limit = body_line_limit(card);
    let title_lines = est_wrap_lines(&card.title, title_w, 14, scale, title_limit + 1);
    let body_lines = est_wrap_lines(&card.body, text_w, 13, scale, body_limit + 1);
    let title_h = (title_lines.min(title_limit) * s(19, scale) + s(2, scale)).max(s(20, scale));
    let body_h = if body_lines > 0 { body_lines.min(body_limit) * s(18, scale) + s(2, scale) } else { 0 };
    let header_expand = card.source.is_app() && (card.expanded || title_lines > title_limit || body_lines > body_limit);
    let btn_widths = est_btn_widths(card, &actions_for(card), scale);
    let btn_x = btn_origin_x(is_shot, scale);
    let (_, btn_rows) = layout_button_rows((width - btn_x - pad_x).max(s(40, scale)), &btn_widths, scale);
    let height = compute_card_height(
        CardMetrics { meta_h, title_h, body_h, thumb_h: s(THUMB_H, scale), btn_rows, is_screenshot: is_shot },
        scale,
    );
    CardMeasure { width, height, meta_h, title_h, body_h, time_w, btn_x, btn_rows, btn_widths, header_expand }
}
