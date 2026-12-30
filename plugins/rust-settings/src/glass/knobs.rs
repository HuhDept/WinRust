//! rust-settings: sliders and switches.

use super::*;

/// A slider from `l` to `r` (device px) at height `cy`, filled to `v` in the two colours; without a value only its track.
/// `knob`: which slider of the view it is, and whether it is in the hand.
pub(crate) unsafe fn slider(g: *mut GpGraphics, l: i32, r: i32, cy: i32, v: Option<f32>, colors: (u32, u32), t: &Theme, dpi: i32, knob: (usize, bool)) {
    let p = |v: i32| v * dpi / 96;
    let (h, rd) = (p(6), |v: i32| if t.square { 0 } else { v });
    let bar = RECT { left: l, top: cy - h / 2, right: r, bottom: cy - h / 2 + h };
    unsafe {
        if let Some(v) = v.filter(|_| t.liquid) { return drops::slider(g, (l, r, cy), v, t, dpi, knob); }
        fill_rounded_on(g, bar, t.fg, 0.16, rd(h));
        let Some(v) = v else { return };
        let x = l + ((r - l) as f32 * v.clamp(0.0, 1.0)) as i32;
        let disc = |rad: i32, color: u32, a: f32| fill_rounded_on(g, RECT { left: x - rad, top: cy - rad, right: x + rad, bottom: cy + rad }, color, a, rd(rad * 2));
        if t.themed {
            fill_rounded_on(g, RECT { right: x, ..bar }, t.accent, 1.0, rd(h));
            disc(p(9), t.card, 1.0);
            return disc(p(7), t.fg, 1.0);
        }
        gradient(g, RECT { right: x, ..bar }, argb(colors.0, 1.0), argb(colors.1, 1.0), rd(h), true);
        disc(p(13), colors.1, 0.22);
        disc(p(10), WHITE, 0.92);
        disc(p(9), colors.1, 1.0);
    }
}

/// Switch `id` of the view, which ends at `right`; None: disabled. `warm`: the night light's amber.
pub(crate) unsafe fn switch(g: *mut GpGraphics, right: i32, cy: i32, on: Option<bool>, t: &Theme, dpi: i32, id: usize, warm: bool) {
    let p = |v: i32| v * dpi / 96;
    let (w, h, rd) = (p(42), p(24), |v: i32| if t.square { 0 } else { v });
    let r = RECT { left: right - w, top: cy - h / 2, right, bottom: cy - h / 2 + h };
    unsafe {
        let Some(on) = on else {
            fill_rounded_on(g, r, t.fg, 0.08, rd(h));
            let k = RECT { left: r.left + p(2), top: r.top + p(2), right: r.left + h - p(2), bottom: r.bottom - p(2) };
            return fill_rounded_on(g, k, t.fg, 0.25, rd(h - p(4)));
        };
        if t.liquid { return drops::switch(g, r, on, t, dpi, id, warm); }
        let at = fx::FX.with_borrow_mut(|f| f.knob(id, on)); // the knob glides
        if t.themed {
            let x = r.left + p(4) + ((w - h) as f32 * at) as i32;
            let knob = RECT { left: x, top: r.top + p(4), right: x + h - p(8), bottom: r.bottom - p(4) };
            fill_rounded_on(g, r, t.accent, at, rd(h));
            outline(g, r, mix(t.dim, t.accent, at), 1.0, 1.0, rd(h));
            return fill_rounded_on(g, knob, mix(t.dim, t.bg, at), 1.0, rd(h - p(8)));
        }
        fill_rounded_on(g, r, t.fg, 0.2 * (1.0 - at), rd(h));
        let end = if warm { rgb(255, 205, 140) } else { blue(t).1 };
        gradient(g, r, argb(t.accent, at), argb(mix(t.accent, end, if warm { 0.75 } else { 0.35 }), at), rd(h), true);
        let x = r.left + p(2) + ((w - h) as f32 * at) as i32;
        let knob = if warm { mix(WHITE, rgb(255, 232, 196), at) } else { WHITE };
        fill_rounded_on(g, RECT { left: x, top: r.top + p(2), right: x + h - p(4), bottom: r.bottom - p(2) }, knob, 1.0, rd(h - p(4)));
    }
}

/// The colours of the sound's sliders: indigo to lilac, the style's own accent on the square ones.
pub(crate) fn sound(t: &Theme) -> (u32, u32) {
    if t.square { blue(t) } else { (rgb(112, 112, 242), rgb(196, 170, 255)) }
}

/// The colours of the screen's slider and of a switch that is on.
pub(crate) fn blue(t: &Theme) -> (u32, u32) {
    (t.accent, mix(t.accent, if t.glass { rgb(200, 245, 255) } else { WHITE }, 0.65))
}
