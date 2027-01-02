//! A Start footer gear keeps bar settings reachable without the taskbar's empty background.
use super::*;

pub(super) fn enabled() -> bool {
    opt(Opt::Segments) != 0 && OPEN_PIN_GROUP.get().is_none() && !start_letters_active()
}

fn bounds(w: i32, h: i32, win7: bool, enabled: bool) -> Option<[i32; 4]> {
    if !enabled || w < 80 || h < 64 { return None; }
    Some(if win7 { [24, h - 30, 48, h - 6] } else { [24, h - 52, 64, h - 12] })
}

pub(super) fn rect(w: i32, h: i32) -> Option<RECT> {
    bounds(w, h, crate::start_win7(), enabled()).map(|[l, t, x, b]| r(l, t, x, b))
}

/// Logical pixels reserved before the existing footer hint or account button.
pub(super) fn offset() -> i32 { if enabled() { 48 } else { 0 } }

pub(super) fn label() -> String { i18n::barmenu::label(i18n::barmenu::Item::BarSettings, 0) }

pub(super) unsafe fn paint(dc: HDC, w: i32, h: i32, font: HFONT) {
    let Some(rc) = rect(w, h) else { return };
    fill(dc, rc, if OVER.get() == Some(Act::BarSettings) { pal().hover } else { mix(pal().bg, pal().text, 0.05) }, sc(6));
    let old = SelectObject(dc, font);
    text(dc, "\u{E713}", rc, pal().text, DT_CENTER);
    SelectObject(dc, old);
}

#[cfg(test)]
mod tests {
    use super::bounds;

    #[test]
    fn start_gear_is_conditional_and_stays_inside_each_footer() {
        for (w, h) in [(560, 320), (600, 560), (900, 700)] {
            for win7 in [false, true] {
                assert_eq!(bounds(w, h, win7, false), None);
                let [l, t, r, b] = bounds(w, h, win7, true).unwrap();
                assert!(l >= 0 && r < w && t >= 0 && b < h && r > l && b > t);
                assert!(r <= 24 + 48, "settings must leave the existing footer text clear");
                assert!(t >= h - if win7 { 30 } else { 64 }, "settings must stay below Start content");
            }
        }
    }
}
