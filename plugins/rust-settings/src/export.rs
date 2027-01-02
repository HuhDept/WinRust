//! The settings by name for the searches outside this window (`common::settings::index`). Only names the program itself gives:
//! no networks, devices, programs, files or values.

use super::*;
use winrust_common::settings::index::{self, Entry};

/// Whether the row is a setting whose name is the same on every computer.
fn is_setting(row: &Row) -> bool {
    match row {
        Row::Hint(inner, _) | Row::Reveal(_, _, inner) => is_setting(inner), // a hidden one has no label
        Row::Cycle(_, _, op) => !matches!(op, Op::AppOut(_)),
        Row::Slider(_, dial, _) => !matches!(dial, Dial::Sound(audio::Src::App(_))),
        Row::Toggle { .. } | Row::Switch(..) | Row::PowerOrder => true,
        Row::Item(_, _, cmd) => match cmd {
            Cmd::BarAction(id) => *id < 10, // from 10 on: the user's own looks
            Cmd::CleanTemp | Cmd::EmptyBin | Cmd::Wallpaper | Cmd::LockWallpaper | Cmd::LockFromDesktop | Cmd::AddVideo | Cmd::ResetColors
            | Cmd::UiFont | Cmd::ResetUiFont | Cmd::ThemesPage | Cmd::OpenShortcuts(_) | Cmd::ControlApplet(_) | Cmd::NativeSettings(_) => true,
            _ => false,
        },
        _ => false,
    }
}

/// The settings among `rows`, each with the header above it.
fn settings_of(page: usize, title: &str, card: &str, rows: &[Row], out: &mut Vec<Entry>) {
    let mut section = "";
    for row in rows {
        if let Row::Header(h) = row {
            section = h;
        } else if let Some(name) = find::label(row).filter(|_| is_setting(row)) {
            out.push(Entry { page: PAGE_KEYS[page][0].into(), title: title.into(), card: card.into(), section: section.into(), name: name.into() });
        }
    }
}

fn entries<'a>(pages: impl IntoIterator<Item = &'a Page>, visible: impl Fn(usize) -> bool) -> Vec<Entry> {
    let mut out = vec![];
    for (i, pg) in pages.into_iter().enumerate().filter(|(i, _)| visible(*i)) {
        match i {
            SECURITY_PAGE => cards(i, &pg.title, security::view_titles(), &mut out),
            TOPBAR_PAGE => topbar_opts::with_index(|all| {
                cards(i, &pg.title, all.iter().map(|c| c.0.clone()).collect(), &mut out);
                for (card, rows) in all {
                    settings_of(i, &pg.title, card, rows, &mut out);
                }
            }),
            // their rows are programs, file types and updates
            APPS_PAGE | DEFAULT_APPS_PAGE | WU_PAGE | WINRUST_UPDATE_PAGE | ABOUT_PAGE => {}
            _ => settings_of(i, &pg.title, "", &pg.rows, &mut out),
        }
    }
    out
}

/// The cards of a page, each found by its title.
fn cards(page: usize, title: &str, names: Vec<String>, out: &mut Vec<Entry>) {
    out.extend(names.into_iter().map(|name| Entry { page: PAGE_KEYS[page][0].into(), title: title.into(), name, ..Entry::default() }));
}

/// The pages with rows that threads read: these reach only the page on screen, so the list reads the pages again.
const LATE: [usize; 4] = [0, 2, NET_PAGE, BT_PAGE];

/// Writes the list in two seconds, once every page has its rows: a monitor, the radios and the hotspot answer later than that.
/// What only their own page asks for is asked for here.
pub(super) unsafe fn soon(hwnd: HWND) {
    if bright::level().is_none() { bright::refresh(ping_page); }
    if power_cache::power_snapshot().is_none() { power_cache::refresh_power(ping_page); }
    if hotspot::state().on.is_none() { hotspot::refresh(ping_page); }
    if bt::state().bt.is_none() { bt::refresh(ping_page); }
    unsafe { SetTimer(hwnd, LIST_TIMER, 2000, None) };
}

pub(super) fn save() {
    topbar_opts::refresh_index(); // read again: the language may be another one
    let (now, lang) = (pages_for(|i| LATE.contains(&i)), lang!());
    let Some(list) = APP.with_borrow(|a| list(&a.pages, &now, page_visible)) else { return };
    std::thread::spawn(move || _ = index::save(lang, &list)); // the disk may be slow
}

