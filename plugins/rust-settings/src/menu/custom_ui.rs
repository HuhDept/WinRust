//! Native interactive editor for the Explorer quick context menu (`%APPDATA%\WinRust\context-menu.txt`),
//! sharing `winrust_common::contextmenu` directly with `rust-explorer` (zero duplicated catalog or parser code).

use crate::*;
use winrust_common::{contextmenu as cm, style as st, tr};

const HIDDEN_ID_BASE: u8 = 10;
const _: () = assert!(HIDDEN_ID_BASE as usize + cm::CATALOG.len() <= u8::MAX as usize);

pub(crate) fn opt_on(id: u8) -> Option<bool> {
    let cfg = cm::load_config();
    match id {
        0 => Some(cfg.show_more_options),
        1 => Some(cfg.properties_bottom),
        _ => None,
    }
}

pub(crate) fn toggle_opt(id: u8) {
    let mut cfg = cm::load_config();
    match id {
        0 => cfg.show_more_options = !cfg.show_more_options,
        1 => cfg.properties_bottom = !cfg.properties_bottom,
        _ => return,
    }
    if let Err(e) = cm::save_config(&cfg) {
        note(e.to_string());
    }
}

pub(crate) fn rows() -> Vec<Row> {
    let cfg = cm::load_config();
    let entries = &cfg.entries;
    let shown = cm::shown(entries, |_| true);
    let mut v = vec![
        Row::Header(tr!("rust_settings.ctx_menu_items").into()),
        Row::Info(
            tr!("rust_settings.takes_effect_2").into(),
            tr!("rust_settings.immediately_in_running_tools_no_restart").into(),
        ),
    ];
    if !entries.iter().any(|e| matches!(e, cm::Entry::More)) {
        v.push(Row::Item(tr!("rust_settings.ctx_use_more").into(), String::new(), Cmd::CtxMenuAction(3)));
    }
    let mut first_in_section = true;
    for (entry_idx, sep) in shown {
        let entry = &entries[entry_idx];
        if matches!(entry, cm::Entry::More) {
            v.push(Row::CtxMenuMore);
            first_in_section = true;
            continue;
        }
        let is_custom = matches!(entry, cm::Entry::Custom(_));
        v.push(Row::CtxMenuItem(entry_idx, sep && !first_in_section, first_in_section, entry.display_label(), is_custom));
        first_in_section = false;
    }
    v.push(Row::Item(tr!("rust_settings.ctx_add_custom").into(), String::new(), Cmd::CtxMenuAction(0)));
    v.push(Row::Item(tr!("rust_settings.ctx_edit_file").into(), "context-menu.txt".into(), Cmd::CtxMenuAction(1)));
    let hidden: Vec<(usize, cm::Item)> = cm::CATALOG
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, item)| !entries.iter().any(|e| matches!(e, cm::Entry::Builtin(x) if x == item)))
        .collect();
    let show = tr!("rust_settings.show");
    for (section, header) in [
        (cm::Section::Primary, tr!("rust_settings.ctx_hidden_primary")),
        (cm::Section::FileActions, tr!("rust_settings.ctx_hidden_file_actions")),
    ] {
        let group: Vec<(usize, cm::Item)> = hidden.iter().copied().filter(|(_, it)| it.section() == section).collect();
        if !group.is_empty() {
            v.push(Row::Header(header.into()));
            for (ci, item) in group {
                v.push(Row::Item(item.label().into(), show.into(), Cmd::CtxMenuAction(HIDDEN_ID_BASE + ci as u8)));
            }
        }
    }
    v.push(Row::Header(tr!("rust_settings.ctx_additional_options").into()));
    v.push(Row::Hint(
        Box::new(Row::Switch(tr!("rust_settings.ctx_properties_bottom").into(), || opt_on(1), Op::CtxOpt(1))),
        tr!("rust_settings.ctx_properties_bottom_hint").into(),
    ));
    v.push(Row::Hint(
        Box::new(Row::Switch(tr!("rust_settings.ctx_show_more_options").into(), || opt_on(0), Op::CtxOpt(0))),
        tr!("rust_settings.ctx_show_more_options_hint").into(),
    ));
    v.push(Row::Hint(
        Box::new(Row::Switch(
            tr!("rust_settings.ctx_always_full_menu").into(),
            || explorer_opts::flag(explorer_opts::FULL_MENU),
            Op::ExplorerFlag(explorer_opts::FULL_MENU),
        )),
        tr!("rust_settings.ctx_always_full_menu_hint").into(),
    ));
    v.push(Row::Item(tr!("rust_settings.ctx_reset_defaults").into(), String::new(), Cmd::CtxMenuAction(2)));
    v
}

