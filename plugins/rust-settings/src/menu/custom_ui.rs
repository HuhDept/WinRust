//! Native interactive editor for the Explorer menus: of files and folders, and of empty space (`cm::Menu`),
//! sharing `winrust_common::contextmenu` directly with `rust-explorer` (zero duplicated catalog or parser code).

use crate::*;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use winrust_common::{contextmenu as cm, style as st, tr};

const HIDDEN_ID_BASE: u8 = 10;
const _: () = assert!(HIDDEN_ID_BASE as usize + cm::CATALOG.len() <= u8::MAX as usize);

static MENU: AtomicU8 = AtomicU8::new(0);

/// The menu the page is about now.
fn menu() -> cm::Menu { cm::Menu::ALL[MENU.load(Relaxed) as usize] }

pub(crate) fn for_files() -> bool { menu() == cm::Menu::Files }

pub(crate) fn menus() -> (Vec<String>, Option<usize>) {
    (cm::Menu::ALL.map(|m| m.label().to_string()).into(), Some(MENU.load(Relaxed) as usize))
}

pub(crate) fn choose_menu(i: usize) {
    MENU.store(i.min(cm::Menu::ALL.len() - 1) as u8, Relaxed);
    fx::FX.with_borrow_mut(|f| f.reorder_clear());
}

/// What an entry of the menu is in the editor.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind { Plain, Custom, CanBeIcon, Icon }

/// The parts of the menu, each with a heading in the editor. The main one has it only under a row of icons.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part { Icons, Main, More }

impl Part {
    fn texts(self) -> (&'static str, &'static str) {
        match self {
            Self::Icons => (tr!("rust_settings.ctx_icon_row"), tr!("rust_settings.ctx_icons_hint")),
            Self::Main => (tr!("rust_settings.ctx_main_menu"), tr!("rust_settings.ctx_main_menu_hint")),
            Self::More => (tr!("common_lib.ctx_more_actions"), tr!("rust_settings.ctx_more_hint")),
        }
    }
}

pub(crate) fn opt_on(id: u8) -> Option<bool> {
    let cfg = menu().load();
    match id {
        0 => Some(cfg.show_more_options),
        1 => Some(cfg.properties_bottom),
        2 => Some(cm::has_icon_row(&cfg.entries)),
        _ => None,
    }
}

pub(crate) fn toggle_opt(id: u8) {
    let mut cfg = menu().load();
    match id {
        0 => cfg.show_more_options = !cfg.show_more_options,
        1 => cfg.properties_bottom = !cfg.properties_bottom,
        2 => { let on = cm::has_icon_row(&cfg.entries); cm::set_icon_row(&mut cfg.entries, !on); }
        _ => return,
    }
    if let Err(e) = menu().save(&cfg) {
        note(e.to_string());
    }
}

