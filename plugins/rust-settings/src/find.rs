//! rust-settings: what the sidebar's search finds. It looks through the rows every page already has in memory (built when the
//! window starts and read again when their page opens; those of the taskbar's cards when a search begins), so typing reads nothing
//! from the system. The programs on the Apps page have that page's own field; the rows of the Security sub-pages are read only there, so the search knows those by their titles.

use super::*;
use winrust_common::settings::index::{fold, rank};

/// What a row is called; None for the pictures (they are found by the header above them).
pub(super) fn label(row: &Row) -> Option<&str> {
    match row {
        Row::Toggle { label, .. } | Row::Info(label, _) | Row::Drive { label, .. } | Row::Progress(label, _) | Row::Cycle(label, ..) | Row::Slider(label, ..) | Row::Item(label, ..) | Row::Switch(label, ..) | Row::State(label, ..) | Row::Header(label) => Some(label),
        Row::Adapter(ad, _) => Some(&ad.name),
        Row::Wifi(n, _) => Some(&n.ssid),
        Row::Menu(e) => Some(&e.name),
        Row::CtxMenuItem(_, _, _, label, _) => Some(label),
        Row::CtxMenuMore => None,
        Row::MenuGroup(g, ..) => Some(g.title()),
        Row::MenuGap => None,
        Row::Optional(_, title, _) => Some(title),
        Row::Hint(inner, _) => label(inner),
        Row::Reveal(_, shown, inner) => shown.then(|| label(inner)).flatten(),
        Row::PowerOrder => Some(topbar_opts::position_ui::power_order_title()),
        Row::Detail(_) | Row::Arrange(_) | Row::Styles(_) | Row::Walls(..) | Row::Swatches(_) | Row::Preview(_) | Row::BarPreview(..) | Row::BarPosition(_) | Row::BarMenuItem(..) => None,
    }
}

/// Ranks a row by its label (1 or 2) or, failing that, by its hint text (3).
fn row_rank(words: &[&str], row: &Row, name: &str, section: &str, page: &str) -> Option<u8> {
    let hint = match row {
        Row::Hint(_, text) => text.as_str(),
        Row::Menu(e) => {
            if rank(words, &e.registered, section, page).is_some() { return Some(1); }
            &e.subtitle
        }
        _ => "",
    };
    rank(words, name, section, page).or_else(|| {
        if hint.is_empty() {
            return None;
        }
        let ctx = if section.is_empty() { name.to_string() } else { format!("{name} {section}") };
        rank(words, hint, &ctx, page).map(|_| 3)
    })
}

/// A line the search found: the row `name` under the header `section` of a page (and Topbar `card` when on `TOPBAR_PAGE`).
/// Both `section` and `name` are empty for the page itself; on Security/Topbar, `card` is empty for a sub-page or card title.
#[derive(Debug, PartialEq)]
pub(super) struct Hit {
    pub page: usize,
    pub card: String,
    pub section: String,
    pub name: String,
}

