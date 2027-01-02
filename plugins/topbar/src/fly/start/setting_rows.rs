//! Single settings of WinRust Settings among Start's results ("night light"), as the search card shows them: a few, after the
//! apps. The worker of the loose files (pins_io.rs) puts them into the list, and takes them out for the next query.
use super::*;
use winrust_common::settings::index::{self, Entry};

const SETTING: &str = "setting:"; // followed by the setting's `Entry::line`
const MAX: usize = 3;

/// The setting behind an entry's path; None for an app.
pub(in crate::fly) fn line(path: &str) -> Option<&str> {
    path.strip_prefix(SETTING)
}

fn entry(e: &Entry) -> AppEntry {
    AppEntry::new(e.name.clone(), wide(&format!("{SETTING}{}", e.line())), true)
}

/// The settings that answer `q`, as entries of Start's list. Reads a file: for a worker thread.
pub(super) fn found(q: &str) -> Vec<AppEntry> {
    index::answers(index::load(winrust_common::lang!()), q, MAX).iter().map(entry).collect()
}

/// The places in `apps` of the settings that answer `q`. The list still has those of the last query while the worker looks.
pub(super) fn rows(apps: &[AppEntry], q: &str) -> Vec<usize> {
    let listed: Vec<(usize, Entry)> = apps.iter().enumerate().filter_map(|(i, a)| Some((i, Entry::parse(line(&a.path_str)?)?))).collect();
    let hits = index::answers(listed.iter().map(|l| l.1.clone()).collect(), q, MAX);
    hits.iter().filter_map(|h| listed.iter().find(|l| l.1 == *h).map(|l| l.0)).collect()
}

/// Where the setting is ("Display  ·  Colour"), for the right end of its row.
pub(in crate::fly) fn place(path: &str) -> Option<String> {
    Some(Entry::parse(line(path)?)?.place())
}

/// What the icon is loaded from: a setting has the one of WinRust Settings.
pub(in crate::fly) fn icon_source(path: &[u16]) -> Vec<u16> {
    if line(&wstr(path)).is_none() { return path.to_vec(); }
    winrust_common::settings::own_exe().map_or_else(Vec::new, |exe| wide(&exe.to_string_lossy()))
}

#[test]
fn settings_come_after_the_apps_and_only_for_their_own_query() {
    let setting = |section: &str, name: &str| entry(&Entry { page: "display".into(), title: "Display".into(), card: String::new(), section: section.into(), name: name.into() });
    let app = |name: &str| AppEntry::new(name.into(), wide(&format!(r"C:\Menu\{name}.lnk")), false);
    let apps = [setting("Colour", "Night light"), app("Nightly Player"), app("Paint"), setting("Screen", "Brightness")];
    let names = |q: &str| filter::search(&apps, q, |_| 0).into_iter().map(|i| apps[i].name.as_str()).collect::<Vec<_>>();
    assert_eq!(names("night"), ["Nightly Player", "Night light"]);
    assert_eq!(names("night light"), ["Night light"]);
    assert_eq!(names("light colour"), ["Night light"], "found by its place too");
    assert!(names("paint") == ["Paint"] && names("ni") == ["Nightly Player"], "two letters would bring too many settings");
    assert_eq!(place(&apps[0].path_str).as_deref(), Some("Display  ·  Colour"));
    assert!(line(&apps[1].path_str).is_none() && !apps[0].admin_eligible() && apps[1].admin_eligible());
}
