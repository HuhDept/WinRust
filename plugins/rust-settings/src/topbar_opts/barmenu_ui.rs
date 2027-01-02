//! Native interactive editor for the taskbar right-click menu (`%APPDATA%\topbar-barmenu.txt`),
//! sharing `winrust_common::barmenu` directly with `topbar` (zero duplicated catalog or parser code).

use super::appdata_dir;
use crate::*;
use winrust_common::{barmenu as bm, style as st, tr};

fn order() -> Vec<bm::Entry> {
    let txt = appdata_dir().and_then(|d| std::fs::read_to_string(d.join("topbar-barmenu.txt")).ok()).unwrap_or_default();
    bm::parse(&txt)
}

fn save(entries: &[bm::Entry]) {
    if let Some(d) = appdata_dir() {
        let _ = std::fs::write(d.join("topbar-barmenu.txt"), bm::serialize(entries));
    }
}

fn cat_index(item: bm::Item) -> u8 {
    bm::CATALOG.iter().position(|&x| x == item).unwrap_or(0) as u8
}

pub(super) fn rows() -> Vec<Row> {
    let entries = order();
    let op = st::bar_opacity();
    let shown = bm::shown(&entries, |_| true);
    let mut v = vec![
        Row::Header(tr!("rust_settings.menu_items").into()),
    ];
    for (idx, (item, sep)) in shown.into_iter().enumerate() {
        v.push(Row::BarMenuItem(cat_index(item), sep, idx == 0));
    }
    let hidden: Vec<(usize, bm::Item)> = bm::CATALOG.iter().copied().enumerate()
        .filter(|(_, i)| !entries.iter().any(|e| matches!(e, bm::Entry::Item(x) if x == i)))
        .collect();
    if !hidden.is_empty() {
        v.push(Row::Header(tr!("rust_settings.hidden_items").into()));
        let show = tr!("rust_settings.show");
        for (ci, item) in hidden {
            v.push(Row::Item(bm::label(item, op), show.into(), Cmd::BarAction(30 + ci as u8)));
        }
    }
    v.extend([
        Row::Header(tr!("rust_settings.defaults_2").into()),
        Row::Item(tr!("rust_settings.reset_bar_menu_to_default").into(), String::new(), Cmd::BarAction(0)),
    ]);
    v
}

pub(super) fn restore(cat_idx: usize) {
    let Some(&item) = bm::CATALOG.get(cat_idx) else { return };
    let mut entries = order();
    if !entries.iter().any(|e| matches!(e, bm::Entry::Item(x) if *x == item)) {
        entries.push(bm::Entry::Item(item));
        save(&entries);
    }
}

pub(super) fn apply_chip(entries: &mut Vec<bm::Entry>, item: bm::Item, action: u8) {
    match action {
        0 => _ = bm::shifted(entries, item, true),
        1 => _ = bm::shifted(entries, item, false),
        2 => _ = bm::divided(entries, item),
        _ => entries.retain(|e| !matches!(e, bm::Entry::Item(x) if *x == item)),
    }
}

fn chip_rect(k: usize, inner_right: i32, r: RECT, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    let (cw, ch, gap) = (p(30), p(26), p(6));
    let start = inner_right - (cw * 4 + gap * 3);
    let left = start + k as i32 * (cw + gap);
    let cy = (r.top + r.bottom) / 2;
    RECT { left, top: cy - ch / 2, right: left + cw, bottom: cy + ch / 2 }
}

pub(crate) fn click_row(x: i32, right: i32, dpi: i32, cat_idx: u8, is_first: bool) -> bool {
    let Some(&item) = bm::CATALOG.get(cat_idx as usize) else { return false };
    let p = |v: i32| v * dpi / 96;
    let r = RECT { left: 0, top: 0, right: 0, bottom: p(ROW_H) };
    let Some(act) = (0..4).find(|&k| { let cr = chip_rect(k, right - p(FORM_PAD), r, dpi); x >= cr.left && x < cr.right }) else { return false };
    if act == 2 && is_first { return false; }
    let mut entries = order();
    apply_chip(&mut entries, item, act as u8);
    save(&entries);
    true
}

pub(crate) unsafe fn paint_row(dc: HDC, ink: &mut Ink, r: RECT, cat_idx: u8, sep: bool, is_first: bool, t: &Theme, dpi: i32) {
    let Some(&item) = bm::CATALOG.get(cat_idx as usize) else { return };
    let p = |v: i32| v * dpi / 96;
    let rd = |v: i32| if t.square { 0 } else { p(v) };
    let inner = RECT { left: r.left + p(FORM_PAD), right: r.right - p(FORM_PAD), ..r };
    let first_chip = chip_rect(0, inner.right, r, dpi);
    let glyphs = ["\u{E74A}", "\u{E74B}", "\u{E738}", "\u{E711}"];
    unsafe {
        glass::with_canvas(dc, |g| {
            if sep {
                glass::fill_rounded_on(g, RECT { top: r.top, bottom: r.top + p(2), ..inner }, t.accent, 0.62, rd(2));
            }
            for k in 0..4 {
                let cr = chip_rect(k, inner.right, r, dpi);
                let active = k == 2 && sep;
                let off = k == 2 && is_first;
                let bg = if active { t.accent } else { t.field() };
                glass::fill_rounded_on(g, cr, bg, if off { 0.45 } else { 1.0 }, rd(diameter::CONTROL));
            }
        });
        ink.body(type_scale::LINK, &bm::label(item, st::bar_opacity()), RECT { left: inner.left, right: (first_chip.left - p(space::CONTROL)).max(inner.left), ..r }, t.fg, DT_LEFT);
        for (k, g) in glyphs.iter().enumerate() {
            let cr = chip_rect(k, inner.right, r, dpi);
            let fg = if k == 2 && is_first { mix(t.dim, t.card, 0.45) } else if k == 2 && sep { t.on_accent } else if k == 3 { t.bad } else { t.fg };
            ink.icon(glyph_size::SMALL, g, cr, fg, DT_CENTER);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_menu_chips_move_divide_and_hide() {
        let mut entries = bm::parse("lock\nbars\n");
        apply_chip(&mut entries, bm::Item::BarSettings, 2);
        assert!(bm::has_divider_above(&entries, bm::Item::BarSettings));
        apply_chip(&mut entries, bm::Item::BarSettings, 0);
        assert_eq!(bm::shown(&entries, |_| true)[0].0, bm::Item::BarSettings);
        apply_chip(&mut entries, bm::Item::Lock, 3);
        assert!(!entries.iter().any(|e| matches!(e, bm::Entry::Item(bm::Item::Lock))));
    }
}
