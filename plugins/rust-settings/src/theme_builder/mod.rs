//! Custom Theme Builder: in-memory `ThemeDraft` with live preview card and zero disk writes until Apply / Save.

use crate::*;
use std::cell::RefCell;
use winrust_common::style as st;
#[cfg(test)]
use winrust_common::style::{Corners, Style};

pub(crate) mod actions;
pub(crate) mod rows;

pub(crate) use actions::{Action, Field};

/// In-memory editing session. `original` is captured when the builder opens; `draft` is edited live
/// for preview without touching `%ProgramData%\WinRust` or `windows-looks.txt`.
#[derive(Clone, Debug)]
pub(crate) struct ThemeDraft {
    pub(crate) original: st::Theme,
    pub(crate) draft: st::Theme,
    pub(crate) applied: bool,
}

impl ThemeDraft {
    pub(crate) fn new(original: st::Theme) -> Self {
        Self { draft: original.clone(), original, applied: false }
    }

    pub(crate) fn from_current() -> Self {
        let mut cur = st::Theme::current_full("");
        if cur.extra.font.is_none() {
            cur.extra.font = Some(String::new());
        }
        cur.extra.aurora = Some(glass::aurora_enabled());
        cur.extra.flat_bar = Some(topbar_opts::read_opt("topbar-flat.txt") != 0);
        Self::new(cur)
    }

    /// Mutates one draft colour slot in memory. Refuses edits when `locked` (`atmos::current().is_some()`).
    pub(crate) fn set_color(&mut self, i: usize, color: Option<u32>, locked: bool) -> bool {
        if locked || i >= 8 {
            return false;
        }
        self.draft.colors[i] = color.unwrap_or(u32::MAX);
        true
    }

    /// Resets all 8 draft colours to inherit from the base style (`u32::MAX`).
    pub(crate) fn reset_colors(&mut self, locked: bool) -> bool {
        if locked {
            return false;
        }
        self.draft.colors = [u32::MAX; 8];
        true
    }

    /// Resets `draft` back to `original`. Returns `true` when `Apply` had been used in this session
    /// so the caller knows to re-apply `original` to the system.
    pub(crate) fn restore(&mut self) -> bool {
        let was_applied = self.applied;
        self.draft = self.original.clone();
        self.applied = false;
        was_applied
    }

    /// Loads an untrusted imported or saved `Theme` into `draft` only (never applies to the system).
    /// Drops `extra.font` to `None` ("unchanged") if `font_ok` reports the family is not installed; returns `true` when dropped.
    /// Fills any unspecified (`None`) non-font `extra` fields from `self.original.extra` so rows and preview match what `Apply` keeps.
    pub(crate) fn load_imported(&mut self, mut t: st::Theme, font_ok: impl Fn(&str) -> bool) -> bool {
        let mut dropped_font = false;
        if let Some(f) = t.extra.font.as_deref() {
            if !f.is_empty() && !font_ok(f) {
                t.extra.font = None;
                dropped_font = true;
            }
        }
        let base = &self.original.extra;
        t.extra.corners = t.extra.corners.or(base.corners);
        t.extra.aurora = t.extra.aurora.or(base.aurora);
        t.extra.icon_var = t.extra.icon_var.or(base.icon_var);
        t.extra.explorer_look = t.extra.explorer_look.or(base.explorer_look);
        t.extra.tools = t.extra.tools.or(base.tools);
        t.extra.side = t.extra.side.or(base.side);
        t.extra.bar_size = t.extra.bar_size.or(base.bar_size);
        t.extra.icon_size = t.extra.icon_size.or(base.icon_size);
        t.extra.align_left = t.extra.align_left.or(base.align_left);
        t.extra.start_left = t.extra.start_left.or(base.start_left);
        t.extra.floating = t.extra.floating.or(base.floating);
        t.extra.flat_bar = t.extra.flat_bar.or(base.flat_bar);
        self.draft = t;
        dropped_font
    }

