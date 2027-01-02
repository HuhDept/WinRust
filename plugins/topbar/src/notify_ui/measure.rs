//! Font-metric card sizing, aligned button wrapping, and zero-drift hit-test geometry.

use super::card::CardFonts;
use super::icons::{action_label, clear_all_label};
use super::model::{CardAction, ToastCard, ToastSource, actions_for};
use super::place::s;
use super::*;

mod fallback;
pub(crate) use fallback::{estimate_card_height, fallback_measure};

pub(crate) const PAD_X: i32 = 14;
pub(crate) const PAD_TOP: i32 = 12;
pub(crate) const PAD_BOT: i32 = 12;
pub(crate) const BADGE_SIZE: i32 = 32;
pub(crate) const ICON_GAP: i32 = 12;
pub(crate) const BTN_H: i32 = 28;
pub(crate) const BTN_GAP: i32 = 6;
pub(crate) const BTN_ROW_GAP: i32 = 6;
pub(crate) const BTN_PAD_X: i32 = 14;
pub(crate) const BTN_MIN_W: i32 = 58;
pub(crate) const FOLDER_BTN_W: i32 = 34;
pub(crate) const CLOSE_BTN: i32 = 24;
pub(crate) const TIME_CLOSE_GAP: i32 = 10;
pub(crate) const TITLE_TIME_GAP: i32 = 8;
pub(crate) const GAP_META_TITLE: i32 = 2;
pub(crate) const GAP_TITLE_BODY: i32 = 3;
pub(crate) const GAP_CONTENT_BTN: i32 = 10;
pub(crate) const THUMB_W: i32 = 112;
pub(crate) const THUMB_H: i32 = 66;
pub(crate) const CHIP_H: i32 = 26;
pub(crate) const CHIP_GAP: i32 = 4;

/// Pure vertical inputs produced by DirectWrite measurement (or deterministic test estimates).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CardMetrics {
    pub(crate) meta_h: i32,
    pub(crate) title_h: i32,
    pub(crate) body_h: i32,
    pub(crate) thumb_h: i32,
    pub(crate) btn_rows: i32,
    pub(crate) is_screenshot: bool,
}

/// Cached layout measurement shared across `stack_rects`, `draw_card_content`, and pointer hit-testing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CardMeasure {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) meta_h: i32,
    pub(crate) title_h: i32,
    pub(crate) body_h: i32,
    pub(crate) time_w: i32,
    pub(crate) btn_x: i32,
    pub(crate) btn_rows: i32,
    pub(crate) btn_widths: Vec<(CardAction, i32)>,
    pub(crate) header_expand: bool,
}

impl CardMeasure {
    pub(crate) fn header_buttons_left(&self, width: i32, scale: f32) -> i32 {
        header_button_rect([0, 0, width, 0], scale, self.header_expand)[0]
    }

    pub(crate) fn button_rects(&self, card_rect: [i32; 4], scale: f32) -> Vec<([i32; 4], CardAction)> {
        let mut buttons = card_button_rects(card_rect, self.btn_x, &self.btn_widths, scale);
        if self.header_expand {
            buttons.insert(1, (header_button_rect(card_rect, scale, true), CardAction::ToggleExpand));
        }
        buttons
    }
}

fn title_line_limit(card: &ToastCard) -> i32 {
    if card.source.is_app() && !card.expanded { 1 } else { 2 }
}

fn body_line_limit(card: &ToastCard) -> i32 {
    if card.expanded { 10 }
    else if card.source.is_app() { 2 }
    else if card.source.is_screenshot() { 4 }
    else { 3 }
}

fn body_text_width(width: i32, scale: f32, is_shot: bool) -> i32 {
    let (leading, min_width) = if is_shot { (THUMB_W, 80) } else { (BADGE_SIZE, 100) };
    (width - s(PAD_X, scale) * 2 - s(leading, scale) - s(ICON_GAP, scale)).max(s(min_width, scale))
}

/// Shared horizontal action-row margin aligned flush with `PAD_X` across all notification providers.
pub(crate) fn btn_origin_x(_is_screenshot: bool, scale: f32) -> i32 {
    s(PAD_X, scale)
}

/// Computes exact compact card height from measured text heights and wrapped action rows (no countdown reservation).
pub(crate) fn compute_card_height(m: CardMetrics, scale: f32) -> i32 {
    let pad_top = s(PAD_TOP, scale);
    let content_h = if m.is_screenshot {
        let head = pad_top + m.title_h.max(s(22, scale));
        let mid = m.thumb_h.max(m.body_h);
        head + s(8, scale) + mid
    } else {
        let mut right = pad_top + m.meta_h + s(GAP_META_TITLE, scale) + m.title_h;
        if m.body_h > 0 {
            right += s(GAP_TITLE_BODY, scale) + m.body_h;
        }
        right.max(pad_top + s(BADGE_SIZE, scale))
    };
    let tail = if m.btn_rows > 0 {
        s(GAP_CONTENT_BTN, scale)
            + m.btn_rows * s(BTN_H, scale)
            + (m.btn_rows - 1) * s(BTN_ROW_GAP, scale)
            + s(PAD_BOT, scale)
    } else {
        s(PAD_BOT, scale)
    };
    (content_h + tail).max(s(56, scale))
}