/// What answers `query`: matching visible pages first, then settings, the closest ones on top.
pub(super) fn hits_with(pages: &[Page], query: &str, visible: impl Fn(usize) -> bool) -> Vec<Hit> {
    let query = fold(query.trim());
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut hits: Vec<(u8, Hit)> = vec![];
    for (page, pg) in pages.iter().enumerate().filter(|(i, _)| !words.is_empty() && visible(*i)) {
        if rank(&words, &pg.title, "", "").is_some() || PAGE_KEYS[page].iter().any(|k| k.starts_with(&query)) {
            hits.push((0, Hit { page, card: String::new(), section: String::new(), name: String::new() }));
        }
        if page == SECURITY_PAGE {
            let views = security::view_titles().into_iter().filter_map(|name| Some((rank(&words, &name, "", &pg.title)?, name)));
            hits.extend(views.map(|(n, name)| (n, Hit { page, card: String::new(), section: String::new(), name })));
        }
        if page == TOPBAR_PAGE {
            // The options of a card come from memory: they were read when the search began.
            topbar_opts::with_index(|cards| for (card, rows) in cards {
                if let Some(n) = rank(&words, card, "", &pg.title) {
                    hits.push((n, Hit { page, card: String::new(), section: String::new(), name: card.clone() }));
                }
                let mut sub = "";
                for row in rows {
                    let Some(name) = label(row) else { continue };
                    if matches!(row, Row::Header(_)) {
                        sub = "";
                    }
                    let ctx = if sub.is_empty() { card.clone() } else { format!("{card} {sub}") };
                    if let Some(n) = row_rank(&words, row, name, &ctx, &pg.title) {
                        hits.push((n, Hit { page, card: card.clone(), section: sub.into(), name: name.into() }));
                    }
                    if let Row::Header(h) = row {
                        sub = h;
                    }
                }
            });
        }
        if matches!(page, SECURITY_PAGE | TOPBAR_PAGE | APPS_PAGE) {
            continue;
        }
        let mut section = "";
        for row in pg.rows.iter().flat_map(|row| {
            let hidden = match row { Row::MenuGroup(_, _, children) => children.as_slice(), _ => &[] };
            std::iter::once(row).chain(hidden)
        }) {
            let Some(l) = label(row) else { continue };
            if matches!(row, Row::Header(_) | Row::MenuGroup(..)) {
                section = "";
            }
            if let Some(n) = row_rank(&words, row, l, section, &pg.title) {
                hits.push((n, Hit { page, card: String::new(), section: section.into(), name: l.into() }));
            }
            match row {
                Row::Header(h) => section = h,
                Row::MenuGroup(group, ..) => section = group.title(),
                _ => {}
            }
        }
    }
    hits.sort_by_key(|h| h.0); // stable: the order of the pages stays
    hits.into_iter().map(|h| h.1).collect()
}

/// Where the row `name` under the header `section` is; a header whose text changed meanwhile (a count in it) does not hide the row.
pub(super) fn place(rows: &[Row], section: &str, name: &str) -> Option<usize> {
    let (mut at, mut other) = ("", None);
    for (i, row) in rows.iter().enumerate() {
        if label(row) == Some(name) {
            if at == section {
                return Some(i);
            }
            other = other.or(Some(i));
        }
        match row {
            Row::Header(h) => at = h,
            Row::MenuGroup(group, ..) => at = group.title(),
            _ => {}
        }
    }
    other
}

thread_local! { static FOLLOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) } } // until the user does something, see `follow`

/// Scrolls to the row a result opened. Again after every read of the page: what a thread reads (networks, brightness) comes
/// after the page is open, with the row itself or above it.
pub(super) fn follow(a: &mut App) {
    if !FOLLOW.get() || a.home { return; }
    let (Some((section, name)), Some(p)) = (&a.found, a.pages.get(a.page)) else { return };
    if let Some(i) = place(&p.rows, section, name) {
        a.scroll = row_top(&p.rows, i.saturating_sub(1)); // the row above it, often its header, shows too
    }
}

/// The user scrolls, clicks or types: the page stays where it is from now on.
pub(super) fn let_go() { FOLLOW.set(false); }

