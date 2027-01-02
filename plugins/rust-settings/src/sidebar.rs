//! rust-settings: the sidebar. The window title, the search over every page's rows, the pages with their live
//! badges, and the signed-in user (opens About).

use super::*;

mod groups;
mod header;
mod scroll;
pub(super) use scroll::{drag_thumb, press_track};
use groups::{Entry, GROUP_GAP, entry_rect, entry_tops, line_text, resolve_item, scroll_to, step_item};
pub(super) use groups::{entries, max_scroll, reveal};
#[cfg(test)]
use groups::{entries_with, first_item, page_group, total_height};
use header::{header, icon_slot};

pub(super) use tokens::nav::{TOP as NAV_TOP, ITEM_H as NAV_H, ITEM_STEP as NAV_STEP, SEARCH};
use tokens::nav::FOOTER_H as FOOT;
pub(super) const NAV_SEARCH: i32 = 102;
const EM_SETCUEBANNER: u32 = 0x1501;

/// What the pointer is over in the sidebar.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Nav {
    Search,
    Track,
    Item(usize),
    User,
}

fn search_pill(dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    RECT { left: p(space::PANEL), top: p(SEARCH.0), right: p(SIDE - space::PANEL), bottom: p(SEARCH.1) }
}

fn search_placeholder_for(l: winrust_common::Lang) -> &'static str {
    use winrust_common::Lang::*;
    match l {
        Ru => "Поиск настроек", En => "Search settings", Ja => "設定を検索", Pt => "Buscar configurações",
        Zh => "搜索设置", Cs => "Hledat v nastavení", Es => "Buscar ajustes", De => "Einstellungen suchen",
        Fr => "Rechercher", Tr => "Ayarlarda ara", ZhTw => "搜尋設定", Ko => "설정 검색", Uk => "Пошук налаштувань", Ar => "البحث في الإعدادات", Pl => "Szukaj ustawień", Id => "Cari pengaturan", Nl => "Instellingen zoeken", It => "Cerca impostazioni", Lo => "ຄົ້ນຫາການຕັ້ງຄ່າ",
    }
}

fn search_placeholder_rect(dpi: i32) -> RECT {
    let (sp, p) = (search_pill(dpi), |v: i32| v * dpi / 96);
    RECT { left: icon_slot(sp, dpi).right, right: sp.right - p(tokens::nav::HINT_START + 2), ..sp }
}

fn search_hint_rect(dpi: i32) -> RECT {
    let (sp, p) = (search_pill(dpi), |v: i32| v * dpi / 96);
    RECT { left: sp.right - p(tokens::nav::HINT_START), right: sp.right - p(tokens::nav::HINT_END), ..sp }
}

/// The text field inside the pill.
pub(super) fn field(dpi: i32) -> RECT {
    let (r, p) = (search_pill(dpi), |v: i32| v * dpi / 96);
    RECT { left: icon_slot(r, dpi).right, top: r.top + p(text_entry::UNDERLINE), right: r.right - p(control::TEXT_PAD), bottom: r.bottom - p(text_entry::UNDERLINE) }
}

fn user_pill(ch: i32, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    RECT { left: p(space::PANEL), top: ch - p(FOOT - space::COMPACT), right: p(SIDE - space::PANEL), bottom: ch - p(space::COMPACT) }
}

/// Slivers at either end of the list are neither visible nor interactive.
fn shown(top: i32, bottom: i32, height: i32, dpi: i32) -> bool {
    let p = |v: i32| v * dpi / 96;
    top >= p(NAV_TOP - space::TIGHT) && bottom <= height - p(FOOT) - p(tokens::nav::FOOTER_GAP) + p(space::TIGHT)
}

