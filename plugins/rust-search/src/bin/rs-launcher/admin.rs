//! Run as administrator for a search result (#4578).
use crate::*;
use std::collections::VecDeque;
use std::sync::Mutex;
use winrust_common::apps;

pub(crate) const WM_ADMIN: u32 = WM_APP + 15;

/// Whether Apps folder entries can be elevated. Asking the shell takes tens of milliseconds, so a worker asks and
/// the answers are kept.
#[derive(Default)]
struct Probes {
    known: HashMap<String, bool>,
    queue: VecDeque<String>,
    busy: bool,
}

impl Probes {
    /// Replaces what is still to be asked with the unknown entries of `ids`, in their order.
    fn want(&mut self, ids: impl IntoIterator<Item = String>) {
        self.queue = ids.into_iter().filter(|id| !self.known.contains_key(id)).collect();
    }
    fn first(&mut self, id: &str) {
        if self.known.contains_key(id) { return; }
        self.queue.retain(|q| q != id);
        self.queue.push_front(id.to_string());
    }
}

static PROBES: Mutex<Option<Probes>> = Mutex::new(None);

fn probes<R>(f: impl FnOnce(&mut Probes) -> R) -> R {
    f(PROBES.lock().unwrap().get_or_insert_with(Probes::default))
}

/// The kept answer for the Apps folder entry `id`; None while it is not known.
pub(crate) fn known_admin(id: &str) -> Option<bool> {
    probes(|p| p.known.get(id).copied())
}

/// Asks about the Apps folder entries among the rows on screen, top first.
pub(crate) fn probe_results(h: HWND) {
    let ids: Vec<String> = st(|s| if s.run { vec![] } else { s.results.iter().filter_map(|r| apps::id_of(r)).map(str::to_string).collect() });
    if ids.is_empty() { return; }
    probes(|p| p.want(ids));
    start_probes(h);
}

/// Asks about `id` before the others.
pub(crate) fn probe_first(h: HWND, id: &str) {
    probes(|p| p.first(id));
    start_probes(h);
}

fn start_probes(h: HWND) {
    let start = probes(|p| !p.queue.is_empty() && !std::mem::replace(&mut p.busy, true));
    if !start { return; }
    let hw = h as isize;
    let spawned = std::thread::Builder::new().spawn(move || unsafe {
        let _com = ComStaGuard::enter();
        while let Some(id) = probes(|p| {
            let next = p.queue.pop_front();
            p.busy = next.is_some();
            next
        }) {
            let can = apps::can_run_as_admin(&id);
            probes(|p| p.known.insert(id, can));
            PostMessageW(hw as HWND, WM_ADMIN, 0, 0);
        }
    });
    if spawned.is_err() { probes(|p| p.busy = false); }
}

/// The menu of an Apps folder entry: open, optional elevation and path copying, add to Start, pin in search.
pub(crate) fn app_menu(admin: bool, copy: bool) -> Vec<usize> {
    let mut items = vec![0];
    if admin { items.push(1); }
    if copy { items.push(3); }
    items.extend([4, 5]);
    items
}

/// Adds the elevation item to an open menu that was shown before the answer came. The highlighted item stays the same.
fn offer_admin(m: &mut MenuSt) -> bool {
    let copy = m.items.contains(&3);
    if m.items != app_menu(false, copy) { return false; }
    m.items = app_menu(true, copy);
    m.len = m.items.len();
    if m.hot > 0 { m.hot += 1; }
    true
}

thread_local! {
    /// An elevation asked for before the entry's answer was known.
    static WAITING: RefCell<Option<(String, Instant)>> = const { RefCell::new(None) };
}

/// A probe answered: an open menu of an entry that can be elevated gets its item, and a waiting elevation goes on.
pub(crate) unsafe fn admin_probed(h: HWND) {
    let waiting = WAITING.with_borrow(|w| w.clone());
    if let Some((row, at)) = waiting && let Some(can) = apps::id_of(&row).and_then(known_admin) {
        WAITING.set(None);
        let still = st(|s| s.ta > 0.0 && !s.run && !s.stale && s.menu.is_none() && s.rename.is_none() && s.purge.is_none() && s.results.get(s.sel) == Some(&row));
        if can && still && at.elapsed() < std::time::Duration::from_secs(3) { return open_admin(h, &row); }
    }
    let grown = st(|s| {
        if s.run { return false; }
        let Some(m) = s.menu.as_mut() else { return false };
        let grown = apps::id_of(&m.path).and_then(known_admin) == Some(true) && offer_admin(m);
        if grown { s.th = target_height(s); }
        grown
    });
    if grown { start_anim(h); }
}

/// Starts the search result `p` as administrator. The UAC prompt of an Apps folder entry is waited for on a worker.
pub(crate) unsafe fn open_admin(h: HWND, p: &str) {
    AllowSetForegroundWindow(u32::MAX);
    hide(h);
    if let Some(id) = apps::id_of(p) {
        let name = apps::usage_name(p, apps::name_of);
        let id = id.to_string();
        std::thread::spawn(move || {
            if apps::run_as_admin(&id) && let Some(name) = name { winrust_common::usage::bump(&name); }
        });
        return;
    }
    if quick::split(p).is_none() {
        recent::remember(p);
    }
    ShellExecuteW(null_mut(), wide("runas").as_ptr(), wide(p).as_ptr(), null(), null(), SW_SHOWNORMAL);
}