fn chip_rect(k: usize, inner_right: i32, r: RECT, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    let (cw, ch, gap) = (p(30), p(26), p(6));
    let start = inner_right - (cw * 4 + gap * 3);
    let left = start + k as i32 * (cw + gap);
    let cy = (r.top + r.bottom) / 2;
    RECT { left, top: cy - ch / 2, right: left + cw, bottom: cy + ch / 2 }
}

pub(crate) fn click_row(x: i32, right: i32, dpi: i32, entry_idx: usize, is_first: bool) -> bool {
    let p = |v: i32| v * dpi / 96;
    let r = RECT { left: 0, top: 0, right: 0, bottom: p(ROW_H) };
    let Some(act) = (0..4).find(|&k| {
        let cr = chip_rect(k, right - p(18), r, dpi);
        x >= cr.left && x < cr.right
    }) else {
        return false;
    };
    if act == 2 && is_first {
        return false;
    }
    let mut entries = cm::load();
    let changed = match act {
        0 | 1 => {
            let up = act == 0;
            let neighbor = if up {
                entries.get(..entry_idx).and_then(|s| s.iter().rposition(|e| !matches!(e, cm::Entry::Sep)))
            } else {
                entries
                    .get(entry_idx + 1..)
                    .and_then(|s| s.iter().position(|e| !matches!(e, cm::Entry::Sep)).map(|o| entry_idx + 1 + o))
            };
            let crossing_more = neighbor.is_some_and(|j| matches!(entries.get(j), Some(cm::Entry::More)));
            let ok = cm::shift(&mut entries, entry_idx, up);
            if ok
                && !crossing_more
                && let Some(new_idx) = neighbor
            {
                fx::FX.with_borrow_mut(|f| f.reorder_swap(entry_idx, new_idx, if up { -1.0 } else { 1.0 }));
            }
            ok
        }
        2 => cm::toggle_sep(&mut entries, entry_idx),
        _ => {
            let ok = cm::remove(&mut entries, entry_idx);
            if ok { fx::FX.with_borrow_mut(|f| f.reorder_clear()); }
            ok
        }
    };
    changed && cm::save(&entries).is_ok()
}

pub(crate) unsafe fn paint_row(
    dc: HDC,
    ink: &mut Ink,
    r: RECT,
    label: &str,
    sep: bool,
    is_first: bool,
    is_custom: bool,
    t: &Theme,
    dpi: i32,
) {
    let p = |v: i32| v * dpi / 96;
    let rd = |v: i32| if t.square { 0 } else { p(v) };
    let b = p(1).max(1);
    let inner = RECT { left: r.left + p(18), right: r.right - p(18), ..r };
    let first_chip = chip_rect(0, inner.right, r, dpi);
    let pill_bg = if t.light { mix(t.card, t.fg, 0.08) } else { mix(t.card, t.fg, 0.13) };
    let pill_bd = mix(t.fg, t.card, 0.68);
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
                let bd = if active { t.accent } else if k == 3 { mix(pill_bd, st::BAD, 0.35) } else { pill_bd };
                let bg = if active { mix(pill_bg, t.accent, 0.28) } else { pill_bg };
                glass::fill_rounded_on(g, cr, bd, if off { 0.22 } else if active { 0.9 } else { 0.55 }, rd(12));
                glass::fill_rounded_on(
                    g,
                    RECT { left: cr.left + b, top: cr.top + b, right: cr.right - b, bottom: cr.bottom - b },
                    bg,
                    if off { 0.45 } else { 0.96 },
                    rd(10),
                );
            }
        });
        let text_right = (first_chip.left - p(12)).max(inner.left);
        let display = if is_custom {
            format!("{label} ({})", tr!("rust_settings.ctx_custom_tag"))
        } else {
            label.to_string()
        };
        ink.body(14.0, &display, RECT { left: inner.left, right: text_right, ..r }, t.fg, DT_LEFT);
        for (k, g) in glyphs.iter().enumerate() {
            let cr = chip_rect(k, inner.right, r, dpi);
            let fg = if k == 2 && is_first {
                mix(t.dim, t.card, 0.45)
            } else if k == 2 && sep {
                t.accent
            } else if k == 3 {
                st::BAD
            } else {
                t.fg
            };
            ink.icon(11.0, g, cr, fg, DT_CENTER);
        }
    }
}