/// What is under (x, y) (device px).
pub(super) fn at(a: &App, x: i32, y: i32, ch: i32) -> Option<Nav> {
    let p = |v: i32| v * a.dpi / 96;
    let within = |r: RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
    if within(search_pill(a.dpi)) {
        return Some(Nav::Search);
    }
    if within(user_pill(ch, a.dpi)) {
        return Some(Nav::User);
    }
    if x < p(space::PANEL) || x >= p(SIDE) || y < p(NAV_TOP) || y >= ch - p(FOOT) - p(tokens::nav::FOOTER_GAP) {
        return None;
    }
    let list = entries(&a.pages, &a.nav_query);
    if x >= p(SIDE) - p(scrollbar::HIT_WIDTH) {
        return scroll::bar(&list, ch, a.dpi).thumb(a.nav_scroll).map(|_| Nav::Track);
    }
    let tops = entry_tops(&list);
    let scroll = a.nav_scroll.clamp(0, max_scroll(&list, ch * 96 / a.dpi.max(1)));
    (0..list.len()).find(|&i| {
        let r = entry_rect(&list, &tops, i, scroll, a.dpi);
        list[i].is_item() && within(r) && shown(r.top, r.bottom, ch, a.dpi)
    }).map(Nav::Item)
}

/// Opens line `i` of the list; a row the search found is scrolled to and marked.
pub(super) unsafe fn open(hwnd: HWND, i: usize) {
    let entry = APP.with_borrow(|a| entries(&a.pages, &a.nav_query).into_iter().nth(i));
    unsafe {
        if !GetDlgItem(hwnd, NAV_SEARCH).is_null() { close_search(hwnd); }
        match entry {
            Some(Entry::Overview) => {
                mini::forget_back();
                if bt::picker_open() { bt::fold(); }
                security::close_view();
                topbar_opts::go_cards();
                go_home(hwnd);
            }
            Some(Entry::Item(e)) => find::open(hwnd, e),
            _ => {}
        }
    }
}

/// Keys of the search field: Up and Down pick a line, Enter opens the picked one, or the first; Enter and Esc end the search.
pub(super) unsafe fn key(hwnd: HWND, k: VIRTUAL_KEY) {
    let picked = APP.with_borrow(|a| if let Some(Nav::Item(i)) = a.nav_hover { Some(i) } else { None });
    unsafe {
        if matches!(k, VK_UP | VK_DOWN) {
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            APP.with_borrow_mut(|a| {
                let list = entries(&a.pages, &a.nav_query);
                let Some(to) = step_item(&list, picked, k == VK_UP) else { return };
                (a.nav_hover, a.nav_scroll) = (Some(Nav::Item(to)), scroll_to(&list, to, a.nav_scroll, rc.bottom * 96 / a.dpi.max(1)));
            });
            InvalidateRect(hwnd, null(), 0);
            return;
        }
        if k == VK_RETURN
            && let Some(i) = APP.with_borrow(|a| resolve_item(&entries(&a.pages, &a.nav_query), picked)) {
                open(hwnd, i);
                return;
            }
        close_search(hwnd);
    }
}

/// Whether opening or reopening Settings should auto-focus the sidebar search pill.
#[cfg_attr(not(test), allow(dead_code))] // wired by startup/reopen auto-focus (local-15)
pub(crate) fn should_auto_focus_search(mini_active: bool, page: Option<usize>, has_app_query: bool, modal_active: bool) -> bool {
    !mini_active && !modal_active && !(page == Some(APPS_PAGE) && has_app_query)
}

/// Puts the cursor in the search pill.
pub(super) unsafe fn focus_search(hwnd: HWND) {
    unsafe {
        let mut ed = GetDlgItem(hwnd, NAV_SEARCH);
        if ed.is_null() {
            let (dpi, font) = APP.with_borrow(|a| (a.dpi, a.fonts[0]));
            let e = field(dpi);
            ed = CreateWindowExW(0, wide("EDIT").as_ptr(), null(), WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32, e.left, e.top, e.right - e.left, e.bottom - e.top, hwnd, NAV_SEARCH as HMENU, GetModuleHandleW(null()), null());
            if ed.is_null() {
                return;
            }
            SendMessageW(ed, WM_SETFONT, font as usize, 0);
            winrust_common::ui::place_inline_edit(ed, e, font, dpi);
            SendMessageW(ed, EM_LIMITTEXT, 100, 0);
            let cue = wide(search_placeholder_for(lang!()));
            SendMessageW(ed, EM_SETCUEBANNER, 1, cue.as_ptr() as LPARAM);
            EDIT_PROC.store(SetWindowLongPtrW(ed, GWLP_WNDPROC, edit_proc as *const () as isize), std::sync::atomic::Ordering::Relaxed);
        }
        SetFocus(ed);
        SendMessageW(ed, EM_SETSEL, 0, -1);
        InvalidateRect(hwnd, null(), 0);
    }
}