/// Wraps action pills across rows inside `content_w` so long translated buttons never disappear.
pub(crate) fn layout_button_rows(content_w: i32, btn_widths: &[(CardAction, i32)], scale: f32) -> (Vec<(usize, i32, i32, CardAction)>, i32) {
    let avail = content_w.max(s(40, scale));
    let gap = s(BTN_GAP, scale);
    let mut rows = Vec::new();
    let (mut row, mut x) = (0usize, 0i32);
    for &(act, label_w) in btn_widths {
        if matches!(act, CardAction::Dismiss | CardAction::OpenCard) { continue; }
        let raw_w = if act == CardAction::OpenFolder {
            s(FOLDER_BTN_W, scale)
        } else {
            (label_w + s(BTN_PAD_X * 2, scale)).max(s(BTN_MIN_W, scale))
        };
        let bw = raw_w.min(avail);
        if x > 0 && x + bw > avail {
            row += 1;
            x = 0;
        }
        rows.push((row, x, bw, act));
        x += bw + gap;
    }
    let row_count = if rows.is_empty() { 0 } else { (row + 1) as i32 };
    (rows, row_count)
}

/// Pure character-count width estimate for unit tests and initial layout before a DC is available.
pub(crate) fn est_text_w(text: &str, px: i32, scale: f32) -> i32 {
    let units: f32 = text.chars().map(|c| {
        if c.is_ascii_whitespace() { 0.30 }
        else if c as u32 >= 0x2E80 { 1.0 }
        else if c.is_ascii_uppercase() { 0.66 }
        else if "ilIj1.,:;|!".contains(c) { 0.30 }
        else { 0.56 }
    }).sum();
    (units * px as f32 * scale.max(0.5)).ceil() as i32
}

fn header_button_rect(card_rect: [i32; 4], scale: f32, expand: bool) -> [i32; 4] {
    let size = s(CLOSE_BTN, scale);
    let mut x = card_rect[2] - s(PAD_X, scale) + s(4, scale) - size;
    if expand { x -= size + s(4, scale); }
    let y = card_rect[1] + s(PAD_TOP - 3, scale);
    [x, y, x + size, y + size]
}

/// Pure pill-button placement aligned at `btn_x` (shared verbatim by painting and hit-testing).
pub(crate) fn card_button_rects(card_rect: [i32; 4], btn_x: i32, btn_widths: &[(CardAction, i32)], scale: f32) -> Vec<([i32; 4], CardAction)> {
    let pad_x = s(PAD_X, scale);
    let mut out = vec![(header_button_rect(card_rect, scale, false), CardAction::Dismiss)];
    let content_w = (card_rect[2] - card_rect[0] - btn_x - pad_x).max(s(40, scale));
    let (placed, row_count) = layout_button_rows(content_w, btn_widths, scale);
    if row_count == 0 {
        return out;
    }
    let btn_h = s(BTN_H, scale);
    let row_gap = s(BTN_ROW_GAP, scale);
    let total_h = row_count * btn_h + (row_count - 1) * row_gap;
    let top0 = card_rect[3] - s(PAD_BOT, scale) - total_h;
    for (row, x_off, bw, act) in placed {
        let x = card_rect[0] + btn_x + x_off;
        let y = top0 + row as i32 * (btn_h + row_gap);
        out.push(([x, y, x + bw, y + btn_h], act));
    }
    out
}

pub(crate) fn est_btn_widths(card: &ToastCard, actions: &[CardAction], scale: f32) -> Vec<(CardAction, i32)> {
    actions.iter().map(|&act| {
        let w = if act == CardAction::OpenFolder { 0 } else { est_text_w(&action_label(act, card), 12, scale) };
        (act, w)
    }).collect()
}

#[cfg(test)]
pub(crate) fn card_buttons_for_card(card_rect: [i32; 4], card: &ToastCard, actions: &[CardAction], scale: f32) -> Vec<([i32; 4], CardAction)> {
    card_button_rects(card_rect, btn_origin_x(card.source.is_screenshot(), scale), &est_btn_widths(card, actions, scale), scale)
}

