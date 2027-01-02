//! Tool and action catalog, default bindings, table parsing/formatting, and conflict checks.
use super::{MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, Shortcut, sc};
use crate::tr;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Search,
    Topbar,
    Explorer,
    TaskMgr,
    PhotoView,
    WizTree,
}

pub const TOOLS: [Tool; 6] = [Tool::Search, Tool::Topbar, Tool::Explorer, Tool::TaskMgr, Tool::PhotoView, Tool::WizTree];

pub(crate) fn program_file(rel: &str) -> PathBuf {
    PathBuf::from(crate::launch::program_files_dir()).join(rel)
}

pub(crate) fn pf(rel: &str) -> bool {
    program_file(rel).is_file()
}

fn user_bin(exe: &str) -> bool {
    std::env::var_os("LOCALAPPDATA").is_some_and(|p| PathBuf::from(p).join(r"plugin-launcher\bin").join(exe).is_file())
}

impl Tool {
    pub fn id(self) -> &'static str {
        match self {
            Tool::Search => "rust-search",
            Tool::Topbar => "topbar",
            Tool::Explorer => "rust-explorer",
            Tool::TaskMgr => "rtaskmgr-win32",
            Tool::PhotoView => "photoview",
            Tool::WizTree => "wiztree",
        }
    }
    pub fn from_id(s: &str) -> Option<Tool> {
        TOOLS.into_iter().find(|t| t.id().eq_ignore_ascii_case(s.trim()))
    }
    pub fn name(self) -> &'static str {
        match self {
            Tool::Search => tr!("common_lib.search_rust_search"),
            Tool::Topbar => tr!("common_lib.bar_and_desktop_topbar"),
            Tool::Explorer => tr!("common_lib.file_manager_rust_explorer"),
            Tool::TaskMgr => tr!("common_lib.task_manager_rtaskmgr"),
            Tool::PhotoView => tr!("common_lib.photo_viewer_photoview"),
            Tool::WizTree => tr!("common_lib.disk_analysis_wiztree"),
        }
    }
    pub fn glyph(self) -> &'static str {
        match self {
            Tool::Search => "\u{E721}",
            Tool::Topbar => "\u{E700}",
            Tool::Explorer => "\u{E8B7}",
            Tool::TaskMgr => "\u{E9D9}",
            Tool::PhotoView => "\u{E91B}",
            Tool::WizTree => "\u{EDA2}",
        }
    }
    /// COLORREF, the same as the installer's tiles.
    pub fn color(self) -> u32 {
        let c = |r: u32, g: u32, b: u32| r | g << 8 | b << 16;
        match self {
            Tool::Search => c(10, 132, 255),
            Tool::Topbar => c(94, 92, 230),
            Tool::Explorer => c(255, 159, 10),
            Tool::TaskMgr => c(48, 209, 88),
            Tool::PhotoView => c(255, 55, 95),
            Tool::WizTree => c(191, 90, 242),
        }
    }
    pub fn is_installed(self) -> bool {
        match self {
            Tool::Search => pf(r"rs-search\rs.exe") || pf(r"rs-search\rs-launcher.exe"),
            Tool::Topbar => pf(r"topbar\topbar.exe") || user_bin("topbar.exe") || !crate::proc::pids("topbar.exe").is_empty(),
            Tool::Explorer => pf(r"rust-explorer\rust-explorer.exe") || pf(r"winrust-files\rs-files.exe") || user_bin("rust-explorer.exe"),
            Tool::TaskMgr => pf(r"rtaskmgr\rtaskmgr-win32.exe"),
            Tool::PhotoView => pf(r"photoview\photoview.exe"),
            Tool::WizTree => {
                pf(r"winrust-disk\wiztree.exe")
                    || std::fs::read(program_file(r"wiztree\wiztree.exe"))
                        .is_ok_and(|b| b.windows(12).any(|w| w == b"WinRust Disk"))
            }
        }
    }
}