/// Empties the search and takes its field away: the list shows every page again.
pub(super) unsafe fn close_search(hwnd: HWND) {
    unsafe {
        let ed = GetDlgItem(hwnd, NAV_SEARCH);
        if !ed.is_null() {
            if GetFocus() == ed {
                SetFocus(hwnd);
            }
            DestroyWindow(ed);
        }
        APP.with_borrow_mut(|a| {
            a.nav_query.clear();
            (a.nav_scroll, a.nav_hover) = (0, None);
        });
        InvalidateRect(hwnd, null(), 0);
    }
}

pub(super) unsafe fn paint(mem: HDC, a: &App, t: &Theme, ch: i32, searching: bool, ink: &mut Ink) {
    let p = |v: i32| v * a.dpi / 96;
    let rd = |v: i32| if t.square { 0 } else { p(v) };
    let list = entries(&a.pages, &a.nav_query);
    let tops = entry_tops(&list);
    let track = scroll::bar(&list, ch, a.dpi);
    let scroll = a.nav_scroll.clamp(0, track.max);
    let hot = |n: Nav| if a.nav_hover == Some(n) { 1.0 } else { 0.0 };
    let lg = header(a.dpi);
    let (sp, us, foot) = (search_pill(a.dpi), user_pill(ch, a.dpi), ch - p(FOOT));
    let row = |i: usize| entry_rect(&list, &tops, i, scroll, a.dpi);
    let shown = |r: &RECT| shown(r.top, r.bottom, ch, a.dpi);
    let current = |entry: &Entry| match entry {
        Entry::Overview => a.home,
        Entry::Item(e) => !a.home && e.page == a.page && e.name.is_empty(),
        Entry::Group(_) => false,
    };
    unsafe {
        let badges: Vec<(usize, overview::Badge, i32)> = list.iter().enumerate().filter_map(|(i, entry)| {
            let Entry::Item(e) = entry else { return None };
            if (!e.name.is_empty() && e.page != SHORTCUTS_PAGE) || !shown(&row(i)) || (t.contrast && current(entry)) { return None; }
            let b = overview::badge(e.page)?;
            let w = match &b {
                overview::Badge::Good(s) | overview::Badge::Plain(s) => text_width(mem, a.fonts[3], s) + p(space::PANEL),
                _ => p(space::GROUP),
            };
            Some((i, b, w))
        }).collect();
        let pill = |i: usize, w: i32| {
            let r = row(i);
            RECT { left: r.right - p(space::COMPACT) - w, top: r.top + p(space::SMALL), right: r.right - p(space::COMPACT), bottom: r.bottom - p(space::SMALL) }
        };
        glass::with_canvas(mem, |g| {
            if searching {
                glass::edit_surface(g, sp, t, a.dpi, GetDlgCtrlID(GetFocus()) == NAV_SEARCH);
            } else {
                let base = if t.light { t.group() } else { t.field() };
                glass::fill_rounded_on(g, sp, mix(base, t.fg, 0.03 * hot(Nav::Search)), 1.0, rd(diameter::CONTROL));
            }
            glass::fill_rounded_on(g, RECT { left: 0, top: foot, right: p(SIDE), bottom: foot + 1 }, t.fg, 0.13, 0);
            glass::fill_rounded_on(g, us, t.fg, 0.07 * hot(Nav::User), rd(diameter::CONTROL));
        });
        header::labels(ink, lg, a.dpi, t);
        ink.icon(glyph_size::ACTION, "\u{E721}", icon_slot(sp, a.dpi), t.dim, DT_CENTER);
        if !searching {
            ink.body(type_scale::COMPACT, search_placeholder_for(lang!()), search_placeholder_rect(a.dpi), t.dim, DT_LEFT);
            ink.body(type_scale::CAPTION, "Ctrl+K", search_hint_rect(a.dpi), t.dim, DT_RIGHT);
        }
        let user = winrust_common::account::display_name();
        let face = header::avatar(us, a.dpi);
        glass::with_canvas(mem, |g| glass::fill_rounded_on(g, face, mix(t.bg, t.fg, 0.17), 1.0, rd(22)));
        ink.bold(type_scale::CAPTION, &user.chars().next().map_or(String::new(), |c| c.to_uppercase().to_string()), face, t.fg, DT_CENTER);
        ink.body(type_scale::COMPACT, user, RECT { left: icon_slot(us, a.dpi).right, right: us.right - p(10), ..us }, t.fg, DT_LEFT);

        // the list, cut at its top and at the user's strip
        let whole = std::mem::replace(&mut ink.clip, RECT { left: 0, top: p(NAV_TOP - space::TIGHT), right: p(SIDE), bottom: foot - p(tokens::nav::FOOTER_GAP) });
        let saved = SaveDC(mem);
        IntersectClipRect(mem, 0, p(NAV_TOP - space::TIGHT), p(SIDE), foot - p(tokens::nav::FOOTER_GAP));
        glass::with_canvas(mem, |g| {
            for (i, entry) in list.iter().enumerate().filter(|(i, _)| shown(&row(*i))) {
                if !entry.is_item() { continue; }
                if current(entry) {
                    let r = row(i);
                    if t.contrast { glass::fill_rounded_on(g, r, t.accent, 1.0, rd(diameter::CONTROL)); }
                    else { glass::fill_rounded_on(g, r, t.nav_tint(), surface::NAV_SELECTION, rd(diameter::CONTROL)); }
                } else {
                    glass::fill_rounded_on(g, row(i), t.nav_tint(), 0.07 * hot(Nav::Item(i)), rd(diameter::CONTROL));
                }
            }
            scroll::paint(g, a, t, track);
        });
        for (i, entry) in list.iter().enumerate().filter(|(i, _)| shown(&row(*i))) {
            let r = row(i);
            match entry {
                Entry::Group(g) => {
                    let top = r.top + if i == 0 { p(2) } else { p(GROUP_GAP + 2) };
                    if i + 1 >= list.len() || !shown(&row(i + 1)) { continue; }
                    ink.bold(type_scale::CAPTION, g.title(), RECT { left: r.left + p(space::COMPACT), top, right: r.right - p(space::COMPACT), bottom: r.bottom }, t.dim, DT_LEFT);
                }
                Entry::Overview | Entry::Item(_) => {
                    let (glyph, title) = if let Entry::Item(e) = entry {
                        (ICONS[e.page].0, line_text(e, &list, &a.pages))
                    } else { ("\u{E80F}", overview::title().to_string()) };
                    let on = current(entry);
                    ink.icon(glyph_size::NAV, glyph, icon_slot(r, a.dpi), if on && t.contrast { t.on_accent } else if on { t.accent } else { t.dim }, DT_CENTER);
                    let room = badges.iter().find(|b| b.0 == i).map_or(0, |b| b.2 + p(space::SMALL));
                    ink.body(type_scale::COMPACT, &title, RECT { left: icon_slot(r, a.dpi).right, right: r.right - p(space::COMPACT) - room, ..r }, if on && t.contrast { t.on_accent } else if on || t.square { t.fg } else { mix(t.dim, t.fg, 0.8) }, DT_LEFT);
                }
            }
        }
        for (i, b, w) in &badges {
            let r = pill(*i, *w);
            match b {
                overview::Badge::Good(s) => ink.body(type_scale::CAPTION, s, r, t.online.unwrap_or_else(|| good(t)), DT_CENTER),
                overview::Badge::Plain(s) => ink.body(type_scale::CAPTION, s, r, mix(t.dim, t.fg, 0.5), DT_CENTER),
                overview::Badge::Ok => ink.icon(glyph_size::ACTION, "\u{E73E}", r, good(t), DT_CENTER),
                overview::Badge::External => ink.icon(glyph_size::ACTION, tokens::nav::EXTERNAL, r, t.dim, DT_CENTER),
                overview::Badge::Warn => ink.icon(glyph_size::ACTION, "\u{E7BA}", r, t.warn, DT_CENTER),
            }
        }
        if list.is_empty() {
            ink.body(type_scale::COMPACT, tr!("rust_settings.nothing_found"), RECT { left: p(24), top: p(NAV_TOP), right: p(SIDE - space::PANEL), bottom: p(NAV_TOP + NAV_H) }, t.dim, DT_LEFT);
        }
        ink.clip = whole;
        RestoreDC(mem, saved);
    }
}