pub(crate) fn rows() -> Vec<Row> {
    let cfg = menu().load();
    let entries = &cfg.entries;
    let shown = cm::shown(entries, |_| true);
    let mut v = vec![
        Row::Header(tr!("rust_settings.ctx_menu_items").into()),
        Row::Cycle(tr!("rust_settings.ctx_which_menu").into(), || menu().label().into(), Op::CtxMenu),
        Row::Info(
            tr!("rust_settings.takes_effect_2").into(),
            tr!("rust_settings.immediately_in_running_tools_no_restart").into(),
        ),
    ];
    let (mut first_in_section, mut in_row) = (true, cm::has_icon_row(entries));
    if in_row { v.push(Row::CtxMenuPart(Part::Icons)); }
    for (entry_idx, sep) in shown {
        let kind = match &entries[entry_idx] {
            mark @ (cm::Entry::More | cm::Entry::Icons) => {
                in_row = false;
                v.push(Row::CtxMenuPart(if *mark == cm::Entry::More { Part::More } else { Part::Main }));
                first_in_section = true;
                continue;
            }
            cm::Entry::Custom(_) => Kind::Custom,
            _ if in_row => Kind::Icon,
            cm::Entry::Builtin(item) if item.can_be_icon() => Kind::CanBeIcon,
            _ => Kind::Plain,
        };
        let first = first_in_section || in_row; // no dividers there
        v.push(Row::CtxMenuItem(entry_idx, sep && !first, first, entries[entry_idx].display_label(), kind));
        first_in_section = false;
    }
    v.push(Row::Item(tr!("rust_settings.ctx_add_program").into(), String::new(), Cmd::CtxMenuAction(3)));
    v.push(Row::Item(tr!("rust_settings.ctx_add_custom").into(), String::new(), Cmd::CtxMenuAction(0)));
    v.push(Row::Item(tr!("rust_settings.ctx_edit_file").into(), menu().file_name().into(), Cmd::CtxMenuAction(1)));
    let hidden: Vec<(usize, cm::Item)> = menu()
        .catalog()
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, item)| !entries.iter().any(|e| matches!(e, cm::Entry::Builtin(x) if x == item)))
        .collect();
    let show = tr!("rust_settings.show");
    let files = for_files();
    let groups: &[(Option<cm::Section>, &str)] = if files {
        &[
            (Some(cm::Section::Primary), tr!("rust_settings.ctx_hidden_primary")),
            (Some(cm::Section::FileActions), tr!("rust_settings.ctx_hidden_file_actions")),
        ]
    } else {
        &[(None, tr!("rust_settings.ctx_hidden_items"))]
    };
    for &(section, header) in groups {
        let group: Vec<(usize, cm::Item)> = hidden.iter().copied().filter(|(_, it)| section.is_none_or(|s| it.section() == s)).collect();
        if !group.is_empty() {
            v.push(Row::Header(header.into()));
            for (ci, item) in group {
                v.push(Row::Item(item.label().into(), show.into(), Cmd::CtxMenuAction(HIDDEN_ID_BASE + ci as u8)));
            }
        }
    }
    v.push(Row::Header(tr!("rust_settings.ctx_additional_options").into()));
    v.push(Row::Hint(
        Box::new(Row::Switch(tr!("rust_settings.ctx_icon_row").into(), || opt_on(2), Op::CtxOpt(2))),
        if files { tr!("rust_settings.ctx_icon_row_hint") } else { tr!("rust_settings.ctx_icon_row_hint_empty") }.into(),
    ));
    v.push(Row::Hint(
        Box::new(Row::Switch(tr!("rust_settings.ctx_properties_bottom").into(), || opt_on(1), Op::CtxOpt(1))),
        tr!("rust_settings.ctx_properties_bottom_hint").into(),
    ));
    v.push(Row::Hint(
        Box::new(Row::Switch(tr!("rust_settings.ctx_show_more_options").into(), || opt_on(0), Op::CtxOpt(0))),
        if files { tr!("rust_settings.ctx_show_more_options_hint") } else { tr!("rust_settings.ctx_show_more_options_hint_empty") }.into(),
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

/// The buttons of an entry from the left: into the row of icons or out of it, up, down, the divider above, away.
const CHIPS: [&str; 5] = ["\u{E8A9}", "\u{E74A}", "\u{E74B}", "\u{E738}", "\u{E711}"];
const ICON: usize = 0;
const UP: usize = 1;
const DOWN: usize = 2;
const SEP: usize = 3;
const HIDE: usize = 4;

fn has_chip(k: usize, kind: Kind) -> bool { k != ICON || matches!(kind, Kind::CanBeIcon | Kind::Icon) }

fn chip_rect(k: usize, inner_right: i32, r: RECT, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    let (cw, ch, gap, n) = (p(30), p(26), p(6), CHIPS.len() as i32);
    let start = inner_right - (cw * n + gap * (n - 1));
    let left = start + k as i32 * (cw + gap);
    let cy = (r.top + r.bottom) / 2;
    RECT { left, top: cy - ch / 2, right: left + cw, bottom: cy + ch / 2 }
}

pub(crate) fn click_row(x: i32, right: i32, dpi: i32, entry_idx: usize, is_first: bool) -> bool {
    let p = |v: i32| v * dpi / 96;
    let r = RECT { left: 0, top: 0, right: 0, bottom: p(ROW_H) };
    let Some(act) = (0..CHIPS.len()).find(|&k| {
        let cr = chip_rect(k, right - p(18), r, dpi);
        x >= cr.left && x < cr.right
    }) else {
        return false;
    };
    if act == SEP && is_first {
        return false;
    }
    let mut cfg = menu().load();
    let entries = &mut cfg.entries;
    let changed = match act {
        ICON => cm::toggle_icon(entries, entry_idx),
        UP | DOWN => {
            let up = act == UP;
            let neighbor = if up {
                entries.get(..entry_idx).and_then(|s| s.iter().rposition(|e| !matches!(e, cm::Entry::Sep)))
            } else {
                entries
                    .get(entry_idx + 1..)
                    .and_then(|s| s.iter().position(|e| !matches!(e, cm::Entry::Sep)).map(|o| entry_idx + 1 + o))
            };
            let crossing = neighbor.is_some_and(|j| matches!(entries.get(j), Some(cm::Entry::More | cm::Entry::Icons)));
            let ok = cm::shift(entries, entry_idx, up);
            if ok
                && !crossing
                && let Some(new_idx) = neighbor
            {
                fx::FX.with_borrow_mut(|f| f.reorder_swap(entry_idx, new_idx, if up { -1.0 } else { 1.0 }));
            }
            ok
        }
        SEP => cm::toggle_sep(entries, entry_idx),
        _ => {
            let ok = cm::remove(entries, entry_idx);
            if ok { fx::FX.with_borrow_mut(|f| f.reorder_clear()); }
            ok
        }
    };
    changed && menu().save(&cfg).is_ok()
}

pub(crate) unsafe fn paint_row(
    dc: HDC,
    ink: &mut Ink,
    r: RECT,
    label: &str,
    sep: bool,
    is_first: bool,
    kind: Kind,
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
    let active = |k: usize| (k == SEP && sep) || (k == ICON && kind == Kind::Icon);
    unsafe {
        glass::with_canvas(dc, |g| {
            if sep {
                glass::fill_rounded_on(g, RECT { top: r.top, bottom: r.top + p(2), ..inner }, t.accent, 0.62, rd(2));
            }
            for k in (0..CHIPS.len()).filter(|&k| has_chip(k, kind)) {
                let cr = chip_rect(k, inner.right, r, dpi);
                let active = active(k);
                let off = k == SEP && is_first;
                let bd = if active { t.accent } else if k == HIDE { mix(pill_bd, st::BAD, 0.35) } else { pill_bd };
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
        let display = if kind == Kind::Custom {
            format!("{label} ({})", tr!("rust_settings.ctx_custom_tag"))
        } else {
            label.to_string()
        };
        ink.body(14.0, &display, RECT { left: inner.left, right: text_right, ..r }, t.fg, DT_LEFT);
        for (k, g) in CHIPS.iter().enumerate().filter(|&(k, _)| has_chip(k, kind)) {
            let cr = chip_rect(k, inner.right, r, dpi);
            let fg = if k == SEP && is_first {
                mix(t.dim, t.card, 0.45)
            } else if active(k) {
                t.accent
            } else if k == HIDE {
                st::BAD
            } else {
                t.fg
            };
            ink.icon(11.0, g, cr, fg, DT_CENTER);
        }
    }
}

pub(crate) unsafe fn paint_part(dc: HDC, ink: &mut Ink, r: RECT, inner: RECT, part: Part, t: &Theme, p: &dyn Fn(i32) -> i32) {
    let (title, hint) = part.texts();
    unsafe {
        glass::with_canvas(dc, |g| {
            glass::fill_rounded_on(g, RECT { left: inner.left, right: inner.right, top: r.top + p(5), bottom: r.top + p(6) }, t.accent, 0.55, p(1));
            glass::fill_rounded_on(g, RECT { left: inner.left, right: inner.right, top: r.bottom - p(5), bottom: r.bottom - p(4) }, t.fg, 0.12, p(1));
        });
    }
    ink.bold(14.0, title, RECT { top: r.top + p(8), bottom: r.top + p(29), ..inner }, t.accent, DT_LEFT);
    ink.body(12.0, hint, RECT { top: r.top + p(28), bottom: r.bottom - p(5), ..inner }, t.dim, DT_LEFT);
}

pub(crate) fn run_action(hwnd: HWND, id: u8) -> Option<String> {
    match id {
        0 => {
            unsafe { open_prompt(hwnd, Prompt::CtxCustom) };
            None
        }
        1 => {
            let path = menu().path()?;
            if !path.exists()
                && let Err(e) = menu().save(&menu().load())
            {
                return Some(e.to_string());
            }
            let notepad = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\notepad.exe");
            let _ = winrust_common::launch::executable_args(&notepad, &[&path.to_string_lossy()]);
            None
        }
        2 => match menu().reset() {
            Ok(()) => {
                fx::FX.with_borrow_mut(|f| f.reorder_clear());
                Some(tr!("rust_settings.ctx_reset_done").into())
            }
            Err(e) => Some(e.to_string()),
        },
        3 => {
            let exe = sys::pick_file(hwnd, "*.exe\0*.exe")?;
            let name = std::path::Path::new(&exe).file_stem()?.to_string_lossy().into_owned();
            let open_with = || trf!("rust_settings.ctx_open_with_program", name);
            // on the desktop nothing is there to open: the program alone
            let (label, args) = match menu() {
                cm::Menu::Files => (open_with(), "{path}"),
                cm::Menu::Folder => (open_with(), "{dir}"),
                cm::Menu::Desktop => (name, ""),
            };
            add_custom(cm::CustomItem { label, exe, args: args.into(), scope: cm::Scope::All }).err()
        }
        id if id >= HIDDEN_ID_BASE => {
            let &item = menu().catalog().get((id - HIDDEN_ID_BASE) as usize)?;
            let mut cfg = menu().load();
            if menu().restore(&mut cfg.entries, item)
                && let Err(e) = menu().save(&cfg)
            {
                return Some(e.to_string());
            }
            None
        }
        _ => None,
    }
}

fn add_custom(item: cm::CustomItem) -> Result<(), String> {
    let mut cfg = menu().load();
    if !cm::add_custom(&mut cfg.entries, item) {
        return Err(tr!("rust_settings.ctx_custom_invalid").into());
    }
    menu().save(&cfg).map_err(|e| e.to_string())
}

pub(crate) fn submit_custom(input: &str) -> Result<String, String> {
    add_custom(cm::parse_custom_line(input).ok_or(tr!("rust_settings.ctx_custom_invalid"))?)?;
    Ok(tr!("rust_settings.ctx_custom_added").into())
}