macro_rules! actions {
    ($( $v:ident, $id:literal, $tool:ident, $global:literal, ($m:expr, $k:expr), $label_key:literal; )*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(usize)]
        pub enum Action { $($v),* }
        pub const ALL: [Action; [$(Action::$v),*].len()] = [$(Action::$v),*];
        impl Action {
            pub fn id(self) -> &'static str { match self { $(Action::$v => $id),* } }
            pub fn tool(self) -> Tool { match self { $(Action::$v => Tool::$tool),* } }
            /// A system-wide hotkey (else it works in the program's window only).
            pub fn global(self) -> bool { match self { $(Action::$v => $global),* } }
            pub fn default(self) -> Shortcut { match self { $(Action::$v => sc($m, $k)),* } }
            pub fn label(self) -> &'static str { match self { $(Action::$v => tr!($label_key)),* } }
        }
    };
}

use {MOD_ALT as A, MOD_CONTROL as C, MOD_SHIFT as S, MOD_WIN as W};

actions! {
    SearchOpen, "search.open", Search, true, (A, 0x20), "common_lib.shortcut_search_open";
    SearchWinS, "search.win_s", Search, true, (W, 0x53), "common_lib.shortcut_search_win_s";
    SearchRun, "search.run", Search, true, (W, 0x52), "common_lib.shortcut_search_run";
    SearchUp, "search.up", Search, false, (C, 0x4B), "common_lib.shortcut_search_up";
    SearchDown, "search.down", Search, false, (C, 0x4A), "common_lib.shortcut_search_down";
    SearchMenu, "search.menu", Search, false, (S, 0x0D), "common_lib.shortcut_search_menu";
    SearchCopyPath, "search.copy_path", Search, false, (C | S, 0x43), "common_lib.shortcut_search_copy_path";
    SearchIndex, "search.index", Search, false, (C | S, 0x49), "common_lib.shortcut_search_index";
    ShellOpenFiles, "shell.open_files", Topbar, true, (W, 0x45), "common_lib.shortcut_shell_open_files";
    ShellShowDesktop, "shell.show_desktop", Topbar, true, (W, 0x44), "common_lib.shortcut_shell_show_desktop";
    ShellOpenSettings, "shell.open_settings", Topbar, true, (W, 0x49), "common_lib.shortcut_shell_open_settings";
    ShellOpenTerminal, "shell.open_terminal", Topbar, true, (W, 0x54), "common_lib.shortcut_shell_open_terminal";
    BarScreenshot, "topbar.screenshot", Topbar, true, (0, 0x2C), "common_lib.shortcut_topbar_screenshot";
    BarSnip, "topbar.snip", Topbar, true, (W | S, 0x53), "common_lib.shortcut_topbar_snip";
    BarPinClipboard, "topbar.pinclip", Topbar, true, (0, 0), "common_lib.shortcut_topbar_pinclip";
    BarPinsVisible, "topbar.pinsvisible", Topbar, true, (0, 0), "common_lib.shortcut_topbar_pinsvisible";
    BarPinsPass, "topbar.pinspass", Topbar, true, (0, 0), "common_lib.shortcut_topbar_pinspass";
    BarRecord, "topbar.record", Topbar, true, (W | S, 0x52), "common_lib.shortcut_topbar_record";
    BarClip, "topbar.clipboard", Topbar, true, (W, 0x56), "common_lib.shortcut_topbar_clipboard";
    BarEmoji, "topbar.emoji", Topbar, true, (W, 0xBE), "common_lib.shortcut_topbar_emoji";
    BarPowerMenu, "topbar.power_menu", Topbar, true, (W, 0x58), "common_lib.shortcut_topbar_power_menu";
    BarToggle, "topbar.toggle", Topbar, true, (0, 0), "common_lib.shortcut_topbar_toggle";
    BarTile, "topbar.tile", Topbar, true, (W | A, 0x54), "common_lib.shortcut_topbar_tile";
    BarAlwaysOnTop, "topbar.always_on_top", Topbar, true, (W | C, 0x54), "common_lib.shortcut_topbar_always_on_top";
    BarCloseWindow, "topbar.close_window", Topbar, true, (W, 0x51), "common_lib.shortcut_topbar_close_window";
    BarSnapLeft, "topbar.snap_left", Topbar, true, (W, 0x25), "common_lib.shortcut_topbar_snap_left";
    BarSnapRight, "topbar.snap_right", Topbar, true, (W, 0x27), "common_lib.shortcut_topbar_snap_right";
    BarSnapUp, "topbar.snap_up", Topbar, true, (W, 0x26), "common_lib.shortcut_topbar_snap_up";
    BarSnapDown, "topbar.snap_down", Topbar, true, (W, 0x28), "common_lib.shortcut_topbar_snap_down";
    BarMoveLeftMonitor, "topbar.move_monitor_left", Topbar, true, (W | S, 0x25), "common_lib.shortcut_topbar_move_monitor_left";
    BarMoveRightMonitor, "topbar.move_monitor_right", Topbar, true, (W | S, 0x27), "common_lib.shortcut_topbar_move_monitor_right";
    BarMinimizeAll, "topbar.minimize_all", Topbar, true, (W, 0x4D), "common_lib.shortcut_topbar_minimize_all";
    BarRestoreAll, "topbar.restore_all", Topbar, true, (W | S, 0x4D), "common_lib.shortcut_topbar_restore_all";
    BarMinimizeOthers, "topbar.minimize_others", Topbar, true, (W, 0x24), "common_lib.shortcut_topbar_minimize_others";
    BarHdr, "topbar.hdr", Topbar, true, (W | A, 0x42), "common_lib.shortcut_topbar_hdr";
    Desktop1, "shell.desktop_1", Topbar, true, (W | C, 0x31), "common_lib.shortcut_shell_desktop_1";
    Desktop2, "shell.desktop_2", Topbar, true, (W | C, 0x32), "common_lib.shortcut_shell_desktop_2";
    Desktop3, "shell.desktop_3", Topbar, true, (W | C, 0x33), "common_lib.shortcut_shell_desktop_3";
    DesktopPrev, "shell.desktop_prev", Topbar, true, (W, 0xC0), "common_lib.shortcut_shell_desktop_prev";
    TilerToggle, "tiler.toggle", Topbar, true, (W | A, 0x59), "common_lib.shortcut_tiler_toggle";
    TilerLayout, "tiler.layout", Topbar, true, (W | A, 0x20), "common_lib.shortcut_tiler_layout";
    TilerFloat, "tiler.float", Topbar, true, (W | A, 0x46), "common_lib.shortcut_tiler_float";
    TilerFocusLeft, "tiler.focus_left", Topbar, true, (W | A, 0x25), "common_lib.shortcut_tiler_focus_left";
    TilerFocusRight, "tiler.focus_right", Topbar, true, (W | A, 0x27), "common_lib.shortcut_tiler_focus_right";
    TilerFocusUp, "tiler.focus_up", Topbar, true, (W | A, 0x26), "common_lib.shortcut_tiler_focus_up";
    TilerFocusDown, "tiler.focus_down", Topbar, true, (W | A, 0x28), "common_lib.shortcut_tiler_focus_down";
    TilerMoveLeft, "tiler.move_left", Topbar, true, (W | A | S, 0x25), "common_lib.shortcut_tiler_move_left";
    TilerMoveRight, "tiler.move_right", Topbar, true, (W | A | S, 0x27), "common_lib.shortcut_tiler_move_right";
    TilerMoveUp, "tiler.move_up", Topbar, true, (W | A | S, 0x26), "common_lib.shortcut_tiler_move_up";
    TilerMoveDown, "tiler.move_down", Topbar, true, (W | A | S, 0x28), "common_lib.shortcut_tiler_move_down";
    TilerGapMore, "tiler.gap_more", Topbar, true, (W | A, 0xBB), "common_lib.shortcut_tiler_gap_more";
    TilerGapLess, "tiler.gap_less", Topbar, true, (W | A, 0xBD), "common_lib.shortcut_tiler_gap_less";
    TilerPromote, "tiler.promote", Topbar, true, (W | A, 0x0D), "common_lib.shortcut_tiler_promote";
    TilerWider, "tiler.wider", Topbar, true, (W | A, 0xDD), "common_lib.shortcut_tiler_wider";
    TilerNarrower, "tiler.narrower", Topbar, true, (W | A, 0xDB), "common_lib.shortcut_tiler_narrower";
    ExplorerNewTab, "explorer.new_tab", Explorer, false, (C, 0x54), "common_lib.shortcut_explorer_new_tab";
    ExplorerNewWindow, "explorer.new_window", Explorer, false, (0, 0), "common_lib.shortcut_explorer_new_window";
    ExplorerCloseTab, "explorer.close_tab", Explorer, false, (C, 0x57), "common_lib.shortcut_explorer_close_tab";
    ExplorerReopenTab, "explorer.reopen_tab", Explorer, false, (C | S, 0x54), "common_lib.shortcut_explorer_reopen_tab";
    ExplorerNextTab, "explorer.next_tab", Explorer, false, (C, 0x09), "common_lib.shortcut_explorer_next_tab";
    ExplorerNewFolder, "explorer.new_folder", Explorer, false, (C | S, 0x4E), "common_lib.shortcut_explorer_new_folder";
    ExplorerSearch, "explorer.search", Explorer, false, (C, 0x46), "common_lib.shortcut_explorer_search";
    ExplorerAddress, "explorer.address", Explorer, false, (C, 0x4C), "common_lib.shortcut_explorer_address";
    ExplorerToggleHidden, "explorer.toggle_hidden", Explorer, false, (C, 0x48), "common_lib.shortcut_explorer_toggle_hidden";
    ExplorerToggleView, "explorer.toggle_view", Explorer, false, (C, 0x4D), "common_lib.shortcut_explorer_toggle_view";
    ExplorerRename, "explorer.rename", Explorer, false, (0, 0x71), "common_lib.shortcut_explorer_rename";
    ExplorerDelete, "explorer.delete", Explorer, false, (0, 0x2E), "common_lib.shortcut_explorer_delete";
    ExplorerUndo, "explorer.undo", Explorer, false, (C, 0x5A), "common_lib.shortcut_explorer_undo";
    ExplorerRedo, "explorer.redo", Explorer, false, (C, 0x59), "common_lib.shortcut_explorer_redo";
    ExplorerCopyPath, "explorer.copy_path", Explorer, false, (C | S, 0x43), "common_lib.shortcut_explorer_copy_path";
    ExplorerPasteShortcut, "explorer.paste_shortcut", Explorer, false, (C | S, 0x56), "common_lib.shortcut_explorer_paste_shortcut";
    ExplorerRefresh, "explorer.refresh", Explorer, false, (0, 0x74), "common_lib.shortcut_explorer_refresh";
    ExplorerQuickLook, "explorer.quick_look", Explorer, false, (0, 0x20), "common_lib.shortcut_explorer_quick_look";
    ExplorerParent, "explorer.parent", Explorer, false, (0, 0x08), "common_lib.shortcut_explorer_parent";
    ExplorerBack, "explorer.back", Explorer, false, (A, 0x25), "common_lib.shortcut_explorer_back";
    ExplorerForward, "explorer.forward", Explorer, false, (A, 0x27), "common_lib.shortcut_explorer_forward";
    ExplorerProperties, "explorer.properties", Explorer, false, (A, 0x0D), "common_lib.shortcut_explorer_properties";
    ExplorerFullscreen, "explorer.fullscreen", Explorer, false, (0, 0x7A), "common_lib.shortcut_explorer_fullscreen";
    TaskmgrToggle, "taskmgr.toggle", TaskMgr, true, (C | A, 0x54), "common_lib.shortcut_taskmgr_toggle";
    TaskmgrSearch, "taskmgr.search", TaskMgr, false, (C, 0x46), "common_lib.shortcut_taskmgr_search";
    TaskmgrEndTask, "taskmgr.end_task", TaskMgr, false, (0, 0x2E), "common_lib.shortcut_taskmgr_end_task";
    TaskmgrRefresh, "taskmgr.refresh", TaskMgr, false, (0, 0x74), "common_lib.shortcut_taskmgr_refresh";
    PhotoNext, "photoview.next", PhotoView, false, (0, 0x27), "common_lib.shortcut_photoview_next";
    PhotoPrev, "photoview.prev", PhotoView, false, (0, 0x25), "common_lib.shortcut_photoview_prev";
    PhotoFirst, "photoview.first", PhotoView, false, (0, 0x24), "common_lib.shortcut_photoview_first";
    PhotoLast, "photoview.last", PhotoView, false, (0, 0x23), "common_lib.shortcut_photoview_last";
    PhotoActualSize, "photoview.actual_size", PhotoView, false, (0, 0x31), "common_lib.shortcut_photoview_actual_size";
    PhotoFit, "photoview.fit", PhotoView, false, (0, 0x46), "common_lib.shortcut_photoview_fit";
    PhotoRotateCw, "photoview.rotate_cw", PhotoView, false, (0, 0x52), "common_lib.shortcut_photoview_rotate_cw";
    PhotoRotateCcw, "photoview.rotate_ccw", PhotoView, false, (S, 0x52), "common_lib.shortcut_photoview_rotate_ccw";
    PhotoPrint, "photoview.print", PhotoView, false, (C, 0x50), "common_lib.shortcut_photoview_print";
    PhotoDelete, "photoview.delete", PhotoView, false, (0, 0x2E), "common_lib.shortcut_photoview_delete";
    DiskUp, "wiztree.up", WizTree, false, (0, 0x08), "common_lib.shortcut_wiztree_up";
    DiskRefresh, "wiztree.refresh", WizTree, false, (0, 0x74), "common_lib.shortcut_wiztree_refresh";
    DiskNextDrive, "wiztree.next_drive", WizTree, false, (0, 0x09), "common_lib.shortcut_wiztree_next_drive";
}