/// The green of "all is well" as text: darker on a light background.
pub(super) fn good(t: &Theme) -> u32 {
    t.good
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages() -> Vec<Page> {
        let info = |s: &str| Row::Info(s.into(), String::new());
        let mut v: Vec<Page> = (0..PAGE_KEYS.len()).map(|i| Page { title: format!("Page {i}"), rows: vec![] }).collect();
        v[0] = Page { title: "Экран".into(), rows: vec![Row::Header("Цвет".into()), info("Ночной свет"), info("Ночной свет")] };
        v[1] = Page { title: "Звук".into(), rows: (0..9).map(|i| info(&format!("Громкость {i}"))).collect() };
        v[APPS_PAGE].rows = vec![info("Ночной браузер")];
        v
    }

    #[test]
    fn an_empty_search_groups_every_page_and_search_results_have_no_groups() {
        let mut p = pages();
        for i in 0..PAGE_KEYS.len() {
            assert!(page_group(i).is_some(), "page {i} missing sidebar group");
        }
        let all = entries_with(&p, "  ", |_| true);
        assert_eq!(all.iter().filter(|e| e.is_item()).count(), p.len() + 1);
        assert_eq!(all.iter().filter(|e| !e.is_item()).count(), 5);
        assert!(matches!(all[0], Entry::Group(groups::Group::System)));
        let no_bar = entries_with(&p, "  ", |i| page_visible_with(i, false));
        assert_eq!(no_bar.iter().filter(|e| e.is_item()).count(), p.len());
        assert_eq!(no_bar.iter().filter(|e| !e.is_item()).count(), 5);
        p[1].rows = ["Вывод", "Ввод"].iter().flat_map(|h| [Row::Header((*h).into()), Row::Info("Громкость".into(), String::new())]).collect();
        let list = entries_with(&p, "громк", |i| i != TOPBAR_PAGE);
        assert!(list.iter().all(Entry::is_item), "search results must not contain group lines");
        let texts: Vec<_> = list.iter().filter_map(|e| match e { Entry::Item(h) => Some(line_text(h, &list, &p)), _ => None }).collect();
        assert_eq!(texts, ["Громкость · Вывод", "Громкость · Ввод"]);
        let one = entries_with(&p, "цвет", |_| true);
        assert!(one.iter().all(Entry::is_item));
        let Entry::Item(first) = &one[0] else { panic!("expected item") };
        assert_eq!(line_text(first, &one, &p), "Цвет");
    }

    #[test]
    fn equal_taskbar_results_show_the_card_when_the_section_is_not_enough() {
        let p = pages();
        let item = |card: &str, section: &str| Entry::Item(find::Hit {
            page: TOPBAR_PAGE, card: card.into(), section: section.into(), name: "Цвет".into(),
        });
        let list = [item("Панель", "Стиль"), item("Часы", "Стиль"), item("Кнопки", "")];
        let Entry::Item(first) = &list[0] else { unreachable!() };
        let Entry::Item(last) = &list[2] else { unreachable!() };
        assert_eq!(line_text(first, &list, &p), "Цвет · Панель · Стиль");
        assert_eq!(line_text(last, &list, &p), "Цвет · Кнопки");
    }

    #[test]
    fn opening_a_lower_page_reveals_it_at_minimum_height() {
        for dpi in [96, 120, 144, 192] {
            let mut a = App { pages: pages(), page: ABOUT_PAGE, dpi, ..App::default() };
            reveal(&mut a, 440 * dpi / 96);
            assert_eq!(a.nav_scroll, max_scroll(&entries(&a.pages, ""), 440));
            a.page = 0;
            reveal(&mut a, 440 * dpi / 96);
            assert_eq!(a.nav_scroll, 0);
        }
    }

    #[test]
    fn a_picked_line_is_scrolled_into_view_and_keys_skip_group_captions() {
        let flat: Vec<Entry> = (0..20).map(|page| Entry::Item(find::Hit { page: page % PAGE_KEYS.len(), card: String::new(), section: String::new(), name: String::new() })).collect();
        assert_eq!((scroll_to(&flat, 2, 0, 700), scroll_to(&flat, 1, 500, 700)), (0, NAV_STEP));
        assert_eq!(scroll_to(&flat, 19, 0, 500), max_scroll(&flat, 500));

        let grouped = entries_with(&pages(), "", |_| true);
        assert_eq!(first_item(&grouped), Some(1));
        assert_eq!(step_item(&grouped, None, false), Some(1));
        assert_eq!(step_item(&grouped, Some(1), true), Some(1));
        assert_eq!(grouped[1], Entry::Overview);
        assert!(matches!(grouped[8], Entry::Group(groups::Group::AppsUpdates)));
        assert_eq!(step_item(&grouped, Some(6), false), Some(7));
        assert!(matches!(&grouped[7], Entry::Item(h) if h.page == ACCESS_PAGE));
        assert_eq!(step_item(&grouped, Some(9), true), Some(7));
        assert_eq!(scroll_to(&grouped, 1, 200, 500), 0);
        assert_eq!(scroll_to(&grouped, grouped.len() - 1, 0, 440), max_scroll(&grouped, 440));
    }

    #[test]
    fn page_and_search_rows_have_the_full_item_height_and_a_non_clickable_gap() {
        for dpi in [96, 106, 120, 137, 144, 168, 192] {
            let p = |v: i32| v * dpi / 96;
            assert_eq!((NAV_H, tokens::nav::ITEM_GAP, NAV_STEP), (32, 4, 36));
            for query in ["", "громк"] {
                let a = App { pages: pages(), nav_query: query.into(), dpi, ..App::default() };
                let list = entries(&a.pages, query);
                let tops = entry_tops(&list);
                let ch = p(NAV_TOP + total_height(&list) + FOOT + tokens::nav::FOOTER_GAP + 1);
                let hit = |y| at(&a, p(SIDE / 2), y, ch);
                assert!(list.len() > 2);
                for (i, _) in list.iter().enumerate().filter(|(_, e)| e.is_item()) {
                    let top = NAV_TOP + tops[i];
                    let bottom = p(top + tokens::nav::ITEM_H);
                    assert_eq!(hit(p(top)), Some(Nav::Item(i)));
                    assert_eq!(hit(bottom - 1), Some(Nav::Item(i)));
                    if i + 1 < list.len() {
                        assert_eq!(tops[i + 1] - tops[i], tokens::nav::ITEM_H + tokens::nav::ITEM_GAP);
                        let next = p(NAV_TOP + tops[i + 1]);
                        assert_eq!((hit(bottom), hit(next - 1)), (None, None));
                    } else {
                        assert_eq!(tops[i] + tokens::nav::ITEM_H, total_height(&list));
                    }
                }
            }
        }
    }

    #[test]
    fn keyboard_reveal_keeps_the_full_row_clickable_after_fractional_scaling() {
        for dpi in [96, 106, 120, 137, 144, 168, 192] {
            let ch = 440 * dpi / 96;
            let mut a = App { pages: pages(), dpi, ..App::default() };
            let list = entries(&a.pages, "");
            let tops = entry_tops(&list);
            let mut picked = None;
            for up in [false, true] {
                for _ in 0..list.len() {
                    picked = step_item(&list, picked, up);
                    let i = picked.unwrap();
                    a.nav_scroll = scroll_to(&list, i, a.nav_scroll, ch * 96 / dpi);
                    let r = entry_rect(&list, &tops, i, a.nav_scroll, dpi);
                    assert!(r.top >= NAV_TOP * dpi / 96);
                    assert!(r.bottom <= ch - (FOOT + tokens::nav::FOOTER_GAP) * dpi / 96);
                    for y in [r.top, r.bottom - 1] {
                        assert_eq!(at(&a, r.left, y, ch), Some(Nav::Item(i)));
                    }
                }
            }
        }
    }

    #[test]
    fn overview_is_a_searchable_destination() {
        let hits = entries_with(&pages(), overview::title(), |_| true);
        assert_eq!(hits.first(), Some(&Entry::Overview));
    }

    #[test]
    fn the_sidebar_is_hit_where_it_is_drawn_at_every_scale() {
        for dpi in [96, 120, 144, 192] {
            let p = |v: i32| v * dpi / 96;
            let a = App { pages: pages(), dpi, ..App::default() };
            let list = entries(&a.pages, &a.nav_query);
            let tops = entry_tops(&list);
            let tall = NAV_TOP + total_height(&list) + 6 + FOOT;
            let ch = p(tall);
            let hit = |y: i32| at(&a, p(SIDE / 2), y, ch);
            assert_eq!(at(&a, p(SIDE - 38), p(44), ch), None);
            assert!(header(dpi).bottom < search_pill(dpi).top);
            assert_eq!((hit(p(40)), hit(p(70)), hit(ch - p(24))), (None, Some(Nav::Search), Some(Nav::User)));
            for (i, entry) in list.iter().enumerate() {
                let mid = p(NAV_TOP + (tops[i] + tops[i + 1]) / 2);
                let expected = entry.is_item().then_some(Nav::Item(i));
                assert_eq!(hit(mid), expected, "entry {i} at dpi={dpi}");
            }
            assert_eq!(at(&a, p(SIDE), p(NAV_TOP + 5), ch), None);
            assert_eq!(max_scroll(&list, tall), 0);
            let top = p(NAV_TOP + tops[list.len() - 1]);
            for visible in [4, 14, 20] {
                let height = top + p(FOOT + tokens::nav::FOOTER_GAP + visible);
                assert_eq!(at(&a, p(32), top + p(2), height), None);
            }
            // a short window: the last line comes into view at the end of the scroll
            let a = App { nav_scroll: max_scroll(&list, 440), ..a };
            assert!(a.nav_scroll > 0);
            assert_eq!(at(&a, p(SIDE / 2), p(440 - FOOT - 10), p(440)), Some(Nav::Item(list.len() - 1)));
        }
    }

    #[test]
    fn sidebar_track_matches_the_thumb_and_pages_only_when_scrollable() {
        for dpi in [96, 120, 144, 168, 192] {
            let p = |v: i32| v * dpi / 96;
            let ch = p(440);
            let mut a = App { pages: pages(), dpi, scroll: 27, ..App::default() };
            let bar = scroll::bar(&entries(&a.pages, ""), ch, dpi);
            let (top, bottom) = bar.thumb(0).unwrap();
            let thumb = chrome::scroll_indicator(p(SIDE), top, bottom, dpi);
            assert_eq!(at(&a, thumb.left - 1, top, ch), Some(Nav::Track));
            assert_eq!(at(&a, thumb.right - 1, bottom - 1, ch), Some(Nav::Track));
            assert_eq!(at(&a, thumb.left, top - 1, ch), None);
            assert_eq!(at(&a, thumb.left, top + bar.len, ch), None);
            assert!(!press_track(&mut a, ch, bottom));
            assert_eq!(a.nav_scroll, bar.page.min(bar.max));
            assert!(a.nav_thumb.is_none());
            assert!(!press_track(&mut a, ch, top));
            assert_eq!((a.nav_scroll, a.scroll), (0, 27));
            a.nav_query = "браузер".into();
            assert_eq!(at(&a, thumb.left, top, ch), None);
        }
    }

    #[test]
    fn sidebar_drag_keeps_the_grab_offset_and_ends_on_release_or_capture_loss() {
        unsafe {
            let hwnd = CreateWindowExW(0, windows_sys::core::w!("STATIC"), null(), WS_POPUP,
                0, 0, 800, 440, null_mut(), null_mut(), null_mut(), null());
            assert!(!hwnd.is_null());
            let a = App { pages: pages(), dpi: 96, scroll: 27, ..App::default() };
            let bar = scroll::bar(&entries(&a.pages, ""), 440, 96);
            let (top, bottom) = bar.thumb(0).unwrap();
            let grab = (bottom - top) / 2;
            let pos = |x: i32, y: i32| (x as LPARAM) | ((y as LPARAM) << 16);
            let start = pos(SIDE - scrollbar::INSET - 1, top + grab);
            let old = APP.replace(a);
            on_lbuttondown(hwnd, start);
            assert_eq!(GetCapture(), hwnd);
            assert_eq!(APP.with_borrow(|a| a.nav_thumb), Some(grab));
            on_mousemove(hwnd, pos(SIDE + 80, top + grab + 40));
            assert_eq!(APP.with_borrow(|a| a.nav_scroll), bar.drag(grab, top + grab + 40));
            on_mousemove(hwnd, pos(10, 600));
            assert_eq!(APP.with_borrow(|a| (a.nav_scroll, a.scroll)), (bar.max, 27));
            on_mousemove(hwnd, pos(10, -20));
            on_lbuttonup(hwnd);
            assert_eq!(APP.with_borrow(|a| (a.nav_scroll, a.nav_thumb)), (0, None));
            assert_ne!(GetCapture(), hwnd);
            on_lbuttondown(hwnd, start);
            ReleaseCapture();
            on_capture_lost(hwnd);
            assert!(APP.with_borrow(|a| a.nav_thumb.is_none()));
            APP.replace(old);
            DestroyWindow(hwnd);
        }
    }

    #[test]
    fn sidebar_search_placeholder_fits_all_locales_without_clipping_across_dpi() {
        use winrust_common::Lang::*;
        let langs = [En, Ru, Ja, Pt, Zh, Cs, Es, De, Fr, Tr, ZhTw, Ko, Uk];
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            for dpi in [96, 120, 144, 192] {
                let pr = search_placeholder_rect(dpi);
                let hr = search_hint_rect(dpi);
                assert_eq!(pr.left, header(dpi).left + tokens::nav::ICON_SLOT * dpi / 96);
                assert_eq!(pr.left, field(dpi).left);
                assert!(pr.right <= hr.left, "placeholder overlaps Ctrl+K at dpi={dpi}");
                let body_px = (type_scale::COMPACT.px() * dpi as f32 / 96.0).round() as i32;
                let hint_px = (type_scale::CAPTION.px() * dpi as f32 / 96.0).round() as i32;
                let body_font = CreateFontW(-body_px, 0, 0, 0, type_scale::REGULAR, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr()) as isize;
                let hint_font = CreateFontW(-hint_px, 0, 0, 0, type_scale::REGULAR, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr()) as isize;
                let hint_w = text_width(dc, hint_font, "Ctrl+K");
                assert!(hint_w <= hr.right - hr.left, "Ctrl+K clipped at dpi={dpi}: {hint_w} > {}", hr.right - hr.left);
                for l in langs {
                    let s = search_placeholder_for(l);
                    let w = text_width(dc, body_font, s);
                    let avail = pr.right - pr.left;
                    assert!(w <= avail, "{l:?} ({s:?}) clipped at dpi={dpi}: {w}px > {avail}px");
                }
                DeleteObject(body_font as _);
                DeleteObject(hint_font as _);
            }
            DeleteDC(dc);
        }
    }

    #[test]
    fn auto_focus_search_guard_covers_full_mini_apps_and_page_navigation() {
        // Full mode overview and direct page navigation auto-focus sidebar search.
        assert!(should_auto_focus_search(false, None, false, false));
        assert!(should_auto_focus_search(false, Some(0), false, false));
        assert!(should_auto_focus_search(false, Some(NET_PAGE), false, false));
        assert!(should_auto_focus_search(false, Some(APPS_PAGE), false, false));
        // Mini mode never auto-focuses sidebar search.
        assert!(!should_auto_focus_search(true, None, false, false));
        assert!(!should_auto_focus_search(true, Some(0), false, false));
        // Apps with an explicit app_query keeps focus on APP_SEARCH.
        assert!(!should_auto_focus_search(false, Some(APPS_PAGE), true, false));
        // Active prompts, pickers, or modal states skip auto-focus.
        assert!(!should_auto_focus_search(false, None, false, true));
        assert!(!should_auto_focus_search(false, Some(BT_PAGE), false, true));
    }
}
