use super::{store, *};
use std::cell::Cell;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Config {
    pub on: bool,
    pub persist: bool,
    pub pause: bool,
    pub mb: usize,
    pub generation: u64,
}
impl Default for Config {
    fn default() -> Self {
        Self { on: false, persist: true, pause: true, mb: 4, generation: 0 }
    }
}
impl Config {
    pub fn limit(self) -> usize {
        self.mb * 1024 * 1024
    }
    pub fn read(base: &Path) -> Self {
        let path = base.join("options");
        let Ok(raw) = fs::read_to_string(path) else { return Self::default() };
        let p: Vec<_> = raw.split_whitespace().collect();
        let [on, persist, pause, mb, generation] = p.as_slice() else { return Self::default() };
        let Ok(generation) = generation.parse::<u64>() else { return Self::default() };
        let Ok(mb @ (1 | 4 | 16)) = mb.parse::<usize>() else { return Self::default() };
        Self { on: *on == "1", persist: *persist == "1", pause: *pause == "1", mb, generation }
    }
}

thread_local! {
    static PREF: Cell<Option<Config>> = const { Cell::new(None) };
}
pub(super) fn config() -> Config {
    if let Some(cfg) = PREF.get() {
        return cfg;
    }
    let cfg = store::location().map_or_else(Config::default, |base| Config::read(&base));
    PREF.set(Some(cfg));
    cfg
}
pub(crate) fn enabled() -> bool {
    !desk() && config().on
}

pub(crate) unsafe fn add_menu(m: HMENU) {
    unsafe {
        let c = config();
        let sub = CreatePopupMenu();
        menu::item(
            sub,
            601,
            "\u{E9D9}",
            tr!("rust_explorer.enable"),
            c.on,
        );
        if c.on {
            menu::sep(sub);
            menu::item(
                sub,
                602,
                "\u{E74E}",
                tr!("rust_explorer.keep_cache_between_sessions"),
                c.persist,
            );
            menu::item(
                sub,
                603,
                "\u{E769}",
                tr!("rust_explorer.pause_when_disk_is_busy"),
                c.pause,
            );
            if c.persist {
                let limits = CreatePopupMenu();
                for (id, mb) in [(604, 1), (605, 4), (606, 16)] {
                    menu::item(
                        limits,
                        id,
                        "",
                        &format!(
                            "{mb} {}",
                            tr!("rust_explorer.mb")
                        ),
                        c.mb == mb,
                    );
                }
                menu::submenu(
                    sub,
                    "\u{EDA2}",
                    tr!("rust_explorer.disk_cache_limit"),
                    limits,
                );
            }
            menu::item(
                sub,
                607,
                "\u{E74D}",
                tr!("rust_explorer.clear_cache"),
                false,
            );
        }
        menu::submenu(
            m,
            "\u{E9D9}",
            tr!("rust_explorer.smart_folder_sizes"),
            sub,
        );
    }
}

pub(crate) fn changed(h: HWND, clear: bool) {
    let was = PREF.replace(None).is_some_and(|c| c.on);
    if !was && !enabled() {
        return;
    }
    cancel_dir_sizes();
    reset();
    if let Ok(mut map) = sizes().lock() {
        map.clear();
    }
    // A settings change must not leave a search, reset selected rows or
    // move another window's scroll position.
    if ui::searching() || !can_calc_folder_sizes(&cur_dir()) {
        return;
    }
    let list = ST.with_borrow_mut(|st| {
        for r in st.rows.iter_mut().chain(st.hidden.iter_mut().flatten()) {
            if r.dir && !r.hdr {
                r.size = SIZE_UNKNOWN;
            }
        }
        st.list
    });
    unsafe {
        ui::status_dirty(h);
        InvalidateRect(list, std::ptr::null(), 0);
    }
    details::refresh();
    if !clear {
        maybe_auto_calc_folder_sizes(h, &cur_dir());
    }
}

pub(crate) fn command(h: HWND, id: usize) {
    let Some(base) = store::location() else { return };
    let mut cfg = Config::read(&base);
    match id {
        601 => cfg.on = !cfg.on,
        602 => cfg.persist = !cfg.persist,
        603 => cfg.pause = !cfg.pause,
        604..=606 => cfg.mb = [1, 4, 16][id - 604],
        607 => (),
        _ => return,
    }
    let clear = id == 607 || !cfg.on || !cfg.persist;
    if clear {
        cfg.generation = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64;
    }
    if store::configure(&base, cfg, clear).is_err() {
        warn(
            h,
            tr!("rust_explorer.could_not_update_the_folder_size_cache_t"),
        );
        // A busy writer can reject the command before the options commit.
        if Config::read(&base) != cfg {
            return;
        }
    }
    changed(h, id == 607);
    let cls = w("RustExplorer");
    let mut other = std::ptr::null_mut();
    unsafe {
        loop {
            other = FindWindowExW(std::ptr::null_mut(), other, cls.as_ptr(), std::ptr::null());
            if other.is_null() {
                break;
            }
            if other != h {
                PostMessageW(other, wm::WM_SIZE_OPTIONS, (id == 607) as usize, 0);
            }
        }
    }
}

#[test]
fn renamed_smart_folder_cannot_seed_the_timestamp_cache() {
    let dir = std::env::temp_dir().join("rx-smart-rename-test");
    let path = dir.join("renamed");
    let mut rows = [Row { avail: 0, ntfs: 0, name: "renamed".into(), time: 12, display_date: None, dir: true, hdr: false, grp: 0, created: 0, duration: None, icon: -1, thumb: -1, size: SIZE_UNKNOWN }];
    PREF.set(Some(Config { on: true, ..Default::default() }));
    remember_size(&path, 12, 42);
    fill_known_sizes(&dir, &mut rows);
    assert_eq!(rows[0].size, SIZE_UNKNOWN);
    PREF.set(Some(Config::default()));
    remember_size(&path, 12, 42);
    fill_known_sizes(&dir, &mut rows);
    assert_eq!(rows[0].size, 42);
    sizes().lock().unwrap().remove(&path);
    PREF.set(None);
}

#[test]
fn menu_starts_off_then_exposes_controls() {
    unsafe {
        for on in [false, true] {
            PREF.set(Some(Config { on, ..Default::default() }));
            let m = CreatePopupMenu();
            add_menu(m);
            let sub = GetSubMenu(m, 0);
            assert!(!sub.is_null());
            assert_eq!(GetMenuItemID(sub, 0), 601);
            assert_eq!(GetMenuState(sub, 0, MF_BYPOSITION) & MF_CHECKED != 0, on);
            if on {
                assert_eq!(GetMenuItemID(sub, 2), 602);
                assert_eq!(GetMenuItemID(sub, 3), 603);
                assert_eq!(GetMenuItemCount(GetSubMenu(sub, 4)), 3);
                assert_eq!(GetMenuItemID(sub, 5), 607);
            } else {
                assert_eq!(GetMenuItemCount(sub), 1);
            }
            DestroyMenu(m);
        }
        PREF.set(None);
    }
}
