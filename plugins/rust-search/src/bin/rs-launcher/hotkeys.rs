use crate::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub(crate) const MOD_KEY0: i32 = 100;

pub(crate) static LAST_HOTKEY_SIG: std::sync::Mutex<Option<([u32; 3], bool)>> = std::sync::Mutex::new(None);

/// Another program had the search key at the last try.
static OPEN_TAKEN: AtomicBool = AtomicBool::new(false);

pub(crate) fn launcher_hotkey_sig(table: &winrust_common::shortcuts::Table, bar: bool) -> ([u32; 3], bool) {
    use winrust_common::shortcuts::Action;
    ([table[Action::SearchOpen as usize].pack(), table[Action::SearchRun as usize].pack(), table[Action::SearchWinS as usize].pack()], bar)
}

/// (Re)registers the configurable hotkeys (winrust_common::shortcuts): 1 search, 2 Run, 4 search again. Win+key ones are
/// left to topbar's keyboard hook while it runs (it posts the same WM_HOTKEY).
/// Returns `None` when the relevant shortcuts and topbar state are unchanged (unless `force`), else `Some(search_open_ok)`.
/// Unchanged, a search key that another program had is tried again.
pub(crate) unsafe fn sync_hotkeys(h: HWND, force: bool) -> Option<bool> {
    use winrust_common::shortcuts::{self as sc, Action};
    let bar = !FindWindowW(wide("topbar").as_ptr(), null()).is_null();
    let table = sc::snapshot();
    let sig = launcher_hotkey_sig(&table, bar);
    {
        let mut last = LAST_HOTKEY_SIG.lock().unwrap();
        if !force && *last == Some(sig) {
            let s = table[Action::SearchOpen as usize];
            if OPEN_TAKEN.load(Relaxed) && RegisterHotKey(h, 1, s.mods | MOD_NOREPEAT, s.vk) != 0 {
                OPEN_TAKEN.store(false, Relaxed);
            }
            return None;
        }
        *last = Some(sig);
    }
    let mut ok = true;
    for (id, a) in [(1, Action::SearchOpen), (2, Action::SearchRun), (4, Action::SearchWinS)] {
        UnregisterHotKey(h, id);
        let s = table[a as usize];
        if s.is_none() || (id != 1 && bar && s.mods & sc::MOD_WIN != 0) {
            continue;
        }
        if RegisterHotKey(h, id, s.mods | MOD_NOREPEAT, s.vk) == 0 && id == 1 {
            ok = false;
        }
    }
    OPEN_TAKEN.store(!ok, Relaxed);
    Some(ok)
}

/// Says that another program has the search key, without holding up the caller.
pub(crate) fn warn_key_taken() {
    let key = winrust_common::shortcuts::get(winrust_common::shortcuts::Action::SearchOpen).display();
    std::thread::spawn(move || {
        let text = winrust_common::trf!("rust_search.shortcut_is_already_in_use", key);
        unsafe { MessageBoxW(null_mut(), wide(&text).as_ptr(), wide(launcher_title()).as_ptr(), MB_ICONERROR) };
    });
}

pub(crate) unsafe fn reload_hotkeys(h: HWND) {
    winrust_common::shortcuts::reload();
    if sync_hotkeys(h, false) == Some(false) {
        warn_key_taken();
    }
    InvalidateRect(h, null(), 0); // hints show configurable shortcuts, not just the global hotkeys
}
pub(crate) unsafe fn load_mods(h: HWND) {
    use winrust_common::mods::Mod;
    // an elevated card would run a user-writable file as admin: mods only with normal rights
    if winrust_common::proc::elevated() {
        return;
    }
    let origins: HashMap<String, bool> = winrust_common::mods::origins().into_iter().collect();
    let checked = checked_map();
    let mut mods = winrust_common::mods::load_with(|file, text| match trust_of(file, text, &origins, &checked) {
        ModTrust::Refused => {
            report_refused(file);
            false
        }
        _ => {
            clear_refused(file);
            true
        }
    });
    load_scripts(&origins, &checked);
    // a script's hotkeys and commands join the list as "rhai:<script>:<h|c><n>" commands
    let scripts = st(|s| s.scripts.iter().map(|x| x.2.clone()).collect::<Vec<_>>());
    for (si, sc) in scripts.iter().enumerate() {
        let Some(sc) = sc else { continue };
        for (i, (combo, _)) in sc.hotkeys.iter().enumerate() {
            if let Some((m, vk)) = winrust_common::mods::combo(combo) {
                mods.push(Mod::Hotkey { mods: m, vk, cmd: format!("{}{si}:h{i}", quick::SCRIPT) });
            }
        }
        for (i, (name, _)) in sc.commands.iter().enumerate() {
            mods.push(Mod::Command { name: name.clone(), cmd: format!("{}{si}:c{i}", quick::SCRIPT) });
        }
    }
    let old = st(|s| s.mod_keys.len());
    for i in 0..old {
        UnregisterHotKey(h, MOD_KEY0 + i as i32);
    }
    let mut keys = vec![];
    for m in &mods {
        if let Mod::Hotkey { mods, vk, cmd } = m {
            if RegisterHotKey(h, MOD_KEY0 + keys.len() as i32, mods | MOD_NOREPEAT, *vk) != 0 {
                keys.push(cmd.clone());
            } // taken by another program: skipped
        }
    }
    st(|s| (s.mods, s.mod_keys) = (mods, keys));
    mods_rt::reset(h);
}

/// The script mods, loaded again only when a file is new or changed (loading runs the script's top level). A script that
/// fails to load says why once, and stays out until it is edited.
pub(crate) unsafe fn load_scripts(origins: &HashMap<String, bool>, checked: &HashMap<String, String>) {
    let Some(d) = winrust_common::mods::dir() else { return };
    let mut files: Vec<(std::path::PathBuf, std::time::SystemTime)> = fs::read_dir(&d).into_iter().flatten().flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("rhai")))
        .filter_map(|e| {
            let p = e.path();
            let mut t = e.metadata().ok()?.modified().ok()?;
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                let ini = d.join("settings").join(format!("{stem}.ini"));
                if let Ok(it) = fs::metadata(&ini).and_then(|m| m.modified()) {
                    if it > t {
                        t = it;
                    }
                }
            }
            Some((p, t))
        })
        .collect();
    files.sort();
    let old = st(|s| std::mem::take(&mut s.scripts));
    let mut out = vec![];
    for (p, t) in files {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let text = match fs::read_to_string(&p) {
            Ok(t) => t,
            Err(e) => {
                note(&winrust_common::trf!("rust_search.the_mod_did_not_load", p.display(), e = e.to_string()), MB_ICONERROR);
                out.push((p, t, None));
                continue;
            }
        };
        if trust_of(&name, &text, origins, checked) == ModTrust::Refused {
            report_refused(&name);
            out.push((p, t, None));
            continue;
        }
        clear_refused(&name);
        if let Some(keep) = old.iter().find(|o| o.0 == p && o.1 == t) {
            out.push(keep.clone());
            continue;
        }
        let ctx = script::Ctx { name: p.file_stem().unwrap_or_default().to_string_lossy().into_owned(), dir: d.clone() };
        match script::load(&text, std::sync::Arc::new(script_host::WinHost), ctx) {
            Ok(sc) => out.push((p, t, Some(std::sync::Arc::new(sc)))),
            Err(e) => {
                note(&winrust_common::trf!("rust_search.the_mod_did_not_load", p.display(), e = e), MB_ICONERROR);
                out.push((p, t, None));
            }
        }
    }
    st(|s| s.scripts = out);
}

