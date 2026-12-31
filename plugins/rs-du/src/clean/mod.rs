// Cleaner for ordinary users: every item says what it is, how risky it is and how it goes away.
// Safe/Rebuild items regenerate on their own and are picked by default; Ask items (old files, recycle bin, Windows.old)
// are only removed when chosen. Files go to a per-drive quarantine for 30 days (`--restore`, `--purge`).
// The component store and the hibernation file are Windows' own: DISM and powercfg shrink them, no file is touched here.
// shortcuts: Windows.old/SoftwareDistribution may need ownership rights (reported as "partly kept");
// leftovers of uninstalled programs in AppData are not detected; no restore point is created (quarantine instead).
use crate::*;
use std::{cmp::Reverse, time::{Duration, SystemTime, UNIX_EPOCH}};
use windows_sys::Win32::System::Console::{ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE, SetConsoleMode};

pub(super) const QUAR_DAYS: u64 = 30;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Risk { Safe, Rebuild, Ask }
#[derive(Clone, Copy, PartialEq, Eq)]
enum How { Wipe, Remove, Quarantine, Components, Hibernation }

struct Item { risk: Risk, how: How, label: String, note: &'static str, paths: Vec<PathBuf>, bytes: u64, min_age: Duration }

pub(super) fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

/// The known places. Paths that do not exist are dropped later, so rules for software you do not have cost nothing.
fn rules() -> Vec<Item> {
    let var = |k: &str| env::var_os(k).map(PathBuf::from);
    let (local, roam, home, win, pdata) = (var("LOCALAPPDATA"), var("APPDATA"), var("USERPROFILE"), var("SystemRoot"), var("ProgramData"));
    let at = |b: &Option<PathBuf>, rel: &[&str]| -> Vec<PathBuf> { b.iter().flat_map(|b| rel.iter().map(move |r| b.join(r))).collect() };
    let mut v: Vec<Item> = vec![];
    let mut add = |risk, label: &str, note, paths: Vec<PathBuf>| v.push(Item { risk, how: How::Wipe, label: label.into(), note, paths, bytes: 0, min_age: Duration::ZERO });

    add(Risk::Safe, tr!("rs_du.temporary_files"), tr!("rs_du.junk_left_by_programs_and"),
        [var("TEMP").into_iter().collect::<Vec<_>>(), at(&win, &["Temp"])].concat());
    add(Risk::Safe, tr!("rs_du.error_reports_and_crash_dumps"), tr!("rs_du.program_crash_data_for_developers"),
        [at(&pdata, &["Microsoft/Windows/WER/ReportArchive", "Microsoft/Windows/WER/ReportQueue"]), at(&local, &["CrashDumps"]), at(&win, &["Minidump"])].concat());
    add(Risk::Safe, tr!("rs_du.windows_update_cache"), tr!("rs_du.updates_that_are_already_installed"),
        at(&win, &["SoftwareDistribution/Download", "ServiceProfiles/NetworkService/AppData/Local/Microsoft/Windows/DeliveryOptimization/Cache"]));
    add(Risk::Safe, tr!("rs_du.windows_internet_cache"), tr!("rs_du.temporary_copies_of_pages_and"), at(&local, &["Microsoft/Windows/INetCache"]));

    // Temp and INetCache hold unsaved mail attachments, archive extractions and running installers: leave recent ones.
    for i in v.iter_mut().filter(|i| i.paths.iter().any(|p| p.ends_with("Temp") || p.ends_with("INetCache"))) { i.min_age = Duration::from_secs(2 * 86400); }
    let mut add = |risk, label: &str, note, paths: Vec<PathBuf>| v.push(Item { risk, how: How::Wipe, label: label.into(), note, paths, bytes: 0, min_age: Duration::ZERO });

    let web = tr!("rs_du.copies_of_pages_and_images");
    for (name, rel) in [("Google Chrome", "Google/Chrome/User Data"), ("Microsoft Edge", "Microsoft/Edge/User Data"), (tr!("rs_du.yandex_browser"), "Yandex/YandexBrowser/User Data"), ("Brave", "BraveSoftware/Brave-Browser/User Data")] {
        let base = local.as_ref().map(|l| l.join(rel)).unwrap_or_default();
        let ps = subdirs(&base, |n| n == "Default" || n.starts_with("Profile ")).into_iter()
            .flat_map(|p| ["Cache/Cache_Data", "Code Cache", "GPUCache", "Service Worker/CacheStorage"].map(|c| p.join(c))).collect();
        add(Risk::Rebuild, name, web, if base.as_os_str().is_empty() { vec![] } else { ps });
    }
    let ff = local.as_ref().map(|l| l.join("Mozilla/Firefox/Profiles")).unwrap_or_default();
    add(Risk::Rebuild, "Firefox", web, if ff.as_os_str().is_empty() { vec![] } else { subdirs(&ff, |_| true).into_iter().map(|p| p.join("cache2")).collect() });
    add(Risk::Rebuild, tr!("rs_du.telegram_media_cache"), tr!("rs_du.pictures_and_videos_from_chats"), at(&roam, &["Telegram Desktop/tdata/user_data/media_cache", "Telegram Desktop/tdata/user_data/cache"]));
    add(Risk::Rebuild, "Discord", tr!("rs_du.image_and_ui_cache_it"), at(&roam, &["discord/Cache", "discord/Code Cache", "discord/GPUCache"]));
    add(Risk::Rebuild, "Microsoft Teams", tr!("rs_du.ui_and_attachment_cache_it"), at(&roam, &["Microsoft/Teams/Cache", "Microsoft/Teams/blob_storage", "Microsoft/Teams/GPUCache", "Microsoft/Teams/tmp"]));
    add(Risk::Rebuild, "Visual Studio Code", tr!("rs_du.editor_cache_it_will_be"), at(&roam, &["Code/Cache", "Code/CachedData", "Code/GPUCache", "Code/Code Cache"]));
    add(Risk::Rebuild, tr!("rs_du.gpu_shader_cache_nvidia_amd"), tr!("rs_du.games_rebuild_it_themselves_the"),
        at(&local, &["NVIDIA/DXCache", "NVIDIA/GLCache", "D3DSCache", "AMD/DxCache", "AMD/DxcCache"]));
    add(Risk::Rebuild, tr!("rs_du.steam_browser_cache"), tr!("rs_du.cache_of_steam_s_built"), at(&local, &["Steam/htmlcache"]));
    add(Risk::Rebuild, tr!("rs_du.developer_caches_cargo_npm_pip"), tr!("rs_du.downloaded_packages_they_download_again"),
        [at(&home, &[".cargo/registry/cache", ".cargo/registry/src"]), at(&local, &["npm-cache", "pip/cache", "NuGet/v3-cache"]), at(&roam, &["npm-cache"])].concat());
    if let Some(w) = win.as_ref().and_then(|w| w.parent()) {
        v.push(Item { risk: Risk::Ask, how: How::Remove, label: tr!("rs_du.windows_old_previous_windows_version").into(),
            note: tr!("rs_du.only_needed_to_roll_back"), paths: vec![w.join("Windows.old")], bytes: 0, min_age: Duration::ZERO });
    }
    v
}

/// Project build dirs: target next to Cargo.toml, node_modules next to package.json (outermost only, never inside apps).
fn projects(recs: &HashMap<u32, Rec>, tot: &HashMap<u32, u64>, drive: char) -> Vec<(PathBuf, u64)> {
    let is_cand = |r: &Rec| r.dir && (r.name.eq_ignore_ascii_case("target") || r.name.eq_ignore_ascii_case("node_modules"));
    let parents: HashSet<u32> = recs.values().filter(|r| is_cand(r)).map(|r| r.parent).collect();
    let marks: HashSet<(u32, String)> = recs.values().filter(|r| !r.dir && parents.contains(&r.parent) && (r.name.eq_ignore_ascii_case("Cargo.toml") || r.name.eq_ignore_ascii_case("package.json"))).map(|r| (r.parent, r.name.to_ascii_lowercase())).collect();
    let ok = |r: &Rec| marks.contains(&(r.parent, if r.name.eq_ignore_ascii_case("target") { "cargo.toml" } else { "package.json" }.into()));
    let cands: HashSet<u32> = recs.iter().filter(|(_, r)| is_cand(r) && ok(r)).map(|(&i, _)| i).collect();
    let mut out = vec![];
    for &id in &cands {
        let (mut p, mut nested) = (recs[&id].parent, false);
        for _ in 0..128 { if cands.contains(&p) { nested = true; break; }
            if p == ROOT { break; } p = match recs.get(&p) { Some(x) => x.parent, None => break }; }
        if nested { continue; }
        let path = path_of(recs, id, drive).0;
        // installed apps ship their own node_modules (VS Code, Discord, Node, Unity...): deleting those breaks them
        let low = path.to_lowercase();
        if low.contains("\\appdata\\") || low[3..].starts_with("program files") || low[3..].starts_with("windows") { continue; }
        let p = PathBuf::from(path);
        if !idle(&p, 30) { continue; } // still being built or installed into: somebody is working here
        out.push((p, tot.get(&id).copied().unwrap_or(0)));
    }
    out
}

/// Old installers and archives lying in Downloads (top level only).
fn old_downloads(drive: char) -> Option<Item> {
    const EXT: [&str; 7] = ["exe", "msi", "msix", "iso", "zip", "rar", "7z"];
    let dl = Some(PathBuf::from(winrust_common::launch::downloads_dir())).filter(|p| on_drive(p, drive))?;
    let paths: Vec<PathBuf> = fs::read_dir(&dl).ok()?.flatten().filter(|e| {
        let p = e.path();
        e.metadata().is_ok_and(|m| m.is_file() && quiet_for(&m, 90)) && p.extension().is_some_and(|x| EXT.contains(&x.to_string_lossy().to_lowercase().as_str()))
    }).map(|e| e.path()).collect();
    Some(Item { risk: Risk::Ask, how: How::Quarantine, label: trf!("rs_du.old_installers_and_archives_in", paths.len()),
        note: tr!("rs_du.most_likely_the_programs_are"), paths, bytes: 0, min_age: Duration::ZERO })
}

/// Biggest forgotten videos/archives/installers in the user's own folders (not cloud folders, not AppData).
fn big_old(recs: &HashMap<u32, Rec>, tot: &HashMap<u32, u64>, drive: char, skip: &[PathBuf]) -> Vec<Item> {
    const EXT: [&str; 10] = ["mp4", "mkv", "avi", "mov", "iso", "zip", "rar", "7z", "exe", "msi"];
    let Some(me) = env::var("USERPROFILE").ok().filter(|h| on_drive(Path::new(h), drive)).map(|h| h.to_lowercase() + "\\") else { return vec![] };
    const NO: [&str; 6] = ["\\appdata\\", "\\programdata\\", "onedrive", "google drive", "dropbox", "yandex"];
    let mut c: Vec<(u64, u32)> = recs.iter()
        .filter(|(id, r)| !r.dir && tot.get(*id).is_some_and(|&s| s >= 1 << 30) && r.name.rsplit_once('.').is_some_and(|(_, e)| EXT.contains(&e.to_lowercase().as_str())))
        .map(|(&id, _)| (tot[&id], id)).collect();
    c.sort_by_key(|&(s, _)| Reverse(s));
    let note = if records_access(winrust_common::reg::get_dword(r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem", "NtfsDisableLastAccessUpdate")) {
        tr!("rs_du.a_large_file_that_has")
    } else {
        tr!("rs_du.a_large_file_that_has_2")
    };
    let mut out = vec![];
    for (s, id) in c {
        let p = PathBuf::from(path_of(recs, id, drive).0);
        let low = p.to_string_lossy().to_lowercase();
        if !in_profile(&low, &me) || NO.iter().any(|k| low.contains(k)) || skip.contains(&p) || !p.metadata().is_ok_and(|m| quiet_for(&m, 180)) { continue; }
        out.push(Item { risk: Risk::Ask, how: How::Quarantine, label: p.to_string_lossy().into(), note, paths: vec![p], bytes: s, min_age: Duration::ZERO });
        if out.len() == 15 { break; }
    }
    out
}

fn vt() -> bool {
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut m = 0;
        GetConsoleMode(h, &mut m) != 0 && SetConsoleMode(h, m | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
    }
}

/// Enter = defaults, "a" = everything, "n" = nothing, numbers (1-based, any separator) = defaults plus those.
fn select(s: &str, sel: &mut [bool]) {
    match s.trim().to_lowercase().as_str() {
        "" => {}
        "a" => sel.fill(true),
        t if t.chars().all(|c| c.is_ascii_digit() || " ,;".contains(c)) => for n in t.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse::<usize>().ok()) {
            if let Some(x) = sel.get_mut(n.wrapping_sub(1)) { *x = true; }
        },
        _ => sel.fill(false), // "n", "no", a typo: nothing is deleted unless the answer is understood
    }
}


mod own_bin;
mod paths;
mod quarantine;
mod system;
use own_bin::own_bin;
use paths::{idle, in_profile, linked, on_drive, quiet_for, size_of, subdirs};
use system::{free_space, measure, records_access, system_items, system_tool};

pub use quarantine::{purge, quarantined, restore};
#[cfg(test)]
pub(crate) use quarantine::non_empty_list;
use quarantine::{quarantine, remove};
#[cfg(test)]
use quarantine::{parse, save};

fn filter_items(items: &mut Vec<Item>, drive: char) {
    items.retain_mut(|i| {
        i.paths.retain(|p| on_drive(p, drive) && p.exists() && !linked(p));
        if i.paths.is_empty() { return false; }
        if i.bytes == 0 { i.bytes = i.paths.iter().map(|p| measure(i.how, p)).sum(); }
        i.how == How::Components || i.bytes >= 1 << 20 // crumbs (an "empty" recycle bin is 987 bytes) are noise
    });
}

pub fn clean(recs: &HashMap<u32, Rec>, tot: &HashMap<u32, u64>, drive: char, apply: bool, ask: bool, all: bool, safe_only: bool) {
    let mut items = rules();
    // Portable programs ship node_modules next to package.json too and cannot be told from a project: never picked by default.
    let (node, target): (Vec<_>, Vec<_>) = projects(recs, tot, drive).into_iter().partition(|(p, _)| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("node_modules")));
    for (risk, list, label, note) in [
        (Risk::Rebuild, target, tr!("rs_du.rust_build_folders_target"), tr!("rs_du.they_are_rebuilt_on_the")),
        (Risk::Ask, node, tr!("rs_du.node_modules_folders"), tr!("rs_du.projects_get_them_back_with")),
    ] {
        items.push(Item { risk, how: How::Remove, label: label.into(), note, min_age: Duration::ZERO, bytes: list.iter().map(|x| x.1).sum(), paths: list.into_iter().map(|x| x.0).collect() });
    }
    items.push(Item { risk: Risk::Ask, how: How::Wipe, label: tr!("rs_du.recycle_bin").into(), note: tr!("rs_du.files_you_have_already_deleted"), paths: own_bin(drive).into_iter().collect(), bytes: 0, min_age: Duration::ZERO });
    let dl = old_downloads(drive);
    let skip = dl.as_ref().map(|d| d.paths.clone()).unwrap_or_default();
    items.extend(dl);
    items.extend(big_old(recs, tot, drive, &skip));
    items.extend(system_items(drive));
    filter_items(&mut items, drive);
    items.sort_by_key(|i| (i.risk as u8, Reverse(i.bytes)));

