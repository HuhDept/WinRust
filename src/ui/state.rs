//! Ids, selection, dual-view state and the progress shared with the install thread.
use super::*;
use std::cell::RefCell;

// clickable things
pub(crate) const ID_MAIN: usize = 0; // the primary button of the page
pub(crate) const ID_ROLLBACK: usize = 1;
pub(crate) const ID_OK: usize = 2;
pub(crate) const ID_CANCEL: usize = 3;
pub(crate) const ID_SWITCH: usize = 4;
pub(crate) const ID_SWITCH2: usize = 5;
pub(crate) const ID_LANG: usize = 6;
pub(crate) const ID_UPDATE: usize = 9; // "update available" link in the footer
pub(crate) const ID_BACK: usize = 10;
pub(crate) const ID_TRY: usize = 13; // taskbar trial on the first page, only when selected and nothing installed
pub(crate) const ID_UPD_PAGE: usize = 15; // "Update" picks among the installed components (#539)
pub(crate) const ID_SHORTCUTS: usize = 16; // opens rust-shortcuts.exe when installed
pub(crate) const ID_DEFAULT_APPS: usize = 17; // done page: opens Default apps for WinRust Notepad
pub(crate) const ID_VIEW_DESK: usize = 18;
pub(crate) const ID_VIEW_LIST: usize = 19;
pub(crate) const ID_POP_CLOSE: usize = 20;
pub(crate) const ID_POP_SETTINGS: usize = 21;
pub(crate) const ID_POP_BODY: usize = 22;
pub(crate) const ID_PRESET: usize = 30; // + 0..3: quick presets
pub(crate) const ID_GEAR: usize = 50; // + plugin index: its settings panel
pub(crate) const ID_HELP: usize = 70; // + plugin index: `?` details popover on Desktop view
pub(crate) const ID_CHECK: usize = 100; // + plugin index: toggles the component
pub(crate) const ID_LIST_EXPAND: usize = 130; // + plugin index: expands/collapses a row in List view
pub(crate) const STARTING: usize = usize::MAX - 1; // JOB before apply() picks its first step

pub(crate) const HEAD: u32 = rgb(13, 27, 42); // footer, top strip and title bar
pub(crate) const ON_ACCENT: u32 = rgb(255, 255, 255); // text and ticks on the accent colour
pub(crate) const AMBER_RISK: u32 = rgb(201, 148, 62); // subtle 3 px left stripe for reversible replacements
pub(crate) const RUST_PERM: u32 = rgb(158, 69, 53); // subtle 3 px left stripe for permanent removal (`purge`)

thread_local! {
    pub(crate) static PAGE: Cell<u8> = const { Cell::new(0) }; // 0 choosing, 2 working, 3 done
    pub(crate) static REMOVING_ALL: Cell<bool> = const { Cell::new(false) }; // the job is "remove WinRust"
    pub(crate) static UPD_ONLY: Cell<bool> = const { Cell::new(false) }; // picks components to update (#539)
    pub(crate) static VIEW_MODE: Cell<ViewMode> = const { Cell::new(ViewMode::Desktop) };
    pub(crate) static INFO_OPEN: Cell<Option<usize>> = const { Cell::new(None) }; // Desktop `?` popover
    pub(crate) static LIST_SCROLL: Cell<i32> = const { Cell::new(0) };
    pub(crate) static LIST_DRAG: Cell<Option<i32>> = const { Cell::new(None) }; // scrollbar thumb grab offset
    pub(crate) static LIST_EXPANDED: RefCell<[bool; PLUGINS.len()]> = const { RefCell::new([false; PLUGINS.len()]) };
    pub(crate) static LTSC_NOTE: Cell<bool> = const { Cell::new(false) };
}
/// Ticks of the "update selected" mode, apart from SELECTED: leaving the mode keeps the install / remove choice as it was.
pub(crate) static PICK: [std::sync::atomic::AtomicBool; PLUGINS.len()] = [const { std::sync::atomic::AtomicBool::new(false) }; PLUGINS.len()];

pub(crate) fn open_update_page() {
    UPD_ONLY.set(true);
    INFO_OPEN.set(None);
    LTSC_NOTE.set(false);
    updatable().for_each(|i| PICK[i].store(STALE[i].load(Relaxed), Relaxed));
    MSG.lock().unwrap().0.clear();
    PAGE.set(0);
    HOVER.set(None);
}

pub(crate) fn updatable() -> impl Iterator<Item = usize> {
    rows().filter(|&i| PLUGINS[i].group != CLEANUP && INSTALLED[i].load(Relaxed))
}

pub(crate) fn any_stale() -> bool {
    updatable().any(|i| STALE[i].load(Relaxed))
}

pub(crate) fn picked() -> Vec<usize> {
    updatable().filter(|&i| STALE[i].load(Relaxed) && PICK[i].load(Relaxed)).collect()
}

pub(crate) static RESULTS: Mutex<Vec<(usize, bool, Option<String>)>> = Mutex::new(Vec::new());

pub(crate) fn ready() -> impl Iterator<Item = usize> {
    (0..PLUGINS.len()).filter(|&i| PLUGINS[i].actions.is_some() && PLUGINS[i].bulk)
}

