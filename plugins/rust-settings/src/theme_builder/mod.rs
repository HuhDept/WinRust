//! Custom Theme Builder: in-memory `ThemeDraft` with live preview card and zero disk writes until Apply / Save.

use crate::*;
use std::cell::RefCell;
use winrust_common::style::{self as st, Corners, Style};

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
        cur.extra.aurora = Some(glass::aurora_enabled());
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

    /// Loads an untrusted imported `Theme` into `draft` only (never applies to the system).
    /// Drops `extra.font` if `font_ok` reports the family is not installed; returns `true` when dropped.
    pub(crate) fn load_imported(&mut self, mut t: st::Theme, font_ok: impl Fn(&str) -> bool) -> bool {
        let mut dropped_font = false;
        if let Some(f) = t.extra.font.as_deref() {
            if !font_ok(f) {
                t.extra.font = None;
                dropped_font = true;
            }
        }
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
            t.square = match c {
                _ if self.draft.style == Style::Win98 => true,
                Corners::Style => self.draft.style == Style::Terminal,
                Corners::Round => false,
                Corners::Square => true,
            };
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

/// Draws the 2-row live preview card inside `r` purely from the in-memory `ThemeDraft`.
pub(crate) unsafe fn paint_preview(dc: HDC, ink: &mut Ink, r: RECT, outer_t: &Theme, dpi: i32) {
    let Some((pt, style_title, opacity, font_name, aurora_on)) = with_draft(|d| {
        let font = d.draft.extra.font.clone().unwrap_or_default();
        (d.preview_theme(), d.draft.style.title().to_string(), d.draft.opacity, font, d.draft.extra.aurora.unwrap_or(true))
    }) else { return };
    let p = |v: i32| (v as f64 * (dpi as f64 / 96.0)) as i32;
    let rd = |v: i32| if pt.square { 0 } else { p(v) * 2 };
    let box_r = RECT { left: r.left + p(16), top: r.top + p(8), right: r.right - p(16), bottom: r.bottom - p(8) };
    unsafe {
        draw::shape(dc, box_r, outer_t.sep, rd(10));
        let inner = draw::inset(box_r, 1);
        draw::shape(dc, inner, pt.bg, rd(9));
        if pt.glass && aurora_on {
            glass::with_canvas(dc, |g| {
                let glow = RECT { left: inner.right - p(160), top: inner.top + p(4), right: inner.right - p(12), bottom: inner.top + p(44) };
                glass::fill_rounded_on(g, glow, pt.accent, 0.22, rd(16));
            });
        }
        // Mini card + accent pill inside the preview window
        let card = RECT { left: inner.left + p(14), top: inner.top + p(10), right: inner.right - p(14), bottom: inner.bottom - p(28) };
        draw::shape(dc, card, pt.card, rd(7));
        let pill = RECT { left: card.right - p(74), top: card.top + p(11), right: card.right - p(12), bottom: card.top + p(33) };
        draw::shape(dc, pill, pt.accent, rd(6));
        let summary = if font_name.is_empty() {
            format!("{style_title} · {opacity} %")
        } else {
            format!("{style_title} · {opacity} % · {font_name}")
        };
        ink.bold(14.5, &summary, RECT { left: card.left + p(12), top: card.top + p(6), right: pill.left - p(10), bottom: card.top + p(26) }, pt.fg, DT_LEFT);
        ink.body(12.0, t!("Предпросмотр в реальном времени", "Live preview", ar: "معاينة مباشرة", ja: "ライブ プレビュー", pt: "Pré-visualização ao vivo", zh: "实时预览", cs: "Živý náhled", es: "Vista previa en vivo", de: "Live-Vorschau", fr: "Aperçu en direct", tr: "Canlı önizleme", tw: "即時預覽", ko: "실시간 미리 보기", uk: "Попередній перегляд", pl: "Podgląd na żywo"), RECT { left: card.left + p(12), top: card.top + p(24), right: pill.left - p(10), bottom: card.bottom - p(4) }, pt.dim, DT_LEFT);
        ink.body(12.0, t!("Акцент", "Accent", ar: "لون التمييز", ja: "アクセント", pt: "Destaque", zh: "强调色", cs: "Zvýraznění", es: "Énfasis", de: "Akzent", fr: "Accent", tr: "Vurgu", tw: "強調色", ko: "강조색", uk: "Акцент", pl: "Akcent"), pill, pt.on_accent, DT_CENTER);
        // Mini taskbar at the bottom of the preview
        let bar = RECT { left: inner.left + p(8), top: inner.bottom - p(22), right: inner.right - p(8), bottom: inner.bottom - p(6) };
        draw::shape(dc, bar, pt.hover, rd(5));
        for (k, c) in [pt.accent, pt.fg, pt.dim, pt.sep].into_iter().enumerate() {
            let x = (bar.left + bar.right) / 2 - p(28) + p(16) * k as i32;
            draw::shape(dc, RECT { left: x, top: bar.top + p(3), right: x + p(9), bottom: bar.bottom - p(3) }, c, rd(3));
        }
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
}