/// Acts on an Enter whose rows are on screen.
pub(crate) unsafe fn enter_selected(h: HWND, how: Enter) {
    WAITING.set(None);
    match how {
        Enter::Open => open(h, false),
        Enter::Reveal => open(h, true),
        Enter::Admin => {
            let Some((row, run)) = st(|s| s.results.get(s.sel).filter(|_| s.rename.is_none()).map(|r| (r.clone(), s.run))) else { return };
            if run { run_selected(h, &row, true) } else { elevate(h, &row) }
        }
    }
}

#[derive(Debug, PartialEq)]
enum Target<'a> {
    App(&'a str),
    File(&'a str),
    Tool(&'static str),
}

/// What of a search row the elevation keys may start. Of the instant rows only the Windows tools: never a mod's command.
fn target(row: &str) -> Option<Target<'_>> {
    if let Some(id) = apps::id_of(row) { return Some(Target::App(id)); }
    if let Some((.., act)) = quick::split(row) {
        let cmd = act.strip_prefix("run:")?;
        return run::KNOWN.iter().map(|k| k.0).find(|&k| k == cmd).filter(|k| run::menu_len(k) > 1).map(Target::Tool);
    }
    run::can_admin(row).then_some(Target::File(row))
}

/// Elevates a search row when it can be; otherwise the card stays open.
unsafe fn elevate(h: HWND, row: &str) {
    match target(row) {
        Some(Target::App(id)) => match known_admin(id) {
            Some(true) => open_admin(h, row),
            Some(false) => {}
            None => {
                WAITING.set(Some((row.to_string(), Instant::now())));
                probe_first(h, id);
            }
        },
        Some(Target::File(p)) => open_admin(h, p),
        Some(Target::Tool(cmd)) => {
            let (file, args) = command_parts(cmd);
            if !run::can_admin(&file) { return; }
            AllowSetForegroundWindow(u32::MAX);
            hide(h);
            start_cmd(file, args, true, None);
        }
        None => {}
    }
}

/// The elevation keys while a menu is open: its elevation item, when it has one.
pub(crate) unsafe fn menu_admin(h: HWND) {
    let Some((row, run)) = st(|s| s.menu.as_ref().map(|m| (m.path.clone(), s.run))) else { return };
    if run { return run_menu(h, 1); }
    close_menu(h);
    elevate(h, &row);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_menu_offers_elevation_only_when_supported() {
        assert_eq!(app_menu(true, false), [0, 1, 4, 5]);
        assert_eq!(app_menu(false, false), [0, 4, 5]);
    }

    #[test]
    fn app_menu_offers_copy_as_path_only_when_a_path_resolves() {
        assert_eq!(app_menu(false, true), [0, 3, 4, 5]);
        assert_eq!(app_menu(true, true), [0, 1, 3, 4, 5]);
        assert_eq!(app_menu(false, false), [0, 4, 5]);
    }

    #[test]
    fn a_late_answer_keeps_the_highlighted_menu_item() {
        for (row, grown) in [
            (r"shell:AppsFolder\C:\Tools\x.exe", vec![0, 1, 3, 4, 5]),
            (r"shell:AppsFolder\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", vec![0, 1, 4, 5]),
        ] {
            let (items, _) = row_menu(false, row, None);
            let mut m = MenuSt { len: items.len(), items, x: 0, y: 0, hot: 1, path: row.to_string(), f: 1.0 };
            let hot_item = m.items[m.hot];
            assert!(offer_admin(&mut m));
            assert_eq!(m.items, grown);
            assert_eq!(m.len, grown.len());
            assert_eq!(m.items[m.hot], hot_item, "the highlighted item follows {row}");
            assert!(!offer_admin(&mut m), "once");
        }
    }

    #[test]
    fn offer_admin_rejects_a_file_menu() {
        let items: Vec<usize> = (0..menu_labels().len()).collect();
        let mut m = MenuSt { len: items.len(), items, x: 0, y: 0, hot: 0, path: String::new(), f: 1.0 };
        assert!(!offer_admin(&mut m));
    }

    #[test]
    fn elevation_keys_take_apps_programs_and_windows_tools() {
        let id = "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App";
        assert_eq!(target(&format!("{}{id}", apps::ROW_PREFIX)), Some(Target::App(id)));
        for p in [r"C:\Tools\x.exe", r"C:\Start Menu\Programs\x.lnk"] { assert_eq!(target(p), Some(Target::File(p))); }
        assert_eq!(target(r"C:\Docs\a.txt"), None);
        let instant = |act: &str| quick::row("t", "s", "g", act);
        assert_eq!(target(&instant("run:cmd")), Some(Target::Tool("cmd")));
        for act in ["run:ms-settings:", "run:my-mod.exe", "copy:4", "kill:12", "store"] { assert_eq!(target(&instant(act)), None, "{act}"); }
    }

    #[test]
    fn probes_skip_known_entries_and_put_the_asked_one_first() {
        let mut p = Probes::default();
        p.known.insert("a".into(), true);
        p.want(["a", "b", "c"].map(String::from));
        assert_eq!(p.queue, ["b", "c"]);
        p.first("c");
        p.first("a");
        assert_eq!(p.queue, ["c", "b"]);
    }
}