    let c = vt();
    let (rst, col) = (if c { "\x1b[0m" } else { "" }, |r: Risk| if !c { "" } else { match r { Risk::Safe => "\x1b[32m", Risk::Rebuild => "\x1b[33m", Risk::Ask => "\x1b[31m" } });
    let mut last = None;
    for (n, i) in items.iter().enumerate() {
        if last != Some(i.risk) {
            last = Some(i.risk);
            println!("\n{}{}{rst}", col(i.risk), match i.risk {
                Risk::Safe => tr!("rs_du.safe_windows_and_programs_recreate"),
                Risk::Rebuild => tr!("rs_du.can_be_deleted_it_is"),
                Risk::Ask => tr!("rs_du.your_choice_only_make_sure"),
            });
        }
        let fate = match (i.risk, i.how) { (Risk::Ask, How::Quarantine) => tr!("rs_du.it_goes_to_quarantine_for"), (Risk::Ask, How::Wipe | How::Remove) => tr!("rs_du.it_is_deleted_permanently"), _ => "" };
        println!("{:>3}. {:>9}  {}\n{:>16}{}{fate}", n + 1, if i.how == How::Components { "?".into() } else { human(i.bytes) }, i.label, "", i.note);
    }
    let mut sel: Vec<bool> = items.iter().map(|i| all || if safe_only { i.risk == Risk::Safe } else { i.risk != Risk::Ask }).collect();
    let sum = |sel: &[bool]| -> u64 { items.iter().zip(sel).filter(|(_, s)| **s).map(|(i, _)| i.bytes).sum() };
    println!("{}", trf!("rs_du.you_can_free_safely_in", human(sum(&sel)), human(items.iter().map(|i| i.bytes).sum()), items.len()));
    let line = |p: &str| { print!("{p}"); let _ = std::io::stdout().flush(); let mut l = String::new(); if std::io::stdin().read_line(&mut l).unwrap_or(0) == 0 { l.push('n'); } l };
    if !apply && !ask { println!("{}", tr!("rs_du.preview_only_apply_deletes_the")); return; }
    if !apply {
        select(&line(tr!("rs_du.enter_clean_the_safe_items")), &mut sel);
    }
    if !sel.contains(&true) { if ask { line(tr!("rs_du.nothing_was_deleted_press_enter")); } return; }