pub(crate) fn shot_thumb_rect_measured(card_rect: [i32; 4], title_h: i32, scale: f32) -> [i32; 4] {
    let pad_x = s(PAD_X, scale);
    let top = card_rect[1] + s(PAD_TOP, scale) + title_h.max(s(22, scale)) + s(8, scale);
    [card_rect[0] + pad_x, top, card_rect[0] + pad_x + s(THUMB_W, scale), top + s(THUMB_H, scale)]
}

pub(crate) fn clear_chip_width(scale: f32) -> i32 {
    (est_text_w(&clear_all_label(), 12, scale) + s(28, scale)).max(s(76, scale))
}

/// Measures actual card text heights and button label widths using DirectWrite (`IDWriteTextLayout`).
pub(crate) unsafe fn measure_card(dc: HDC, fonts: &CardFonts, card: &ToastCard, width: i32, scale: f32) -> CardMeasure {
    let pad_x = s(PAD_X, scale);
    let is_shot = matches!(card.source, ToastSource::ScreenshotAuto { .. } | ToastSource::ScreenshotSaved { .. });
    SelectObject(dc, fonts.meta);
    let (tw_raw, meta_raw_h) = winrust_common::dwrite::measure_text(dc, &card.time, 0, DT_SINGLELINE | DT_NOPREFIX);
    let time_w = tw_raw.max(if card.time.is_empty() { 0 } else { s(34, scale) });
    let meta_h = meta_raw_h.max(s(16, scale));

    let close_reserve = s(CLOSE_BTN, scale) - s(4, scale) + s(TIME_CLOSE_GAP, scale);
    let text_w = body_text_width(width, scale, is_shot);
    let time_max = (width - pad_x * 2 - s(22, scale) - close_reserve - s(80, scale)).max(0);
    let time_w = time_w.min(time_max);
    let title_w = if is_shot {
        (width - pad_x * 2 - s(22, scale) - close_reserve - time_w - s(TITLE_TIME_GAP, scale)).max(s(80, scale))
    } else {
        text_w
    };

    SelectObject(dc, fonts.title);
    let (_, title_line_h) = winrust_common::dwrite::measure_text(dc, "Ag", 0, DT_SINGLELINE | DT_NOPREFIX);
    let (_, title_raw_h) = winrust_common::dwrite::measure_text(dc, &card.title, title_w, DT_WORDBREAK | DT_NOPREFIX);
    let title_line_h = title_line_h.max(s(18, scale));
    let title_max_h = title_line_h * title_line_limit(card);
    let title_h = title_raw_h.clamp(title_line_h, title_max_h) + s(2, scale);

    let (body_h, body_clipped) = if card.body.is_empty() {
        (0, false)
    } else {
        SelectObject(dc, fonts.body);
        let (_, body_line_h) = winrust_common::dwrite::measure_text(dc, "Ag", 0, DT_SINGLELINE | DT_NOPREFIX);
        let (_, body_raw_h) = winrust_common::dwrite::measure_text(dc, &card.body, text_w, DT_WORDBREAK | DT_NOPREFIX);
        let line_h = body_line_h.max(s(17, scale));
        let max_h = line_h * body_line_limit(card);
        (body_raw_h.clamp(line_h, max_h) + s(2, scale), body_raw_h > max_h)
    };
    let header_expand = card.source.is_app() && (card.expanded || title_raw_h > title_max_h || body_clipped);

    SelectObject(dc, fonts.btn);
    let acts = actions_for(card);
    let btn_widths: Vec<(CardAction, i32)> = acts.iter().map(|&act| {
        if act == CardAction::OpenFolder {
            (act, 0)
        } else {
            let lbl = action_label(act, card);
            let (bw, _) = winrust_common::dwrite::measure_text(dc, &lbl, 0, DT_SINGLELINE | DT_NOPREFIX);
            (act, bw)
        }
    }).collect();

    let btn_x = btn_origin_x(is_shot, scale);
    let (_, btn_rows) = layout_button_rows((width - btn_x - pad_x).max(s(40, scale)), &btn_widths, scale);
    let height = compute_card_height(
        CardMetrics { meta_h, title_h, body_h, thumb_h: s(THUMB_H, scale), btn_rows, is_screenshot: is_shot },
        scale,
    );
    CardMeasure { width, height, meta_h, title_h, body_h, time_w, btn_x, btn_rows, btn_widths, header_expand }
}

pub(crate) fn measure_key(card: &ToastCard, width: i32, scale: f32) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    card.uid.hash(&mut h);
    card.expanded.hash(&mut h);
    card.app.hash(&mut h);
    card.title.hash(&mut h);
    card.body.hash(&mut h);
    card.time.hash(&mut h);
    card.source.hash(&mut h);
    width.hash(&mut h);
    scale.to_bits().hash(&mut h);
    h.finish()
}
