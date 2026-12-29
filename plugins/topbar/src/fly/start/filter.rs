//! Start menu search filtering, Windows recent history, and keyboard/Enter target selection.

use super::*;
use winrust_common::apps::{Query, score_query};
use super::catalog::{by_section, grouped};
use crate::start_index;
use super::favorites::{fav_enabled, pin_alive, pin_name};
use super::layout::{BORN, pick_recent};

const WINDOWS_RECENT_MAX: usize = 6;

thread_local! {
    // Explicit Start launches only. In-memory so switching off or restarting the bar clears this history.
    static WINDOWS_RECENT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub(in crate::fly) fn clear_windows_recent() {
    WINDOWS_RECENT.with_borrow_mut(Vec::clear);
}

/// Pure rule for Windows Start's Recent section: explicit `UserOverrides::show_recent` beats `Opt::StartRecent == Off`.
pub(in crate::fly) fn windows_recent_enabled_for(resolved_show_recent: bool, override_show_recent: Option<bool>, opt_recent_off: bool) -> bool {
    match override_show_recent {
        Some(v) => v,
        None => resolved_show_recent && !opt_recent_off,
    }
}

fn windows_recent_enabled() -> bool {
    windows_recent_enabled_for(
        i18n::style::resolved_bar().show_recent,
        i18n::style::user_overrides().show_recent,
        crate::start_recent_layout() == crate::StartRecentLayout::Off,
    )
}

fn note_windows_recent(path: &str) {
    if crate::start_mac() || !windows_recent_enabled() {
        return;
    }
    WINDOWS_RECENT.with_borrow_mut(|recent| push_windows_recent(recent, path));
}

pub(super) fn push_windows_recent(recent: &mut Vec<String>, path: &str) {
    let path = path.to_lowercase();
    recent.retain(|p| *p != path);
    recent.insert(0, path);
    recent.truncate(32); // keep alternatives if some are already pinned or no longer in the app list
}

/// Do not remember document/folder shortcuts when the optional unfiltered Start list is enabled.
pub(in crate::fly) unsafe fn note_windows_recent_launch(app: &AppEntry) {
    if crate::start_mac() || !windows_recent_enabled() || app.loose || !windows_recent_candidate(app) {
        return;
    }
    if !app.is_store && app.path_str.to_ascii_lowercase().ends_with(".lnk") {
        let target = crate::lnk_target(&app.path);
        if !target.ends_with(".exe") {
            return;
        }
    }
    note_windows_recent(&app.path_str);
}

fn windows_recent_candidate(app: &AppEntry) -> bool {
    let p = app.path_str.to_ascii_lowercase();
    !app.is_group && (app.is_store || p.ends_with(".exe") || p.ends_with(".lnk") || p.ends_with(".appref-ms") || p.ends_with(".url"))
}

pub(super) fn select_windows_recent(history: &[String], eligible: impl Fn(&str) -> Option<usize>) -> Vec<usize> {
    history.iter().filter_map(|path| eligible(path)).take(WINDOWS_RECENT_MAX).collect()
}

/// Prepend Recent to the visible list while keeping All complete, so all row actions share the same indices.
fn windows_recent(all: Vec<usize>) -> (Vec<usize>, Seg) {
    if !windows_recent_enabled() || !QUERY.with_borrow(|q| q.is_empty()) {
        return (all, Seg { at: 0, n: 0, new: 0 });
    }
    if WINDOWS_RECENT.with_borrow(Vec::is_empty) {
        return (all, Seg { at: 0, n: 0, new: 0 });
    }
    let pinned_key = |p: &str| {
        if let Some(name) = crate::fly::resolve_uwp_pin_name(p) {
            name.to_lowercase()
        } else {
            std::path::Path::new(p).file_stem().unwrap_or_default().to_string_lossy().to_lowercase()
        }
    };
    let pins = if crate::opt(crate::Opt::NoStartPins) == 0 {
        lock_pins().all_paths().into_iter().map(|p| (p.to_lowercase(), pinned_key(p))).collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let apps = lock_apps();
    let mut head = WINDOWS_RECENT.with_borrow(|history| select_windows_recent(history, |path| {
        apps.iter().position(|app| {
            !app.loose && app.path_is(path)
                && windows_recent_candidate(app)
                && !pins.iter().any(|(p, n)| p == path || n == &app.lower)
        })
    }));
    let seg = Seg { at: 0, n: head.len(), new: 0 };
    head.extend(all);
    (head, seg)
}

pub(in crate::fly) fn filtered() -> Vec<usize> {
    let (mut all, mut seg) = filtered_all();
    if !crate::start_mac() {
        (all, seg) = windows_recent(all);
    }
    if !(fav_enabled() && QUERY.with_borrow(|q| q.is_empty())) {
        SEG.set(seg);
        return all;
    }
    // the macOS style shows the favourites as tiles over the list: the list does not repeat them
    let fav = favorites();
    let a = APPS.lock().unwrap();
    let names: Vec<&str> = fav.iter().filter_map(|&i| a.get(i).map(|x| x.lower.as_str())).collect();
    let keep: Vec<bool> = all.iter().map(|&i| a.get(i).is_none_or(|x| !names.contains(&x.lower.as_str()))).collect();
    // the recent apps move up by the rows that went from before them, and lose the ones that went from among them
    let kept = |from: usize, to: usize| keep[from.min(keep.len())..to.min(keep.len())].iter().filter(|k| **k).count();
    SEG.set(Seg { at: kept(0, seg.at), n: kept(seg.at, seg.at + seg.n), new: kept(seg.at, seg.at + seg.new) });
    all.into_iter().zip(keep).filter(|k| k.1).map(|k| k.0).collect()
}

/// The list as WinRust shows it: what matches the typed text, or the pinned apps and then the rest.
fn filtered_all() -> (Vec<usize>, Seg) {
    let cfg = i18n::style::glass_cfg();
    let start_mac = crate::start_mac();
    let show_recent_ov = i18n::style::user_overrides().show_recent;
    let show_recent = show_recent_ov.unwrap_or(i18n::style::resolved_bar().show_recent);
    let recent = if start_mac && show_recent {
        if show_recent_ov == Some(true) && cfg.recent == 0 { 4 } else { cfg.recent as usize }
    } else {
        0
    };
    let fav_on_cfg = fav_enabled();
    // Only the Windows-style Start shows letter sections; the macOS and Windows 7 lists keep the catalog order.
    // Read before the key: current() is what advances generation() after a settings change.
    let by_letter = !start_mac && !crate::start_win7() && crate::start_prefs::current().group_by_initial;
    let key = (QUERY_GEN.get(), APPS_GEN.load(Acquire), PINNED_GEN.get(), OPEN_GROUP_GEN.get(), crate::RECENT_GEN.load(Relaxed) << 9 | (recent as u64) << 2 | (start_mac as u64) << 1 | fav_on_cfg as u64 | (by_letter as u64) << 63, crate::start_prefs::generation());
    if let Some(cached) = FILTER_CACHE.with_borrow(|c| c.as_ref().filter(|(k, ..)| *k == key).map(|(_, v, seg)| (v.clone(), *seg))) {
        return cached;
    }
    let q = QUERY.with_borrow(|q| q.trim().to_lowercase());
    // the tiles over the list are not recent apps a second time (asked for before APPS is held: it takes it too)
    let tiles = if recent > 0 && q.is_empty() && fav_on_cfg { favorites() } else { vec![] };
    let mut seg = Seg { at: 0, n: 0, new: 0 };
    let mut apps = lock_apps();
    let res: Vec<usize> = if q.is_empty() {
        // Windows Start renders pinned apps in its dedicated Pinned grid above All; macOS/Oxid Start keeps them at the top of the list.
        let v: Vec<usize> = if start_mac {
            lock_pins()
                .all_paths()
                .into_iter()
                .filter(|p| pin_alive(p))
                .map(|p| {
                    let w = wide(p);
                    apps.iter().position(|a| a.path == w).unwrap_or_else(|| {
                        apps.push(AppEntry::new(pin_name(p), w, false));
                        apps.len() - 1
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        let keys: Vec<(Option<&str>, Option<&str>)> = apps.iter().map(|a| (a.group.as_deref(), a.path_str.strip_prefix(GROUP))).collect();
        let mut v = v;
        if recent > 0 {
            // the macOS style: the recent apps lead the list, after what is pinned
            let taken: Vec<&str> = v.iter().chain(&tiles).filter_map(|&i| apps.get(i).map(|a| a.lower.as_str())).collect();
            let born = BORN.lock().unwrap();
            let known: Vec<(usize, u64, u64, u32)> = apps
                .iter()
                .enumerate()
                .filter(|(_, a)| !a.is_group && !taken.contains(&a.lower.as_str()))
                .map(|(i, a)| {
                    let name = if a.is_store { a.lower.clone() } else { std::path::Path::new(&a.path_str).file_stem().unwrap_or_default().to_string_lossy().to_lowercase() };
                    (i, born.as_ref().and_then(|b| b.get(&a.path_str)).copied().unwrap_or(0), crate::last_used(&name), crate::uses(&name))
                })
                .collect();
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let (first, new) = pick_recent(&known, now, recent);
            seg = Seg { at: v.len(), n: first.len(), new };
            v.extend(first);
        }
        let first = v.len();
        // the programs only a search found are no part of the list, unless pinned
        let open = lock_open_group().clone();
        let mut v: Vec<usize> = grouped(&keys, v, &open).into_iter().enumerate().filter(|&(n, i)| n < first || !apps[i].loose).map(|(_, i)| i).collect();
        // Sorted here and nowhere else: drawing, clicks, Enter, the menu and "run as administrator" share these row numbers.
        if by_letter {
            let profile = start_index::profile_for(start_index::system_locale());
            by_section(
                &mut v[first..],
                |i| apps[i].path_str.strip_prefix(GROUP) == Some(open.as_str()),
                |i| apps[i].group.as_deref() == Some(open.as_str()),
                |i| profile.letter_bucket(&apps[i].name),
            );
        }
        v
    } else {
        winrust_common::usage::with(|used| search(&apps, &q, |name| used.get(name).copied().unwrap_or(0)))
    };
    FILTER_CACHE.set(Some((key, res.clone(), seg)));
    (res, seg)
}

/// The entries that `q` (lower case, not empty) finds, best first. `uses`: the launches of an app by its lower-case name.
pub(super) fn search(apps: &[AppEntry], q: &str, uses: impl Fn(&str) -> u32) -> Vec<usize> {
    // typed in the wrong layout: those matches come after the direct ones
    let flipped = flip_layout(q);
    let same_layout = flipped == q;
    let (query, fquery) = (Query::new(q), Query::new(&flipped));
    let mut v: Vec<(u8, u32, u8, usize)> = apps
        .iter()
        .enumerate()
        .filter(|(_, a)| !a.is_group)
        .filter_map(|(i, a)| {
            // a Chinese name's pinyin (full and initials) matches after its own letters
            let s = score_query(&a.lower, &a.initials, &query)
                .or_else(|| a.aliases.as_ref().and_then(|names| score_query(names, "", &query)))
                .or_else(|| a.pinyin.iter().filter_map(|(full, ini)| score_query(full, ini, &query)).min().map(|s| s + 4))
                .or_else(|| if same_layout { None } else { score_query(&a.lower, &a.initials, &fquery).map(|s| s + 4) })
                .or_else(|| (runs(&a.program, q) || runs(&a.program, &flipped)).then_some(8))?; // after every match by name
            Some((winrust_common::apps::rank_level(s), u32::MAX - uses(&a.lower), s, i))
        })
        .collect();
    v.sort_unstable(); // kind of match (rank_level), then most launched, then best match, then alphabetical (the list is sorted by name)
    let mut found: Vec<usize> = v.into_iter().map(|x| x.3).collect();
    // a loose file that is the very program of an app found too is no second row: the app takes the better place of the two
    let mut row = 0;
    while let Some(&i) = found.get(row) {
        match found.iter().position(|&app| apps[i].loose && !apps[app].program.is_empty() && apps[i].path_is(&apps[app].program)) {
            Some(app) => {
                found[row.min(app)] = found[app];
                found.remove(row.max(app));
            }
            None => row += 1,
        }
    }
    found
}

/// Whether `q` starts the file name of `program`: "regedit" and "regedit.exe" find Registry Editor. A shorter one than
/// three letters would bring too many, so it counts only when it is the whole name.
fn runs(program: &str, q: &str) -> bool {
    let file = program.rsplit('\\').next().unwrap_or_default();
    file.starts_with(q) && (q.chars().count() >= 3 || file.strip_suffix(".exe") == Some(q))
}

/// The row the arrows pick. With no explicit selection, Down starts at the first row and Up at the last;
/// otherwise they move by a list row or grid row and clamp to the available entries.
pub(in crate::fly) fn arrow_row(chosen: Option<usize>, down: bool, step: usize, n: usize) -> usize {
    debug_assert!(step > 0);
    debug_assert!(n > 0);
    match chosen {
        None if down => 0,
        None => (n - 1) / step * step,
        Some(i) if down => i.saturating_add(step).min(n - 1),
        Some(i) => i.saturating_sub(step),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::fly) enum EnterHover {
    App(usize),
    Favorite(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::fly) enum EnterTarget {
    Row(usize),
    Favorite(usize),
}

/// Enter follows a live hover when the pointer is inside Start, then the selected row; favorites are the untouched default.
#[cfg_attr(not(test), allow(dead_code))]
pub(in crate::fly) fn enter_choice(pointer_inside: bool, hover: Option<EnterHover>, chosen: bool, selected: usize, first_favorite: Option<usize>) -> EnterTarget {
    if pointer_inside {
        match hover {
            Some(EnterHover::App(i)) => return EnterTarget::Row(i),
            Some(EnterHover::Favorite(i)) => return EnterTarget::Favorite(i),
            None => {}
        }
    }
    if !chosen {
        if let Some(i) = first_favorite {
            return EnterTarget::Favorite(i);
        }
    }
    EnterTarget::Row(selected)
}

#[cfg(test)]
mod pinned_search_tests {
    use super::*;
    use super::super::search_pins::{sync_search_pins, sync_search_pins_by, sync_search_pins_now, sync_search_pins_with_cache, target_cache_from_links};

    #[test]
    fn search_pins_dedup_app_identity_not_just_display_name() {
        let indexed = r"C:\Apps\Demo.exe";
        let alias = r"D:\Apps\Demo.exe".to_string();
        let distinct = r"D:\Apps\Other.exe".to_string();
        let mut apps = vec![AppEntry::new("Other".into(), wide(indexed), false)];
        assert!(!sync_search_pins(&mut apps, std::slice::from_ref(&alias)));
        assert_eq!(apps.len(), 1);
        assert!(sync_search_pins(&mut apps, std::slice::from_ref(&distinct)));
        assert_eq!(apps.len(), 2); // Other is also the catalog entry's display name, but not its app identity.
        assert!(apps[1].pin_search);
        assert!(!apps[1].admin_eligible());
        apps.push(AppEntry::new("Another name".into(), wide(r"C:\Apps\Other.exe"), false));
        assert!(sync_search_pins(&mut apps, &[distinct]));
        assert!(apps.iter().all(|a| !a.pin_search));
    }

    #[test]
    fn search_pins_read_each_shortcut_once_at_most() {
        let catalog = || (0..50).map(|i| AppEntry::new(format!("App {i}"), wide(&format!(r"C:\Menu\App {i}.lnk")), false)).collect::<Vec<_>>();
        let reads = std::cell::RefCell::new(Vec::<String>::new());
        let resolve = |p: &str| { reads.borrow_mut().push(p.to_string()); p.to_lowercase() };
        // pins that are entries of the list, the last one included: nothing to read
        let listed: Vec<String> = (40..50).map(|i| format!(r"C:\Menu\App {i}.lnk")).collect();
        assert!(!sync_search_pins_by(&mut catalog(), &listed, resolve));
        assert!(reads.borrow().is_empty());
        // pins from elsewhere: every path once, however many pins are compared with it
        let outside: Vec<String> = (0..10).map(|i| format!(r"D:\Pins\Tool {i}.lnk")).collect();
        let mut apps = catalog();
        assert!(sync_search_pins_by(&mut apps, &outside, resolve));
        assert_eq!(apps.len(), 60);
        let mut seen = reads.borrow().clone();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), reads.borrow().len());
    }

    #[test]
    fn search_finds_pinned_paths_outside_the_catalog() {
        // APPS and the app catalog are shared by other tests. Exercise this integration in
        // its own test process and profile rather than relying on every other test to lock it.
        const CHILD: &str = "WINRUST_PIN_SEARCH_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let profile = std::env::temp_dir().join(format!("wr-pin-search-profile-{}", std::process::id()));
            std::fs::create_dir(&profile).unwrap();
            for name in ["Roaming", "Local", "Program", "Temp"] {
                std::fs::create_dir(profile.join(name)).unwrap();
            }
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "fly::start::filter::pinned_search_tests::search_finds_pinned_paths_outside_the_catalog",
                       "--test-threads=1", "--nocapture"])
                .env(CHILD, "1")
                .env("WINRUST_STYLE", "windows") // not the style chosen on this PC: %ProgramData% is not read from the environment
                .env("APPDATA", profile.join("Roaming"))
                .env("LOCALAPPDATA", profile.join("Local"))
                .env("PROGRAMDATA", profile.join("Program"))
                .env("TEMP", profile.join("Temp"))
                .env("TMP", profile.join("Temp"))
                .env("WINRUST_STYLE", "") // the style file is outside the profile folders above
                .output().unwrap();
            let _ = std::fs::remove_dir_all(&profile);
            assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
            return;
        }
        assert!(!crate::start_mac(), "fresh isolated profile should use the normal Start style");
        let dir = std::env::temp_dir().join(format!("wr-pin-search-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("Pinned Demo App.lnk");
        std::fs::write(&path, b"synthetic shortcut").unwrap();
        let path = path.to_string_lossy().into_owned();
        let old_apps = std::mem::take(&mut *lock_apps());
        let old_pins = std::mem::take(&mut *lock_pins());
        struct Restore(Vec<AppEntry>, crate::start_pins::PinLayout, String);
        impl Drop for Restore {
            fn drop(&mut self) {
                *lock_apps() = std::mem::take(&mut self.0);
                APPS_GEN.fetch_add(1, Release);
                *lock_pins() = std::mem::take(&mut self.1);
                PINNED_GEN.set(PINNED_GEN.get().wrapping_add(1));
                QUERY.set(std::mem::take(&mut self.2));
                QUERY_GEN.set(QUERY_GEN.get().wrapping_add(1));
                FILTER_CACHE.set(None);
            }
        }
        let _restore = Restore(old_apps, old_pins, QUERY.with_borrow(Clone::clone));
        APPS_GEN.fetch_add(1, Release);
        PINNED_GEN.set(PINNED_GEN.get().wrapping_add(1));
        lock_pins().pin(&path);
        let catalog_path = dir.join("Ordinary App.lnk").to_string_lossy().into_owned();
        std::fs::write(&catalog_path, b"synthetic index entry").unwrap();
        lock_apps().push(AppEntry::new("Ordinary App".into(), wide(&catalog_path), false));
        let lookup = |q: &str| {
            QUERY.set(q.to_string());
            QUERY_GEN.set(QUERY_GEN.get().wrapping_add(1));
            filtered_all().0.into_iter().map(|i| lock_apps()[i].path_str.clone()).collect::<Vec<_>>()
        };
        sync_search_pins_now();
        assert_eq!(lookup("Pinned Demo"), vec![path.clone()]);
        {
            // The background loose-file search can replace its own transient entries.
            let mut apps = lock_apps();
            apps.push(AppEntry::new("Transient".into(), wide("transient.exe"), true));
            assert!(super::super::pins_io::discard_loose_results(&mut apps));
            assert!(apps.iter().any(|a| a.pin_search && a.path_str == path));
        }
        APPS_GEN.fetch_add(1, Release);
        assert_eq!(lookup("Pinned Demo"), vec![path.clone()]);
        assert_eq!(lookup("Ordinary"), vec![catalog_path.clone()]);
        assert_eq!(lookup("Pinned Demo"), vec![path.clone()]);
        assert_eq!(lookup(""), vec![catalog_path.clone()]); // no extra All row
        lock_pins().pin(&catalog_path); // an already-indexed path must not duplicate
        PINNED_GEN.set(PINNED_GEN.get().wrapping_add(1));
        sync_search_pins_now();
        assert_eq!(lookup("Ordinary"), vec![catalog_path.clone()]);
        assert_eq!(lookup("Pinned Demo"), vec![path.clone()]);
        lock_pins().unpin(&path);
        PINNED_GEN.set(PINNED_GEN.get().wrapping_add(1));
        sync_search_pins_now();
        assert!(lookup("Pinned Demo").is_empty());
        std::fs::remove_file(&path).unwrap();
        lock_pins().pin(&path);
        PINNED_GEN.set(PINNED_GEN.get().wrapping_add(1));
        sync_search_pins_now();
        assert!(lookup("Pinned Demo").is_empty()); // missing file, even if pinned
        let han = dir.join("\u{7ec8}\u{7aef}\u{5b9e}\u{9a8c}.lnk").to_string_lossy().into_owned();
        std::fs::write(&han, b"synthetic Chinese shortcut").unwrap();
        lock_pins().pin(&han);
        PINNED_GEN.set(PINNED_GEN.get().wrapping_add(1));
        sync_search_pins_now();
        assert_eq!(lookup("\u{7ec8}\u{7aef}"), vec![han.clone()]);
        std::fs::remove_file(&han).unwrap();
        std::fs::remove_file(&catalog_path).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn search_pins_reuse_cached_link_targets() {
        let mut links = std::collections::HashMap::new();
        let cat_path = r"C:\Menu\Alpha.lnk";
        let pin_path = r"D:\Pins\AlphaAlias.lnk";
        links.insert(wide(cat_path), (r"c:\apps\alpha.exe".to_string(), false));
        links.insert(wide(pin_path), (r"c:\apps\alpha.exe".to_string(), false));
        let cache = target_cache_from_links(&links);
        assert_eq!(cache.get(&cat_path.to_lowercase()).map(String::as_str), Some(r"c:\apps\alpha.exe"));
        let mut apps = vec![AppEntry::new("Alpha".into(), wide(cat_path), false)];
        assert!(!sync_search_pins_with_cache(&mut apps, &[pin_path.to_string()], &cache));
        assert_eq!(apps.len(), 1);
    }
}