    purge(drive, false);
    let log = env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("rs-du")).unwrap_or_default();
    let _ = fs::create_dir_all(&log);
    if !linked(&log) && let Ok(mut f) = fs::File::create(log.join("clean-log.txt")) {
        for (i, _) in items.iter().zip(&sel).filter(|(_, s)| **s) { for p in &i.paths { let _ = writeln!(f, "{}\t{}", i.bytes, p.display()); } }
    }
    let (stamp, mut seq, mut freed, mut held) = (now(), 0, 0u64, 0u64);
    for (i, _) in items.iter().zip(&sel).filter(|(_, s)| **s) {
        if matches!(i.how, How::Components | How::Hibernation) {
            let before = free_space(drive);
            let ok = if i.how == How::Components {
                system_tool("dism.exe", &["/Online", "/Cleanup-Image", "/StartComponentCleanup"])
            } else {
                // a size somebody set by hand keeps the file full until it is reset
                system_tool("powercfg.exe", &["/h", "/type", "reduced"]) || (system_tool("powercfg.exe", &["/h", "/size", "0"]) && system_tool("powercfg.exe", &["/h", "/type", "reduced"]))
            };
            if ok { freed += free_space(drive).saturating_sub(before); } else { println!("{}", trf!("rs_du.could_not_remove", i.label)); }
            continue;
        }
        for p in &i.paths {
            if linked(p) { continue; } // again: the answer above may have taken minutes
            match i.how {
                How::Components | How::Hibernation => {}
                How::Wipe => wipe(p, i.min_age),
                How::Remove => remove(p),
                How::Quarantine => { seq += 1; if !quarantine(p, stamp, seq) { println!("{}", trf!("rs_du.could_not_remove", p.display())); } }
            }
        }
        let left: u64 = i.paths.iter().map(|p| measure(i.how, p)).sum();
        let gone = i.bytes.saturating_sub(left);
        if i.how == How::Quarantine { held += gone } else { freed += gone }
        if left > 0 && i.how != How::Quarantine { println!("{}", trf!("rs_du.partially_left_in_use_by", human(left), i.label)); }
    }
    println!("{}", trf!("rs_du.freed_in_quarantine_the_space", human(freed), human(held), QUAR_DAYS = QUAR_DAYS));
    println!("{}", trf!("rs_du.list", log.join("clean-log.txt").display()));
    if ask { line(tr!("rs_du.press_enter_to_close")); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_defaults_all_none_and_numbers() {
        let mut s = [true, true, false, false];
        select("", &mut s); assert_eq!(s, [true, true, false, false]);
        select("4", &mut s); assert_eq!(s, [true, true, false, true]);
        select("3, 99,0", &mut s); assert_eq!(s, [true, true, true, true]);
        select("n", &mut s); assert_eq!(s, [false; 4]);
        for no in ["no", "q", "нет", "exit", "1 no"] { let mut s = [true; 4]; select(no, &mut s); assert_eq!(s, [false; 4], "{no}"); }
        select("a", &mut s); assert_eq!(s, [true; 4]);
    }

    #[test]
    fn filter_items_scopes_clean_items_to_target_drive() {
        let d = env::temp_dir().join(format!("rs-du-test-drive-filter-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let cache = d.join("cache");
        let winsxs = d.join("WinSxS");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(&winsxs).unwrap();
        fs::write(cache.join("big.bin"), vec![0u8; 1 << 20]).unwrap();
        let drive = d.to_string_lossy().chars().next().unwrap().to_ascii_uppercase();
        let other = if drive == 'Z' { 'Y' } else { 'Z' };
        let make = || vec![
            Item { risk: Risk::Safe, how: How::Wipe, label: "temp".into(), note: "", paths: vec![cache.clone(), PathBuf::from(format!("{other}:\\Temp"))], bytes: 0, min_age: Duration::ZERO },
            Item { risk: Risk::Ask, how: How::Components, label: "winsxs".into(), note: "", paths: vec![winsxs.clone()], bytes: 0, min_age: Duration::ZERO },
            Item { risk: Risk::Rebuild, how: How::Remove, label: "target".into(), note: "", paths: vec![cache.clone()], bytes: 2 << 20, min_age: Duration::ZERO },
        ];
        let mut on_other = make();
        filter_items(&mut on_other, other);
        assert!(on_other.is_empty(), "items from {drive}: must not survive when cleaning {other}:");
        let mut on_same = make();
        filter_items(&mut on_same, drive);
        assert_eq!(on_same.len(), 3);
        assert_eq!(on_same[0].paths, vec![cache.clone()]);
        assert_eq!(on_same[0].bytes, 1 << 20);
        assert!(on_same[1].how == How::Components);
        assert_eq!(on_same[1].paths, vec![winsxs.clone()]);
        if let Some(home) = env::var_os("USERPROFILE").map(PathBuf::from) {
            let home_drive = home.to_string_lossy().chars().next().unwrap().to_ascii_uppercase();
            let diff = if home_drive == 'Z' { 'Y' } else { 'Z' };
            assert!(old_downloads(diff).is_none());
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn last_access_setting() {
        for (value, on) in [(None, true), (Some(0), true), (Some(2), true), (Some(0x8000_0002), true), (Some(1), false), (Some(3), false), (Some(0x8000_0001), false), (Some(0x8000_0003), false)] {
            assert_eq!(records_access(value), on, "{value:x?}");
        }
    }

    #[test]
    fn windows_items_are_offered_only_on_its_own_drive_and_never_by_default() {
        let win = env::var("SystemRoot").unwrap().chars().next().unwrap();
        assert!(system_items(win).iter().all(|i| i.risk == Risk::Ask) && !system_items(win).is_empty());
        assert!(system_items(if win.eq_ignore_ascii_case(&'Z') { 'Y' } else { 'Z' }).is_empty());
    }

    #[test]
    fn rule_paths_are_absolute() {
        // a missing env var must never turn into a relative path that wipes something in the current dir
        for i in rules() { for p in &i.paths { assert!(p.is_absolute(), "{}", p.display()); } }
    }

    #[test]
    fn manifest_round_trip() {
        let d = env::temp_dir().join("rs-du-test-manifest");
        let _ = fs::create_dir_all(&d);
        let m = d.join("manifest.tsv");
        save(&m, &[(5, r"C:\a".into(), r"C:\.rs-du-quarantine\5\1_a".into())]);
        assert_eq!(parse(&fs::read_to_string(&m).unwrap(), 'c'), vec![(5, PathBuf::from(r"C:\a"), PathBuf::from(r"C:\.rs-du-quarantine\5\1_a"))]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn manifest_rows_outside_the_quarantine_are_dropped() {
        let t = [r"C:\Windows\System32", r"C:\.rs-du-quarantine\..\Windows", r"D:\.rs-du-quarantine\1\a"].map(|q| format!("0\tC:\\x\t{q}")).join("\n");
        assert!(parse(&t, 'C').is_empty());
    }
}
