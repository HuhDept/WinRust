//! topbar: the dock's status group (language, network, sound, batteries): where each piece stands.

use super::*;

/// One connected device's battery slot inside the dock's status pill.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct DevSlot {
    pub glyph: i32,
    pub glyph_w: i32,
    pub pct: i32,
}

pub(crate) const MAX_DEVS: usize = 4;

/// The dock's status group, px from its left edge: the language's slot, then one pill with the network symbol, the
/// volume, the laptop battery, and any connected Bluetooth/HID devices' batteries.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Status {
    pub lang: i32,      // the language slot's width
    pub pill: i32,      // where the pill starts
    pub wifi: (i32, i32), // the network symbol: its centre and its size (the symbol is 1.25 of it wide, as tall as it)
    pub vol: i32,       // the volume's ink: its left edge
    pub bat: (i32, i32, i32), // the battery: its left edge (-1: none), width and height
    pub pct: i32,       // the percentage's left edge
    pub cuts: (i32, i32), // where the volume's and the battery's parts of the pill start, for the pointer
    pub dev_cut: i32,   // where the connected devices' batteries start (i32::MAX when none)
    pub devs: [DevSlot; MAX_DEVS],
    pub dev_n: usize,
    pub w: i32,         // the whole group
}

/// `u`: px per unit (a symbol's box is 16 units); `vol_w`: the volume glyph's ink; `pct_w`: the percentage's text,
/// None without a battery.
#[cfg(test)]
pub(crate) fn status_layout(u: f32, vol_w: i32, pct_w: Option<i32>) -> Status {
    status_layout_devs(u, vol_w, pct_w, &[], [true; 2])
}

pub(crate) fn status_layout_devs(u: f32, vol_w: i32, pct_w: Option<i32>, dev_pct_ws: &[i32], [has_lang, has_net]: [bool; 2]) -> Status {
    let r = |v: f32| (v * u).round() as i32;
    let (pad, gap) = (r(9.0), r(9.0));
    let (lang, size) = (if has_lang { r(36.0) } else { 0 }, r(13.5)); // as tall as the volume glyph's ink
    let wifi_w = (size as f32 * 1.25).round() as i32;
    let pill = if has_lang { lang + r(2.0) } else { 0 };
    let x0 = pill + pad;
    let has_vol = vol_w > 0;
    let vol = x0 + if has_net { wifi_w + if has_vol { gap } else { 0 } } else { 0 };
    let mut st = Status { lang, pill, wifi: (x0 + wifi_w / 2, size), vol, bat: (-1, r(22.0), r(11.0)), cuts: (if has_net { x0 + wifi_w + gap / 2 } else { 0 }, i32::MAX), dev_cut: i32::MAX, ..Default::default() };
    let mut end = vol + vol_w;
    if let Some(pw) = pct_w {
        st.bat.0 = end + if has_net || has_vol { gap } else { 0 };
        st.cuts.1 = st.bat.0 - gap / 2;
        if pw > 0 {
            st.pct = st.bat.0 + st.bat.1 + r(2.5) + r(5.5); // after the battery's nub
            end = st.pct + pw;
        } else {
            st.pct = -1;
            end = st.bat.0 + st.bat.1 + r(2.5); // battery nub only when percentage text is hidden
        }
    }
    let (dev_gw, dev_gap) = (r(16.0), r(3.5));
    for (i, &dw) in dev_pct_ws.iter().take(MAX_DEVS).enumerate() {
        let gx = end + if i > 0 || has_net || has_vol || pct_w.is_some() { gap } else { 0 };
        if i == 0 { st.dev_cut = gx - gap / 2; }
        let px = gx + dev_gw + dev_gap;
        st.devs[i] = DevSlot { glyph: gx, glyph_w: dev_gw, pct: px };
        st.dev_n = i + 1;
        end = px + dw;
    }
    st.w = if has_net || has_vol || pct_w.is_some() || st.dev_n > 0 { end + pad } else { pill };
    st
}

thread_local! {
    static STATUS: Cell<(u64, Status, [i32; 4])> = const { Cell::new((0, Status { lang: 0, pill: 0, wifi: (0, 0), vol: 0, bat: (0, 0, 0), pct: 0, cuts: (0, 0), dev_cut: i32::MAX, devs: [DevSlot { glyph: 0, glyph_w: 0, pct: 0 }; MAX_DEVS], dev_n: 0, w: 0 }, [0; 4])) };
}

/// The status group as it stands now, and the volume glyph's ink in its font: where it starts in the glyph's cell
/// (x, then y from the cell's top) and its size. Measured again only when the fonts, battery or devices change.
pub(crate) unsafe fn status() -> (Status, [i32; 4]) {
    let [_, f_small, f_glyph, _] = bar_fonts();
    let pct = BAT.get().0;
    let devs = crate::devbat::list();
    let u = side().1 * crate::SCALE.get();
    let shown = [Opt::NoLang, Opt::NoNet, Opt::NoSound, Opt::NoBatteryPct].map(|o| crate::opt(o) == 0);
    let key = crate::FONTS.get()[0].1 ^ key_of((pct, u.to_bits(), &devs, shown)) | 1;
    let (k, st, ink) = STATUS.get();
    if k == key {
        return (st, ink);
    }
    use windows_sys::Win32::Graphics::Gdi::{GetGlyphOutlineW, GetTextMetricsW, FIXED, GGO_METRICS, GLYPHMETRICS, MAT2, TEXTMETRICW};
    let dc = CreateCompatibleDC(null_mut());
    let old = SelectObject(dc, f_glyph);
    let (mut gm, mut tm): (GLYPHMETRICS, TEXTMETRICW) = (zeroed(), zeroed());
    let one = FIXED { fract: 0, value: 1 };
    let m = MAT2 { eM11: one, eM12: FIXED { fract: 0, value: 0 }, eM21: FIXED { fract: 0, value: 0 }, eM22: one };
    GetTextMetricsW(dc, &mut tm);
    let em = (16.0 * u).round() as i32;
    // the loudest glyph: the others are the same speaker with fewer waves, so they all start where it starts
    let ink = if GetGlyphOutlineW(dc, 0xE995, GGO_METRICS, &mut gm, 0, null_mut(), &m) != u32::MAX && gm.gmBlackBoxX > 0 {
        [gm.gmptGlyphOrigin.x, gm.gmBlackBoxX as i32, tm.tmAscent - gm.gmptGlyphOrigin.y, gm.gmBlackBoxY as i32]
    } else {
        [0, em, em / 8, em * 3 / 4]
    };
    let pw = (pct >= 0).then(|| if shown[3] { text_size(dc, f_small, &format!("{pct}%")).0 } else { 0 });
    let dev_ws: Vec<i32> = devs.iter().take(MAX_DEVS).map(|d| text_size(dc, f_small, &format!("{}%", d.pct)).0).collect();
    SelectObject(dc, old);
    DeleteDC(dc);
    let st = status_layout_devs(u, if shown[2] { ink[1] } else { 0 }, pw, &dev_ws, [shown[0], shown[1]]);
    STATUS.set((key, st, ink));
    (st, ink)
}
