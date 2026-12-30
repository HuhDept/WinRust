//! Era status bars: the strip along the bottom edge in four looks — XP's sunken panel with its
//! grooved field, Win7's two-tone details bar, Win10's flat minimal line, and Win11's plain text.
//! Pure GDI owner-draw; text comes in through a small snapshot struct so no painter touches the disk.

#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use super::{era_fill_round, era_text};

/// Which look the status bar wears.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum EraStatusKind {
    #[default]
    Win11Minimal,
    XpSunken,
    Win7Details,
    Win10Flat,
}

/// Everything the painter needs, gathered by the caller in one pass (no per-paint disk I/O).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct EraStatusSnapshot {
    pub left_text: String,
    pub right_text: String,
    pub enabled: bool,
}

/// Height of each era's status strip, in DIP.
pub(crate) fn era_status_h(kind: EraStatusKind) -> i32 {
    match kind {
        EraStatusKind::XpSunken => 22,
        EraStatusKind::Win7Details => 26,
        EraStatusKind::Win10Flat => 24,
        EraStatusKind::Win11Minimal => 26,
    }
}

/// Painter entry: paints `strip` of `dc` in the era's look.
pub(crate) unsafe fn paint_status_era(dc: HDC, strip: RECT, kind: EraStatusKind, snap: &EraStatusSnapshot, scale: f32) {
    let sc = |v: i32| (v as f32 * scale).round() as i32;
    let pal = pal();
    match kind {
        EraStatusKind::XpSunken => {
            // XP: a flat grey bar, each field inset with a darker top edge and a lighter bottom one
            fill(dc, strip, pal().bg, 0);
            fill(dc, rc(strip.left, strip.top, strip.right, strip.top + 1), mix(pal().line, pal().bg, 0.3), 0);
            let pad = sc(4);
            let fields = [&snap.left_text, &snap.right_text];
            let field_w = (strip.right - strip.left - 2 * pad) / 2;
            for (i, f) in fields.iter().enumerate() {
                let fr = rc(strip.left + pad + i as i32 * field_w, strip.top + pad, strip.left + pad + (i as i32 + 1) * field_w, strip.bottom - pad);
                // sunken: dark edge top+left, light edge bottom+right
                fill(dc, rc(fr.left, fr.top, fr.right, fr.top + 1), mix(pal().line, pal().bg, 0.45), 0);
                fill(dc, rc(fr.left, fr.top, fr.left + 1, fr.bottom), mix(pal().line, pal().bg, 0.45), 0);
                fill(dc, rc(fr.left, fr.bottom - 1, fr.right, fr.bottom), mix(pal().bg, 0xFFFFFF, 0.6), 0);
                fill(dc, rc(fr.right - 1, fr.top, fr.right, fr.bottom), mix(pal().bg, 0xFFFFFF, 0.6), 0);
                let fg = if snap.enabled { pal().text } else { pal().dim };
                era_text(dc, f, rc(fr.left + sc(4), fr.top, fr.right - sc(4), fr.bottom), fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            }
        }
        EraStatusKind::Win7Details => {
            // Win7: one band, text left and right, separated by a hairline from the list
            fill(dc, strip, mix(pal().bg, pal().text, 0.03), 0);
            fill(dc, rc(strip.left, strip.top, strip.right, strip.top + 1), pal().line, 0);
            let fg = if snap.enabled { pal().text } else { pal().dim };
            era_text(dc, &snap.left_text, rc(strip.left + sc(10), strip.top, strip.left + (strip.right - strip.left) / 2, strip.bottom), fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            era_text(dc, &snap.right_text, rc(strip.left + (strip.right - strip.left) / 2, strip.top, strip.right - sc(10), strip.bottom), fg, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
        EraStatusKind::Win10Flat => {
            // Win10: flat, no borders, slightly larger left text
            fill(dc, strip, pal().bg, 0);
            let fg = if snap.enabled { pal().text } else { pal().dim };
            era_text(dc, &snap.left_text, rc(strip.left + sc(12), strip.top, strip.right / 2, strip.bottom), fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            era_text(dc, &snap.right_text, rc(strip.right / 2, strip.top, strip.right - sc(12), strip.bottom), fg, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
        EraStatusKind::Win11Minimal => {
            // Win11: the plain line the modern explorer already had
            fill(dc, strip, pal().bg, 0);
            fill(dc, rc(strip.left, strip.top, strip.right, strip.top + 1), pal().line, 0);
            let fg = pal().dim;
            let _ = snap.enabled;
            era_text(dc, &snap.left_text, rc(strip.left + sc(14), strip.top, strip.right / 2, strip.bottom), fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
            era_text(dc, &snap.right_text, rc(strip.right / 2, strip.top, strip.right - sc(14), strip.bottom), fg, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn era_heights_follow_the_contract() {
        assert_eq!(era_status_h(EraStatusKind::XpSunken), 22);
        assert_eq!(era_status_h(EraStatusKind::Win7Details), 26);
        assert_eq!(era_status_h(EraStatusKind::Win10Flat), 24);
        assert_eq!(era_status_h(EraStatusKind::Win11Minimal), 26);
    }

    #[test]
    fn snapshot_default_is_empty_and_disabled() {
        let s = EraStatusSnapshot::default();
        assert!(s.left_text.is_empty() && s.right_text.is_empty());
        assert!(!s.enabled);
    }

    #[test]
    fn kinds_are_distinct() {
        let kinds = [EraStatusKind::XpSunken, EraStatusKind::Win7Details, EraStatusKind::Win10Flat, EraStatusKind::Win11Minimal];
        for a in kinds {
            for b in kinds {
                assert_eq!(a == b, std::mem::discriminant(&a) == std::mem::discriminant(&b));
            }
        }
    }
}