pub(crate) unsafe fn paint_more_row(dc: HDC, ink: &mut Ink, r: RECT, inner: RECT, t: &Theme, p: &dyn Fn(i32) -> i32) {
    unsafe {
        glass::with_canvas(dc, |g| {
            glass::fill_rounded_on(g, RECT { left: inner.left, right: inner.right, top: r.top + p(5), bottom: r.top + p(6) }, t.accent, 0.55, p(1));
            glass::fill_rounded_on(g, RECT { left: inner.left, right: inner.right, top: r.bottom - p(5), bottom: r.bottom - p(4) }, t.fg, 0.12, p(1));
        });
    }
    ink.bold(14.0, tr!("common_lib.ctx_more_actions"), RECT { top: r.top + p(8), bottom: r.top + p(29), ..inner }, t.accent, DT_LEFT);
    ink.body(12.0, tr!("rust_settings.ctx_more_hint"), RECT { top: r.top + p(28), bottom: r.bottom - p(5), ..inner }, t.dim, DT_LEFT);
}

pub(crate) fn run_action(hwnd: HWND, id: u8) -> Option<String> {
    match id {
        0 => {
            unsafe { open_prompt(hwnd, Prompt::CtxCustom) };
            None
        }
        1 => {
            let path = cm::config_path()?;
            if !path.exists()
                && let Err(e) = cm::save(&cm::load())
            {
                return Some(e.to_string());
            }
            let notepad = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\notepad.exe");
            let _ = winrust_common::launch::executable_args(&notepad, &[&path.to_string_lossy()]);
            None
        }
        2 => match cm::reset() {
            Ok(()) => {
                fx::FX.with_borrow_mut(|f| f.reorder_clear());
                Some(tr!("rust_settings.ctx_reset_done").into())
            }
            Err(e) => Some(e.to_string()),
        },
        3 => {
            let mut entries = cm::load();
            if cm::add_more_section(&mut entries)
                && let Err(e) = cm::save(&entries)
            {
                return Some(e.to_string());
            }
            None
        }
        id if id >= HIDDEN_ID_BASE => {
            let &item = cm::CATALOG.get((id - HIDDEN_ID_BASE) as usize)?;
            let mut entries = cm::load();
            if cm::restore(&mut entries, item)
                && let Err(e) = cm::save(&entries)
            {
                return Some(e.to_string());
            }
            None
        }
        _ => None,
    }
}

pub(crate) fn submit_custom(input: &str) -> Result<String, String> {
    let Some(item) = cm::parse_custom_line(input) else {
        return Err(tr!("rust_settings.ctx_custom_invalid").into());
    };
    let mut entries = cm::load();
    if !cm::add_custom(&mut entries, item) {
        return Err(tr!("rust_settings.ctx_custom_invalid").into());
    }
    cm::save(&entries).map_err(|e| e.to_string())?;
    Ok(tr!("rust_settings.ctx_custom_added").into())
}