pub type Table = [Shortcut; ALL.len()];

pub fn defaults() -> Table {
    ALL.map(Action::default)
}

/// The defaults with the lines of `text` laid over them. Junk lines and impossible combinations are skipped.
pub fn parse_table(text: &str) -> Table {
    let mut t = defaults();
    for l in text.lines() {
        let l = l.trim().trim_start_matches('\u{FEFF}');
        if l.starts_with('#') {
            continue;
        }
        let Some((id, v)) = l.split_once('=') else { continue };
        if let Some(a) = ALL.into_iter().find(|a| a.id() == id.trim())
            && let Some(s) = Shortcut::parse(v, a.global()) {
                t[a as usize] = s;
            }
    }
    t
}

/// Commented reference of every shortcut, used when opening `shortcuts.txt` directly in an editor.
pub fn template_text(t: &Table) -> String {
    let mut out = String::from(
        "# WinRust keyboard shortcuts\n\
         # Remove the leading '#' on a line to set a shortcut, or set it to 'none' to disable.\n\
         # Example: search.open = Ctrl+Space\n",
    );
    for tool in TOOLS {
        out.push_str(&format!("\n# [{}]\n", tool.id()));
        for &act in &ALL {
            if act.tool() == tool {
                out.push_str(&format!("# {} = {}\n", act.id(), t[act as usize].format()));
            }
        }
    }
    out
}

/// Only what differs from the defaults.
pub fn format_table(t: &Table) -> String {
    ALL.into_iter().filter(|a| t[*a as usize] != a.default()).map(|a| format!("{} = {}\n", a.id(), t[a as usize].format())).collect()
}

/// The shortcut that `sc` for `act` would collide with: another one on the same key that can fire at the same time
/// (a global one, or one of the same program).
pub fn conflict_for(act: Action, s: Shortcut, t: &Table, only_installed: bool) -> Option<Action> {
    conflict_with(act, s, t, |tool| !only_installed || tool.is_installed())
}

/// The editor already knows which tools are installed. Painting must not probe the disk.
pub fn conflict_with(act: Action, s: Shortcut, t: &Table, include: impl Fn(Tool) -> bool) -> Option<Action> {
    if s.is_none() { return None; }
    ALL.into_iter().find(|&o| o != act && t[o as usize] == s && (act.global() || o.global() || act.tool() == o.tool()) && include(o.tool()))
}