pub(crate) fn extras() -> impl Iterator<Item = usize> {
    (0..PLUGINS.len()).filter(|&i| PLUGINS[i].actions.is_some() && !PLUGINS[i].bulk)
}

pub(crate) fn rows() -> impl Iterator<Item = usize> {
    ready().chain(extras())
}

/// The selected taskbar component, if the non-installing trial may be offered.
pub(crate) fn trial_component(updating: bool) -> Option<usize> {
    let i = rows().find(|&i| PLUGINS[i].name == "topbar")?;
    can_try_taskbar(updating, rows().any(|i| INSTALLED[i].load(Relaxed)), SELECTED[i].load(Relaxed)).then_some(i)
}

pub(crate) fn diff() -> (Vec<usize>, Vec<usize>) {
    let list: Vec<usize> = rows().collect();
    let (rm, mut add) = plan(&list, |i| INSTALLED[i].load(Relaxed), |i| SELECTED[i].load(Relaxed));
    if wt_action() == WtAction::Reconfigure
        && let Some(wt) = wt_index()
            && !add.contains(&wt) && !rm.contains(&wt) {
                add.push(wt);
            }
    (rm, add)
}

/// Summary of the currently selected components (apps / reversible replacements / permanent).
pub(crate) fn current_summary() -> Summary {
    summarize(rows().filter(|&i| SELECTED[i].load(Relaxed)).map(|i| PLUGINS[i].name))
}

/// Which quick preset matches the current selection (if any).
pub(crate) fn current_preset() -> Option<Preset> {
    active_preset(rows().filter(|&i| SELECTED[i].load(Relaxed)).map(|i| PLUGINS[i].name))
}

static WT_UI: Mutex<WtUiState> = Mutex::new(WtUiState::empty());

pub(crate) fn wt_index() -> Option<usize> {
    PLUGINS.iter().position(|p| p.name == "wintools")
}

pub(crate) fn wt_selected() -> winrust_common::wintools::WtSelection {
    WT_UI.lock().unwrap().selected
}

pub(crate) fn wt_action() -> WtAction {
    WT_UI.lock().unwrap().action()
}

pub(crate) fn wt_sync_installed_from_disk() {
    let installed = wt_index().is_some_and(|i| INSTALLED[i].load(Relaxed));
    let saved = wt_installed_selection();
    WT_UI.lock().unwrap().refresh_installed(installed, saved);
}

pub(crate) fn wt_toggle_bundle() -> bool {
    let on = WT_UI.lock().unwrap().toggle_bundle();
    if let Some(wt) = wt_index() {
        SELECTED[wt].store(on, Relaxed);
    }
    on
}

pub(crate) fn wt_set_checked(on: bool) -> bool {
    let now = WT_UI.lock().unwrap().set_checked(on);
    if let Some(wt) = wt_index() {
        SELECTED[wt].store(now, Relaxed);
    }
    now
}

pub(crate) fn wt_toggle_tool(tool: winrust_common::wintools::WtTool) -> bool {
    let on = WT_UI.lock().unwrap().toggle_tool(tool);
    if let Some(wt) = wt_index() {
        SELECTED[wt].store(on, Relaxed);
    }
    on
}

pub(crate) fn wt_toggle_all() -> bool {
    let mut g = WT_UI.lock().unwrap();
    let on = if g.selected.is_all() { g.clear_all() } else { g.select_all() };
    drop(g);
    if let Some(wt) = wt_index() {
        SELECTED[wt].store(on, Relaxed);
    }
    on
}

/// Apply one of the quick presets cleanly (respecting an already-installed locked `purge` and syncing `wintools`).
pub(crate) fn apply_preset(preset: Preset) {
    MSG.lock().unwrap().0.clear();
    INFO_OPEN.set(None);
    for i in rows() {
        if locked(i) {
            continue;
        }
        let want = preset_includes(preset, PLUGINS[i].name);
        if PLUGINS[i].name == "wintools" {
            wt_set_checked(want);
        } else {
            SELECTED[i].store(want, Relaxed);
        }
    }
    LTSC_NOTE.set(preset == Preset::Ltsc);
}

pub(crate) fn toggle_list_expand(i: usize) {
    LIST_EXPANDED.with_borrow_mut(|arr| arr[i] = !arr[i]);
}

pub(crate) fn is_list_expanded(i: usize) -> bool {
    LIST_EXPANDED.with_borrow(|arr| arr[i])
}

pub(crate) fn reset_selection() {
    UPD_ONLY.set(false);
    INFO_OPEN.set(None);
    LTSC_NOTE.set(false);
    PICK.iter().for_each(|p| p.store(false, Relaxed));
    let fresh = !rows().any(|i| INSTALLED[i].load(Relaxed));
    for i in rows() {
        SELECTED[i].store(preselected(PLUGINS[i].name, INSTALLED[i].load(Relaxed), fresh), Relaxed);
    }
    if let Some(wt) = wt_index() {
        let on_disk = INSTALLED[wt].load(Relaxed);
        let st = WtUiState::init(on_disk, wt_installed_selection());
        SELECTED[wt].store(st.bundle_checked(), Relaxed);
        *WT_UI.lock().unwrap() = st;
    }
}

pub(crate) static STEPS: Mutex<Vec<(usize, bool)>> = Mutex::new(Vec::new());
