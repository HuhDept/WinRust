//! Painting the Security home card grid.

use super::cards::{card_rect, shown_cards};
use super::icons::draw_card_art;
use super::title_fit::{TITLE_SIZES, fit_title};
use super::*;

thread_local! {
    static CARD_TITLE_FONTS: std::cell::Cell<(i32, &'static str, [isize; TITLE_SIZES.len()])> = const { std::cell::Cell::new((0, "", [0; TITLE_SIZES.len()])) };
}

/// The title fonts, one per `TITLE_SIZES` step, cached per DPI and UI font face.
fn card_title_fonts(dpi: i32) -> [isize; TITLE_SIZES.len()] {
    let face = winrust_common::style::ui_face();
    CARD_TITLE_FONTS.with(|cell| {
        let (d, known, fonts) = cell.get();
        if fonts[0] != 0 && d == dpi && known == face {
            return fonts;
        }
        for f in fonts {
            if f != 0 {
                unsafe { DeleteObject(f as _) };
            }
        }
        let mut next = [0isize; TITLE_SIZES.len()];
        for (i, size) in TITLE_SIZES.iter().enumerate() {
            next[i] = unsafe { CreateFontW(-((size * dpi as f32 / 96.0).round() as i32), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr()) as isize };
        }
        cell.set((dpi, face, next));
        next
    })
}

/// Lines `s` wraps to at `width` px in `font`, as `DrawTextW` lays it out: the wrapped height over the height of one
/// line in the same font.
unsafe fn wrapped_lines(dc: HDC, font: isize, s: &str, width: i32) -> i32 {
    unsafe {
        SelectObject(dc, font as _);
        let measured = |text: &str, flags: u32| {
            let mut r = RECT { left: 0, top: 0, right: width, bottom: 0 };
            DrawTextW(dc, wide(text).as_ptr(), -1, &mut r, DT_LEFT | DT_TOP | DT_NOPREFIX | DT_CALCRECT | flags);
            r.bottom - r.top
        };
        let height = measured(s, DT_WORDBREAK);
        let line = measured("Xg", DT_SINGLELINE).max(1);
        (height + line - 1) / line
    }
}

pub(crate) fn subtitle() -> &'static str {
    t!("Состояние безопасности и работоспособности устройства.", "See what's happening with the security and health of your device.", ja: "デバイスのセキュリティと正常性の状態を確認できます。", pt: "Veja a segurança e integridade do seu dispositivo.", zh: "查看设备的安全性和运行状况。", es: "Consulta la seguridad y el estado de tu dispositivo.", de: "Sicherheits- und Integritätsstatus Ihres Geräts.", fr: "Consultez la sécurité et l’état de votre appareil.", tr: "Cihazınızın güvenlik ve sağlık durumunu görün.", tw: "查看裝置的安全性與健康情況。", ko: "장치의 보안 및 상태를 확인하세요.", uk: "Стан безпеки та працездатності пристрою.")
}

/// The cards; the header above them is the window's own. `scroll` in device px.
pub(crate) unsafe fn paint_home(dc: HDC, a: &App, t: &Theme, cw: i32, ch: i32, scroll: i32) {
    let p = |v: i32| v * a.dpi / 96;
    let rd = |v: i32| if t.square { 0 } else { p(v) };
    let small = a.fonts[3];
    let card_titles = card_title_fonts(a.dpi);
    unsafe {
        let glyph = if t.light { rgb(0, 120, 212) } else { rgb(110, 205, 255) };
        let sub_fg = mix(t.dim, t.fg, 0.12);
        let hint = mix(t.dim, t.fg, 0.48);
        let list = shown_cards();
        for (i, c) in list.iter().enumerate() {
            let r = card_rect(i, cw, a.dpi, scroll);
            if r.bottom < p(HEAD) || r.top > ch {
                continue;
            }
            let hot = a.hover == Some(i);
            glass::with_canvas(dc, |g| {
                glass::card(g, r, t, rd(28));
                if hot {
                    glass::chosen(g, r, t, rd(28));
                }
            });
            draw_card_art(dc, r, i, c.badge, matches!(c.target, CardTarget::Uri(_)), a.dpi, t.card, glyph, if hot { t.accent } else { hint });

            // Title (13.5px Semibold, fixed 2-line slot so every subtitle aligns horizontally across the row).
            // A localized title that needs a third line steps down `TITLE_SIZES` and, failing that, is cut behind
            // an ellipsis, so the third line can never reach the subtitle.
            let mut tr = RECT { left: r.left + p(16), top: r.top + p(70), right: r.right - p(14), bottom: r.top + p(113) };
            let (step, title) = fit_title(&c.title, |text, step| wrapped_lines(dc, card_titles[step], text, tr.right - tr.left));
            SelectObject(dc, card_titles[step] as _);
            SetBkMode(dc, TRANSPARENT as _);
            SetTextColor(dc, t.fg);
            DrawTextW(dc, wide(&title).as_ptr(), -1, &mut tr, DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS);

            // Subtitle (aligned baseline across row, wrapped cleanly)
            let mut sr = RECT { left: r.left + p(16), top: r.top + p(115), right: r.right - p(28), bottom: r.bottom - p(16) };
            SelectObject(dc, small as _);
            SetTextColor(dc, sub_fg);
            DrawTextW(dc, wide(&c.sub).as_ptr(), -1, &mut sr, DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS);
        }
    }
}