    /// Computes the live preview `draw::Theme` purely from `self.draft` without touching disk or global state.
    pub(crate) fn preview_theme(&self) -> draw::Theme {
        let pal = st::resolve_pal(self.draft.style, self.draft.colors);
        let card = if self.draft.style.light() { rgb(255, 255, 255) } else { draw::mix(pal.bg, pal.text, 0.06) };
        let custom_bg = (self.draft.colors[0] != u32::MAX).then_some(self.draft.colors[0]);
        let aurora = self.draft.extra.aurora.unwrap_or(true);
        let mut t = draw::theme_for(&pal, self.draft.style, custom_bg, aurora, card);
        if let Some(c) = self.draft.extra.corners {
            t.square = st::square_with(self.draft.style, c);
        }
        t
    }

    /// Resolved 8 swatch colours for the draft (`bg..dim` + `icon`).
    pub(crate) fn shown_colors(&self) -> [u32; 8] {
        let p = st::resolve_pal(self.draft.style, self.draft.colors);
        let icon = if self.draft.colors[7] != u32::MAX { self.draft.colors[7] } else { p.text };
        [p.bg, p.line, p.hover, p.active, p.accent, p.text, p.dim, icon]
    }
}

thread_local! {
    pub(super) static STATE: RefCell<Option<ThemeDraft>> = const { RefCell::new(None) };
}

pub(crate) fn is_open() -> bool {
    STATE.with_borrow(Option::is_some)
}

pub(crate) fn with_draft<R>(f: impl FnOnce(&ThemeDraft) -> R) -> Option<R> {
    STATE.with_borrow(|s| s.as_ref().map(f))
}

pub(crate) fn with_draft_mut<R>(f: impl FnOnce(&mut ThemeDraft) -> R) -> Option<R> {
    STATE.with_borrow_mut(|s| s.as_mut().map(f))
}

/// Computes `(box_r, inner, card, pill, bar)` rectangles for the live preview card so every element stays strictly
/// contained inside `inner` and `pill` stays vertically centered inside `card` at every DPI.
pub(super) fn preview_rects(r: RECT, dpi: i32, floating: bool) -> (RECT, RECT, RECT, RECT, RECT) {
    let p = |v: i32| (v as f64 * (dpi as f64 / 96.0)) as i32;
    let box_r = RECT { left: r.left + p(16), top: r.top + p(8), right: r.right - p(16), bottom: r.bottom - p(8) };
    let inner = draw::inset(box_r, 1);
    let card = RECT { left: inner.left + p(14), top: inner.top + p(10), right: inner.right - p(14), bottom: inner.bottom - p(28) };
    let pill_h = p(24).min((card.bottom - card.top - p(8)).max(1));
    let pill_top = (card.top + card.bottom - pill_h) / 2;
    let pill = RECT { left: (card.right - p(76)).max(card.left + p(8)), top: pill_top, right: card.right - p(10), bottom: pill_top + pill_h };
    let bar_pad = if floating { p(28) } else { p(8) };
    let bar = RECT { left: inner.left + bar_pad, top: inner.bottom - p(22), right: inner.right - bar_pad, bottom: inner.bottom - p(6) };
    (box_r, inner, card, pill, bar)
}