/// Opens the page of a result with its row in view and marked.
pub(super) unsafe fn open(hwnd: HWND, hit: Hit) {
    let Hit { page, card, section, name } = hit;
    unsafe {
        if page == SHORTCUTS_PAGE {
            return shortcut_link::open(shortcut_link::target(&section, &name));
        }
        if page == MENU_PAGE { menu::Group::reveal(&section); }
        goto(hwnd, page); // reads the page's rows: the found one may be at another place now
        if page == SECURITY_PAGE {
            security::open_view(&name);
            refresh_page(hwnd);
            return;
        }
        if page == TOPBAR_PAGE {
            topbar_opts::open_view(if card.is_empty() { &name } else { &card });
            refresh_page(hwnd);
            if card.is_empty() { return; }
        }
        APP.with_borrow_mut(|a| {
            a.found = (!name.is_empty()).then_some((section, name));
            FOLLOW.set(true);
            follow(a);
        });
        fx::FX.with_borrow_mut(|f| f.jump());
        clamp_scroll(hwnd, 0);
        InvalidateRect(hwnd, null(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages() -> Vec<Page> {
        let mut v: Vec<Page> = (0..PAGE_KEYS.len()).map(|i| Page { title: format!("Page{i}"), rows: vec![] }).collect();
        let info = |s: &str| Row::Info(s.into(), "value".into());
        v[0].title = "Display".into();
        v[0].rows = vec![Row::Header("Selected display".into()), info("Refresh rate"), Row::Header("Colour".into()), info("Night light")];
        v[1].rows = vec![Row::Header("Output".into()), info("Volume"), Row::Header("Input".into()), info("Volume"), info("Rate")];
        v[APPS_PAGE].rows = vec![info("Night Player")];
        v
    }

    /// The results as (label, section, page).
    fn found(q: &str) -> Vec<(String, String, usize)> {
        hits_with(&pages(), q, |_| true).into_iter().map(|h| (h.name, h.section, h.page)).collect()
    }

    #[test]
    fn enhancements_are_searchable_without_opening_the_card() {
        let v = pages();
        let hits = hits_with(&v, "f1", |_| true);
        assert!(hits.iter().any(|h| h.page == TOPBAR_PAGE && h.card == topbar_opts::enhancements::title()));
        assert!(hits_with(&v, "f1", |i| i != TOPBAR_PAGE).is_empty());
        let sources = hits_with(&v, "Everything", |i| i == TOPBAR_PAGE);
        assert_eq!(sources.len(), 2);
        for hit in sources {
            topbar_opts::open_view(&hit.card);
            assert!(place(&topbar_opts::rows(), &hit.section, &hit.name).is_some());
            topbar_opts::close_view();
        }
    }

    #[test]
    fn the_options_of_every_taskbar_card_are_found_and_open_their_card() {
        let v = pages();
        let cards = topbar_opts::with_index(|cards| cards.iter().map(|(card, rows)| (card.clone(), rows.iter().filter_map(label).map(String::from).collect::<Vec<_>>())).collect::<Vec<_>>());
        assert_eq!(cards.len(), topbar_opts::card_count());
        for (card, names) in cards {
            assert!(!names.is_empty(), "{card}");
            for name in names {
                let hits = hits_with(&v, &name, |i| i == TOPBAR_PAGE);
                let hit = hits.iter().find(|h| h.card == card && h.name == name).unwrap_or_else(|| panic!("{card}: {name}"));
                topbar_opts::open_view(&card);
                assert!(place(&topbar_opts::rows(), &hit.section, &name).is_some(), "{card}: {name}");
            }
        }
        topbar_opts::go_cards();
    }

    #[test]
    fn taskbar_power_controls_are_searchable_with_subsection_context() {
        let v = pages();
        let (power_card, power_section, power_label) = topbar_opts::with_index(|cards| {
            for (card, rows) in cards {
                let mut sub = "";
                for row in rows {
                    match row {
                        Row::Header(h) => sub = h,
                        Row::Hint(inner, _) => {
                            if let Row::Switch(name, _, Op::BarFlag(67)) = inner.as_ref() {
                                return Some((card.clone(), sub.to_string(), name.clone()));
                            }
                        }
                        _ => {}
                    }
                }
            }
            None
        }).expect("Op::BarFlag(67) should live in a Topbar card with a hint");
        assert!(!power_section.is_empty());

        let order_title = topbar_opts::position_ui::power_order_title();
        assert_eq!(label(&Row::PowerOrder), Some(order_title));
        let order_hits = hits_with(&v, order_title, |i| i == TOPBAR_PAGE);
        assert!(order_hits.iter().any(|h| h.card == power_card && h.section == power_section && h.name == order_title));

        if matches!(lang!(), winrust_common::Lang::En | winrust_common::Lang::Ru) {
            let restart_q = if lang!() == winrust_common::Lang::Ru { "перезагрузк" } else { "restart" };
            let hits = hits_with(&v, restart_q, |i| i == TOPBAR_PAGE);
            let bar_hit = hits.iter().find(|h| h.name == power_label).expect("restart query should find taskbar power toggle");
            assert_eq!(bar_hit.card, power_card);
            assert_eq!(bar_hit.section, power_section);
            topbar_opts::open_view(&bar_hit.card);
            assert!(place(&topbar_opts::rows(), &bar_hit.section, &bar_hit.name).is_some());
            topbar_opts::go_cards();

            let power_q = if lang!() == winrust_common::Lang::Ru { "питани" } else { "power" };
            assert!(hits_with(&v, power_q, |i| i == TOPBAR_PAGE).iter().any(|h| h.name == power_label));
        }
    }

    #[test]
    fn hidden_topbar_page_is_omitted_from_search() {
        let v = pages();
        assert!(hits_with(&v, "остров", |i| page_visible_with(i, false)).is_empty());
        assert!(!hits_with(&v, "остров", |i| page_visible_with(i, true)).is_empty());
    }

    fn names(q: &str) -> Vec<String> {
        found(q).into_iter().map(|h| h.0).collect()
    }

    #[test]
    fn a_setting_is_found_with_its_page_and_section_by_any_case() {
        assert_eq!(found(" NIGHT "), [("Night light".to_string(), "Colour".to_string(), 0)]); // no programs
        assert!(found("value").is_empty(), "values are not searched");
        assert!(found("nothing like it").is_empty() && found("  ").is_empty());
    }

    #[test]
    fn pages_come_first_and_the_closest_label_before_a_match_in_the_section() {
        assert_eq!(names("display"), ["", "Selected display"]);
        assert_eq!(found("wifi")[0].2, NET_PAGE); // a page's own words, whatever the language of its title
        assert_eq!(names("rate"), ["Refresh rate", "Rate"]);
        assert_eq!(rank(&["rate", "display"], "Refresh rate", "", "Display"), Some(2));
        assert_eq!(rank(&["colour", "display"], "Refresh rate", "Colour", "Display"), None); // the label has none of the words
    }

    #[test]
    fn accents_do_not_hide_a_setting() {
        assert_eq!(fold("Energía Y ALMACENAMIENTO, tamaño"), "energia y almacenamiento, tamano");
        assert_eq!(fold("Çözünürlük İ"), "cozunurluk i");
        assert_eq!((fold("Йод"), fold("ガ"), fold("e\u{301}")), ("йод".to_string(), "ガ".to_string(), "e".to_string()));
        assert_eq!(rank(&[&fold("energia")], "Plan de energía", "", ""), Some(1));
        assert_eq!(rank(&[&fold("energía")], "Plan de energia", "", ""), Some(1));
    }

    #[test]
    fn equal_labels_are_told_apart_by_their_section() {
        let rows = &pages()[1].rows;
        assert_eq!((place(rows, "Output", "Volume"), place(rows, "Input", "Volume")), (Some(1), Some(3)));
        assert_eq!(place(rows, "Renamed", "Volume"), Some(1));
        assert_eq!((place(rows, "", "Input"), place(rows, "Input", "Gone"), place(rows, "", "")), (Some(2), None, None));
    }

    #[test]
    fn a_row_read_after_its_page_opened_is_followed_until_the_user_does_something() {
        let wanted = ("Output".to_string(), "Volume".to_string());
        let mut a = App { pages: pages(), page: 1, found: Some(wanted), ..App::default() };
        let info = |s: &str| Row::Info(s.into(), String::new());
        let late = std::mem::take(&mut a.pages[1].rows);
        FOLLOW.set(true);
        follow(&mut a);
        assert_eq!(a.scroll, 0, "not read yet");
        a.pages[1].rows = [Row::Header("Networks".into()), info("one")].into_iter().chain(late).collect();
        follow(&mut a);
        assert_eq!(a.scroll, row_top(&a.pages[1].rows, 2), "the header above it shows too");
        a.pages[1].rows.insert(1, info("two"));
        follow(&mut a);
        let moved = 3 * ROW_H + 2 * GROUP_EDGE;
        assert_eq!(a.scroll, moved, "the preceding section includes its outer padding");
        let_go();
        a.pages[1].rows.remove(1);
        follow(&mut a);
        assert_eq!(a.scroll, moved);
    }

    #[test]
    fn wallpaper_fit_row_is_searchable_on_wallpapers_page() {
        let wall = crate::rows::pages_for(|i| i == WALL_PAGE);
        let fit_name = label(&backdrop::fit_row()).unwrap().to_string();
        let hits = hits_with(&wall, &fit_name, |_| true);
        assert!(hits.iter().any(|h| h.page == WALL_PAGE && h.name == fit_name));
        assert!(place(&wall[WALL_PAGE].rows, &hits[0].section, &fit_name).is_some());
    }

    #[test]
    fn hints_are_searchable_on_every_page_and_rank_after_label_matches() {
        let mut v = pages();
        v[0].rows[1] = Row::Hint(Box::new(Row::Info("Refresh rate".into(), "60 Hz".into())), "Higher Hz makes motion smoother".into());
        v[1].rows.push(Row::Info("Smoother audio".into(), "on".into()));
        let hits = hits_with(&v, "smoother", |_| true);
        assert_eq!(hits, [
            Hit { page: 1, card: String::new(), section: "Input".into(), name: "Smoother audio".into() },
            Hit { page: 0, card: String::new(), section: "Selected display".into(), name: "Refresh rate".into() },
        ]);
        let combined = hits_with(&v, "display motion", |_| true);
        assert_eq!(combined, [Hit { page: 0, card: String::new(), section: "Selected display".into(), name: "Refresh rate".into() }]);
        assert_eq!(hits_with(&v, "selected motion", |_| true), combined);
        assert_eq!(place(&v[0].rows, "Selected display", "Refresh rate"), Some(1));
    }

    #[test]
    fn taskbar_language_switcher_is_searchable_and_navigable() {
        let v = pages();
        let (lang_card, lang_section, lang_label) = topbar_opts::with_index(|cards| {
            for (card, rows) in cards {
                let mut sub = "";
                for row in rows {
                    match row {
                        Row::Header(h) => sub = h,
                        Row::Hint(inner, _) => {
                            if let Row::Switch(name, _, Op::BarFlag(22)) = inner.as_ref() {
                                return Some((card.clone(), sub.to_string(), name.clone()));
                            }
                        }
                        _ => {}
                    }
                }
            }
            None
        }).expect("Op::BarFlag(22) should live in a Topbar card with a hint");
        let (expected_card, expected_section) = if lang!() == winrust_common::Lang::Ru {
            ("Кнопки и виджеты", "Системный трей")
        } else {
            ("Buttons & widgets", "System tray")
        };
        assert_eq!(lang_card, expected_card);
        assert_eq!(lang_section, expected_section);

        let queries: &[&str] = if lang!() == winrust_common::Lang::Ru {
            &["язык", "переключатель языка", "язык ввода"]
        } else {
            &["language", "language switcher", "input language"]
        };
        for q in queries {
            let hits = hits_with(&v, q, |i| i == TOPBAR_PAGE);
            let hit = hits.iter().find(|h| h.card == lang_card && h.section == lang_section && h.name == lang_label)
                .unwrap_or_else(|| panic!("query {q:?} should find taskbar language switcher toggle"));
            topbar_opts::open_view(&hit.card);
            assert!(place(&topbar_opts::rows(), &hit.section, &hit.name).is_some(), "place() should navigate for {q:?}");
            topbar_opts::go_cards();
        }

        // Also exercise the English hint wording directly since cfg!(test) fixes lang!() to Russian.
        let mut en_pages = pages();
        en_pages[0].title = "Taskbar".into();
        en_pages[0].rows = vec![
            Row::Header("System tray".into()),
            Row::Hint(
                Box::new(Row::Info("Keyboard layout label (ENG, DEU…)".into(), "on".into())),
                "Show the input language switcher on the taskbar; Win+Space still switches languages when hidden".into(),
            ),
        ];
        for q in ["language", "language switcher", "input language"] {
            let hits = hits_with(&en_pages, q, |i| i == 0);
            let hit = hits.iter().find(|h| h.section == "System tray" && h.name == "Keyboard layout label (ENG, DEU…)")
                .unwrap_or_else(|| panic!("English query {q:?} should match language switcher hint"));
            assert_eq!(place(&en_pages[0].rows, &hit.section, &hit.name), Some(1));
        }
    }
}