/// The settings of `pages`, those of the late ones as they are `now`. None: the titles differ, so the language is another one
/// since `pages` were read (switched by another program, or lang.txt could not be written) and the list would mix the two.
fn list(pages: &[Page], now: &[Page], visible: impl Fn(usize) -> bool) -> Option<Vec<Entry>> {
    if !pages.iter().map(|p| &p.title).eq(now.iter().map(|p| &p.title)) { return None; }
    Some(entries(pages.iter().zip(now).enumerate().map(|(i, (old, new))| if LATE.contains(&i) { new } else { old }), visible))
}

/// The setting another program asks for with its line of the list.
pub(super) fn wanted(line: &str) -> Option<find::Hit> {
    let e = Entry::parse(line)?;
    let page = PAGE_KEYS.iter().position(|k| k[0] == e.page).filter(|&p| page_visible(p))?;
    Some(find::Hit { page, card: e.card, section: e.section, name: e.name })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text() -> String { String::new() }

    #[test]
    fn only_names_of_the_program_itself_are_listed() {
        let item = |cmd| Row::Item("x".into(), String::new(), cmd);
        for private in [
            Row::Info("x".into(), "y".into()), Row::Header("x".into()), Row::Cycle("x".into(), text, Op::AppOut(4)),
            Row::Slider("x".into(), Dial::Sound(audio::Src::App(4)), None), item(Cmd::BtDevice("x".into())), item(Cmd::BarAction(10)),
            item(Cmd::Uninstall("x".into(), None)), item(Cmd::RemoveVideo("x".into())), item(Cmd::RemoveExclusion("x".into())),
        ] {
            assert!(!is_setting(&private));
            assert!(!is_setting(&Row::Hint(Box::new(private), "hint".into())));
        }
        assert!(is_setting(&Row::Slider("x".into(), Dial::Night, None)) && is_setting(&item(Cmd::BarAction(6))));
        assert!(is_setting(&Row::Hint(Box::new(Row::Cycle("x".into(), text, Op::Hz)), "hint".into())));
    }

    #[test]
    fn a_shortcut_search_result_keeps_its_editor_target() {
        let tool = winrust_common::shortcuts::TOOLS[0];
        let rows = [
            Row::Header(tool.name().into()),
            Row::Item("Action".into(), String::new(), Cmd::OpenShortcuts(Some(tool.id()))),
        ];
        let mut list = Vec::new();
        settings_of(SHORTCUTS_PAGE, "Shortcuts", "", &rows, &mut list);
        let hit = wanted(&list[0].line()).unwrap();
        assert_eq!(hit.page, SHORTCUTS_PAGE);
        assert_eq!(shortcut_link::target(&hit.section, &hit.name), Some(tool.id()));
    }

    #[test]
    fn a_listed_setting_opens_its_own_row() {
        let pages = rows::pages_for(|i| matches!(i, WALL_PAGE | PERSONAL_PAGE | SHORTCUTS_PAGE));
        let list = entries(&pages, |i| i != TOPBAR_PAGE && i != SECURITY_PAGE);
        assert!(list.len() > 10, "{}", list.len());
        for e in list {
            let hit = wanted(&e.line()).unwrap();
            assert!(find::place(&pages[hit.page].rows, &hit.section, &hit.name).is_some(), "{e:?}");
        }
    }

    #[test]
    fn the_taskbar_cards_and_their_settings_are_listed_only_with_the_taskbar() {
        let pages = rows::pages_for(|_| false);
        let list = entries(&pages, |i| i == TOPBAR_PAGE);
        assert!(list.iter().filter(|e| e.card.is_empty()).count() == topbar_opts::card_count());
        assert!(list.iter().any(|e| !e.card.is_empty()));
        assert!(entries(&pages, |_| false).is_empty());
    }

    #[test]
    fn the_list_takes_late_rows_as_they_are_now_and_never_mixes_two_languages() {
        let page = |title: &str, name: &str| Page { title: title.into(), rows: vec![Row::Cycle(name.into(), text, Op::Hz)] };
        let pages = [page("Display", "old"), page("Sound", "Volume")];
        let names = |now: &[Page]| list(&pages, now, |_| true).map(|l| l.into_iter().map(|e| e.name).collect::<Vec<_>>());
        assert_eq!(names(&[page("Display", "Brightness"), page("Sound", "")]), Some(vec!["Brightness".to_string(), "Volume".to_string()]));
        assert_eq!(names(&[page("Affichage", "Luminosité"), page("Son", "")]), None);
    }

    #[test]
    fn a_line_of_no_page_is_refused() {
        assert!(wanted("nowhere\tt\t\t\tname").is_none() && wanted("display").is_none() && wanted("").is_none());
        assert_eq!(wanted("display\tt\t\tColour\tNight light"), Some(find::Hit { page: 0, card: String::new(), section: "Colour".into(), name: "Night light".into() }));
    }
}