/// Draws the 2-row live preview card inside `r` purely from the in-memory `ThemeDraft`.
pub(crate) unsafe fn paint_preview(dc: HDC, ink: &mut Ink, r: RECT, outer_t: &Theme, dpi: i32) {
    let Some((pt, style_title, opacity, font_name, aurora_on, floating, align_left, flat_bar)) = with_draft(|d| {
        let font = d.draft.extra.font.clone().unwrap_or_default();
        (
            d.preview_theme(), d.draft.style.title().to_string(), d.draft.opacity, font,
            d.draft.extra.aurora.unwrap_or(true), d.draft.extra.floating.unwrap_or(false),
            d.draft.extra.align_left.unwrap_or(false), d.draft.extra.flat_bar.unwrap_or(false),
        )
    }) else { return };
    let p = |v: i32| (v as f64 * (dpi as f64 / 96.0)) as i32;
    let rd = |v: i32| if pt.square { 0 } else { p(v) * 2 };
    let (box_r, inner, card, pill, bar) = preview_rects(r, dpi, floating);
    unsafe {
        draw::shape(dc, box_r, outer_t.sep, rd(10));
        let sv = SaveDC(dc);
        IntersectClipRect(dc, inner.left, inner.top, inner.right, inner.bottom);
        draw::shape(dc, inner, pt.bg, rd(9));
        if pt.glass && aurora_on {
            glass::with_canvas(dc, |g| glass::fill_rounded_on(g, inner, pt.accent, 0.12, rd(9)));
        }
        draw::shape(dc, card, pt.card, rd(7));
        draw::shape(dc, pill, pt.accent, rd(6));
        let summary = if font_name.is_empty() {
            format!("{style_title} · {opacity} %")
        } else {
            format!("{style_title} · {opacity} % · {font_name}")
        };
        ink.bold(14.5, &summary, RECT { left: card.left + p(12), top: card.top + p(5), right: pill.left - p(10), bottom: card.top + p(25) }, pt.fg, DT_LEFT);
        ink.body(12.0, t!("Предпросмотр в реальном времени", "Live preview", ar: "معاينة مباشرة", ja: "ライブ プレビュー", pt: "Pré-visualização ao vivo", zh: "实时预览", cs: "Živý náhled", es: "Vista previa en vivo", de: "Live-Vorschau", fr: "Aperçu en direct", tr: "Canlı önizleme", tw: "即時預覽", ko: "실시간 미리 보기", uk: "Попередній перегляд", pl: "Podgląd na żywo"), RECT { left: card.left + p(12), top: card.top + p(23), right: pill.left - p(10), bottom: card.bottom - p(4) }, pt.dim, DT_LEFT);
        ink.body(12.0, t!("Акцент", "Accent", ar: "لون التمييز", ja: "アクセント", pt: "Destaque", zh: "强调色", cs: "Zvýraznění", es: "Énfasis", de: "Akzent", fr: "Accent", tr: "Vurgu", tw: "強調色", ko: "강조색", uk: "Акцент", pl: "Akcent"), pill, pt.on_accent, DT_CENTER);
        draw::shape(dc, bar, if flat_bar { pt.card } else { pt.hover }, rd(5));
        let start_x = if align_left { bar.left + p(8) } else { (bar.left + bar.right) / 2 - p(28) };
        for (k, c) in [pt.accent, pt.fg, pt.dim, pt.sep].into_iter().enumerate() {
            let x = start_x + p(16) * k as i32;
            draw::shape(dc, RECT { left: x, top: bar.top + p(3), right: x + p(9), bottom: bar.bottom - p(3) }, c, rd(3));
        }
        RestoreDC(dc, sv);
    }
}

/// Draws the 8 draft colour circles inside `r`, highlighting customized slots with an accent ring.
pub(crate) unsafe fn swatches(dc: HDC, ink: &mut Ink, r: RECT, t: &Theme, dpi: i32) {
    let Some((shown, mine)) = with_draft(|d| (d.shown_colors(), d.draft.colors)) else { return };
    let p = |v: i32| (v as f64 * (dpi as f64 / 96.0)) as i32;
    let step = (r.right - r.left) / look::SWATCHES as i32;
    for (i, c) in shown.into_iter().enumerate() {
        let cx = r.left + step * i as i32 + step / 2;
        let dot = |d: i32| RECT { left: cx - p(d), top: r.top + p(36 - d), right: cx + p(d), bottom: r.top + p(36 + d) };
        unsafe {
            draw::shape(dc, dot(21), if mine[i] != u32::MAX { t.accent } else { t.sep }, p(42));
            draw::shape(dc, dot(19), t.card, p(38));
            draw::shape(dc, dot(16), c, p(32));
            ink.body(12.0, look::color_name(i), RECT { left: cx - step / 2, top: r.top + p(64), right: cx + step / 2, bottom: r.top + p(90) }, t.dim, DT_CENTER);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_theme_reflects_draft_without_touching_current_theme() {
        let before = st::Theme::current("snap");
        let mut d = ThemeDraft::new(before.clone());
        d.draft.style = Style::Lagoon;
        d.draft.colors[0] = rgb(12, 34, 56);
        d.draft.extra.aurora = Some(false);
        d.draft.extra.corners = Some(Corners::Square);

        let pt = d.preview_theme();
        assert!(!pt.glass);
        assert!(pt.square);
        assert_eq!(pt.bg, rgb(12, 34, 56));
        assert_eq!(st::Theme::current("snap"), before, "preview must not mutate current theme");
    }

    #[test]
    fn draft_color_edit_preserves_untouched_slots_and_respects_lock() {
        let mut d = ThemeDraft::new(st::Theme::default());
        assert!(!d.set_color(0, Some(rgb(10, 20, 30)), true), "locked atmos blocks color edits");
        assert_eq!(d.draft.colors, [u32::MAX; 8]);
        assert!(d.set_color(4, Some(rgb(255, 80, 0)), false));
        assert_eq!(d.draft.colors[4], rgb(255, 80, 0));
        assert!(d.draft.colors.iter().enumerate().all(|(i, &c)| i == 4 || c == u32::MAX));
        assert!(!d.reset_colors(true));
        assert_eq!(d.draft.colors[4], rgb(255, 80, 0));
        assert!(d.reset_colors(false));
        assert_eq!(d.draft.colors, [u32::MAX; 8]);
    }

    #[test]
    fn restore_semantics_depend_on_whether_apply_ran() {
        let orig = st::Theme { name: "Orig".into(), style: Style::Dock, opacity: 85, ..st::Theme::default() };
        let mut d = ThemeDraft::new(orig.clone());
        d.draft.style = Style::Ruby;
        d.draft.opacity = 55;
        assert!(!d.restore(), "restore before apply only resets draft");
        assert_eq!(d.draft, orig);

        d.draft.style = Style::Sakura;
        d.applied = true;
        assert!(d.restore(), "restore after apply signals re-apply of original");
        assert_eq!(d.draft, orig);
        assert!(!d.applied);
    }

    #[test]
    fn import_validates_font_and_loads_into_draft_only() {
        let orig = st::Theme::default();
        let mut d = ThemeDraft::new(orig.clone());
        let imported = st::Theme {
            name: "Shared".into(),
            style: Style::Ruby,
            opacity: 70,
            extra: st::ThemeExtra { font: Some("MissingFontXYZ".into()), corners: Some(Corners::Square), ..Default::default() },
            ..st::Theme::default()
        };
        assert!(d.load_imported(imported, |_| false), "uninstalled font must be dropped");
        assert_eq!(d.draft.style, Style::Ruby);
        assert_eq!(d.draft.extra.font, None);
        assert_eq!(d.draft.extra.corners, Some(Corners::Square));
        assert_eq!(d.original, orig, "original snapshot must remain untouched");
    }

    #[test]
    fn preview_rects_keep_card_pill_and_bar_strictly_inside_inner() {
        let inside = |a: RECT, b: RECT| a.left >= b.left && a.top >= b.top && a.right <= b.right && a.bottom <= b.bottom;
        for dpi in [96, 120, 144, 192] {
            let r = RECT { left: 0, top: 0, right: 640 * dpi / 96, bottom: ROW_H * 2 * dpi / 96 };
            for floating in [false, true] {
                let (box_r, inner, card, pill, bar) = preview_rects(r, dpi, floating);
                assert!(inside(inner, box_r));
                assert!(inside(card, inner));
                assert!(inside(pill, card), "accent pill must stay strictly inside card at dpi={dpi}");
                assert!(inside(bar, inner));
                assert!(bar.top >= card.bottom, "bar must not overlap card");
            }
        }
    }
}
