//! The dock at the bottom of the screen: pinned apps and the apps with open windows, one icon per app. A dot under an
//! icon marks an app with windows, a wider bar the app in front.
//!
//! This file is pure and tested: which icons there are, what a click does, where everything goes and what is drawn.
//! Reading windows, icons and starting apps is in `dockwin.rs`.

use crate::layout::Bounds;
use crate::scene::{Item, Paint, Scene};

/// A pinned app from `veloce.toml`: an exe name (`msedge.exe`, found through the App Paths), a full exe path, or a
/// Store app's id (`Microsoft.WindowsTerminal_8wekyb3d8bbwe!App`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    /// What the user wrote.
    pub spec: String,
    /// Windows of this exe (lower-case file name) belong to the pin; empty for a Store app id.
    pub exe: String,
}

impl Pin {
    pub fn new(spec: &str) -> Pin {
        let spec = spec.trim().to_string();
        let exe = if is_app_id(&spec) { String::new() } else { exe_key(&spec) };
        Pin { spec, exe }
    }

    pub fn is_app_id(&self) -> bool {
        is_app_id(&self.spec)
    }
}

/// WinRust's own programs, by the names a pin may use, and where the installer puts them under Program Files.
/// `explorer.exe` and `taskmgr.exe` are in the list too: with WinRust's file manager or task manager installed, the
/// pin opens that one, and its windows gather under the pin.
const WINRUST_APPS: &[(&[&str], &str)] = &[
    (&["winrust:files", "winrust:explorer", "explorer.exe"], r"rust-explorer\rust-explorer.exe"),
    (&["winrust:taskmgr", "taskmgr.exe"], r"rtaskmgr\rtaskmgr-win32.exe"),
    (&["winrust:settings"], r"rust-settings\rust-settings.exe"),
    (&["winrust:search"], r"rs-search\rs-launcher.exe"),
    (&["winrust:disk"], r"wiztree\wiztree.exe"),
    (&["winrust:photos"], r"photoview\photoview.exe"),
];

/// What a pin from the settings stands for: a WinRust program when it names one that is there (`exists` says whether
/// a path is a file), the pin as written otherwise. A WinRust program is looked for where the installer puts it, then
/// next to veloce's own exe (`own_dir`: a build of the repository puts every program in one `target` folder). A
/// `winrust:` name whose program is nowhere is dropped.
pub fn resolve_pin(spec: &str, program_files: &str, own_dir: Option<&str>, exists: impl Fn(&str) -> bool) -> Option<String> {
    let spec = spec.trim();
    let lower = spec.to_lowercase();
    if let Some((_, rel)) = WINRUST_APPS.iter().find(|(names, _)| names.contains(&lower.as_str())) {
        let installed = format!(r"{}\{rel}", program_files.trim_end_matches('\\'));
        let file = rel.rsplit('\\').next().unwrap_or(rel);
        let built = own_dir.map(|d| format!(r"{}\{file}", d.trim_end_matches('\\')));
        if let Some(path) = std::iter::once(installed).chain(built).find(|p| exists(p)) {
            return Some(path);
        }
    }
    if spec.is_empty() || lower.starts_with("winrust:") {
        return None;
    }
    Some(spec.to_string())
}

/// A Store app id has a `!` between the package family and the app (`Family!App`).
fn is_app_id(spec: &str) -> bool {
    spec.contains('!') && !spec.contains('\\')
}

/// The lower-case file name of an exe path: what windows are grouped by.
pub fn exe_key(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).trim().to_lowercase()
}

/// A program veloce just started: its first new window is brought to the front. Started from an elevated veloce,
/// Windows does not let the new window come to the front by itself, so it opened behind the one in front.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    /// The exe's file name in lower case; None when the target is not an exe (a shortcut, a Store app, a file).
    pub exe: Option<String>,
    /// The windows open before the start.
    pub before: Vec<isize>,
}

impl Expected {
    pub fn new(target: &str, before: Vec<isize>) -> Expected {
        let target = target.trim().trim_matches('"');
        let exe = Some(exe_key(target)).filter(|k| k.ends_with(".exe"));
        Expected { exe, before }
    }

    /// The new window that answers the start, newest first.
    pub fn window(&self, wins: &[Win]) -> Option<isize> {
        wins.iter()
            .rev()
            .filter(|w| !self.before.contains(&w.hwnd))
            .find(|w| self.exe.as_ref().is_none_or(|e| exe_key(&w.path) == *e))
            .map(|w| w.hwnd)
    }
}

/// An open window that belongs on the dock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Win {
    pub hwnd: isize,
    /// Full path of its exe ("" when the process cannot be read).
    pub path: String,
    /// A Store app's id ("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"), "" for any other program. A Store app's
    /// windows are grouped by it: many of them belong to ApplicationFrameHost.exe, whatever the app.
    pub app: String,
}

impl Win {
    /// What the window is grouped by.
    fn key(&self) -> String {
        if self.app.is_empty() { exe_key(&self.path) } else { format!("id:{}", self.app.to_lowercase()) }
    }
}

/// Whether a window of `path` may belong to a Store app: its exe is the frame host or lives under WindowsApps.
/// Only for those is the app id looked up (other programs may set one of their own, which must not split a pin).
pub fn maybe_store(path: &str) -> bool {
    let l = path.to_ascii_lowercase();
    l.contains(r"\windowsapps\") || exe_key(&l) == "applicationframehost.exe"
}

/// One icon on the dock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DockItem {
    /// Index in the pins, for a pinned app.
    pub pin: Option<usize>,
    /// Its open windows, most recently seen in front first, as listed.
    pub windows: Vec<isize>,
    /// What the icon is read from: an exe path, or a pin's spec when the app is not running.
    pub icon: String,
}

/// The pins in their order, then every other app with windows, in the order its first window was listed. Windows of
/// one exe, or of one Store app, share an icon; a window whose exe is unknown gets one of its own.
pub fn items(pins: &[Pin], wins: &[Win]) -> Vec<DockItem> {
    let mut out: Vec<DockItem> =
        pins.iter().enumerate().map(|(i, p)| DockItem { pin: Some(i), windows: Vec::new(), icon: p.spec.clone() }).collect();
    let mut keys: Vec<String> =
        pins.iter().map(|p| if p.is_app_id() { format!("id:{}", p.spec.to_lowercase()) } else { p.exe.clone() }).collect();
    for w in wins {
        let key = w.key();
        let at = if key.is_empty() { None } else { keys.iter().position(|k| *k == key) };
        match at {
            Some(i) => {
                if out[i].windows.is_empty() && !w.path.is_empty() && w.app.is_empty() {
                    // A running pin's icon comes from the very exe that runs (a Store app keeps its logo).
                    out[i].icon = w.path.clone();
                }
                out[i].windows.push(w.hwnd);
            }
            None => {
                // a Store app's icon is its logo, read through its id
                let icon = if w.app.is_empty() { w.path.clone() } else { w.app.clone() };
                out.push(DockItem { pin: None, windows: vec![w.hwnd], icon });
                keys.push(key);
            }
        }
    }
    out
}

/// What a click on an icon does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// Start the pinned app.
    Launch(usize),
    /// Bring this window to the front (restoring it when minimized).
    Activate(isize),
    /// The app's only window is in front: minimize it, as the taskbar does.
    Minimize(isize),
}

/// No windows: start it. One of its windows in front: with one window minimize it, with more go to the next one.
/// Otherwise bring its first window to the front.
pub fn click(item: &DockItem, foreground: isize) -> Option<Click> {
    if item.windows.is_empty() {
        return item.pin.map(Click::Launch);
    }
    match item.windows.iter().position(|&w| w == foreground) {
        Some(_) if item.windows.len() == 1 => Some(Click::Minimize(foreground)),
        Some(i) => Some(Click::Activate(item.windows[(i + 1) % item.windows.len()])),
        None => Some(Click::Activate(item.windows[0])),
    }
}

/// Which of an app's `windows` is the one in front, given the foreground window `fg`, its root owner `root`, and the
/// process ids (`fg_pid`, and `pids` of `windows`). A dialog or popup of the app in front, or a window of the app the
/// dock does not list, still counts as the app being in front, so a second click minimizes instead of activating
/// again. `fg` itself when none of them matches.
pub fn foreground_of(windows: &[isize], pids: &[u32], fg: isize, root: isize, fg_pid: u32) -> isize {
    if windows.contains(&fg) {
        return fg;
    }
    if windows.contains(&root) {
        return root;
    }
    match windows.iter().zip(pids).find(|&(_, &p)| p != 0 && p == fg_pid) {
        Some((&w, _)) => w,
        None => fg,
    }
}

/// Sizes of the dock in pixels (already scaled).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockMetrics {
    pub icon: f32,
    /// Room around each icon inside its hover cell.
    pub pad: f32,
    pub gap: f32,
    /// From the screen's bottom edge to the dock.
    pub margin: f32,
    pub radius: f32,
    pub border: f32,
}

impl DockMetrics {
    pub fn new(icon_size: f32, scale: f32, radius: f32, border: f32) -> DockMetrics {
        DockMetrics {
            icon: (icon_size * scale).round(),
            pad: (8.0 * scale).round(),
            gap: (4.0 * scale).round(),
            margin: (8.0 * scale).round(),
            radius: radius * scale,
            border: border * scale,
        }
    }

    fn cell(&self) -> f32 {
        self.icon + 2.0 * self.pad
    }

    /// The dock's height.
    pub fn height(&self) -> f32 {
        self.cell() + 2.0 * self.pad
    }

    /// How much of the screen's bottom the dock keeps for itself: its height and the margin under it.
    pub fn reserved(&self) -> i32 {
        (self.height() + self.margin).ceil() as i32
    }
}

/// Where the dock goes on a monitor `width` x `height` (its own pixels), and its icon cells inside the dock window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DockLayout {
    /// The dock window on the monitor.
    pub frame: Bounds,
    /// Icon cells in the dock window's own coordinates.
    pub cells: Vec<Bounds>,
}

impl DockLayout {
    pub fn cell_at(&self, x: f32, y: f32) -> Option<usize> {
        self.cells.iter().position(|c| x >= c.x && x < c.right() && y >= c.y && y < c.bottom())
    }
}

/// `n` icons centered at the bottom of the monitor. An empty dock still has the size of one cell, so it does not vanish.
pub fn layout(n: usize, m: &DockMetrics, width: f32, height: f32) -> DockLayout {
    let cell = m.cell();
    let slots = n.max(1) as f32;
    let w = 2.0 * m.pad + slots * cell + (slots - 1.0) * m.gap;
    let h = m.height();
    let frame = Bounds { x: ((width - w) / 2.0).round(), y: (height - m.margin - h).round(), w: w.round(), h: h.round() };
    let cells = (0..n).map(|i| Bounds { x: m.pad + i as f32 * (cell + m.gap), y: m.pad, w: cell, h: cell }).collect();
    DockLayout { frame, cells }
}

/// What one icon looks like right now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IconState {
    /// The image to draw (see `Item::Image`); 0 = none loaded yet.
    pub image: u64,
    pub running: bool,
    /// One of its windows is in front.
    pub active: bool,
    /// Hover shade, 0..1.
    pub hover: f32,
    pub pressed: bool,
}

/// The dock: a rounded surface with a hairline border, a cell per icon with its hover shade, the icon, and under a
/// running app a dot (a short bar for the app in front).
pub fn dock_scene(l: &DockLayout, icons: &[IconState], m: &DockMetrics) -> Scene {
    let mut s = Scene { width: l.frame.w, height: l.frame.h, ..Default::default() };
    let all = Bounds { x: 0.0, y: 0.0, w: l.frame.w, h: l.frame.h };
    s.items.push(Item::Fill { bounds: all, radius: m.radius, paint: Paint::Surface, alpha: 1.0 });
    if m.border > 0.0 {
        let (bounds, radius) = crate::scene::inset_stroke(all, m.radius, m.border);
        s.items.push(Item::Stroke { bounds, radius, paint: Paint::Border, width: m.border });
    }
    let cell_radius = (m.radius - m.pad / 2.0).max(m.pad);
    for (c, st) in l.cells.iter().zip(icons) {
        if st.pressed {
            s.items.push(Item::Fill { bounds: *c, radius: cell_radius, paint: Paint::Active, alpha: 1.0 });
        } else if st.hover > 0.0 {
            s.items.push(Item::Fill { bounds: *c, radius: cell_radius, paint: Paint::Hover, alpha: st.hover });
        }
        if st.image != 0 {
            let icon = Bounds { x: c.x + m.pad, y: c.y + m.pad, w: m.icon, h: m.icon };
            s.items.push(Item::Image { bounds: icon, image: st.image });
        }
        if st.running {
            let r = (m.pad / 4.0).max(1.5);
            let cy = c.bottom() + (m.pad / 2.0).min(r * 2.0);
            if st.active {
                let w = m.icon / 3.0;
                let bar = Bounds { x: c.x + (c.w - w) / 2.0, y: cy - r, w, h: 2.0 * r };
                s.items.push(Item::Fill { bounds: bar, radius: r, paint: Paint::Accent, alpha: 1.0 });
            } else {
                s.items.push(Item::Circle { cx: c.x + c.w / 2.0, cy, r, paint: Paint::Muted });
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(hwnd: isize, path: &str) -> Win {
        Win { hwnd, path: path.into(), app: String::new() }
    }

    fn store(hwnd: isize, path: &str, app: &str) -> Win {
        Win { hwnd, path: path.into(), app: app.into() }
    }

    #[test]
    fn a_store_app_s_windows_gather_under_its_pin_by_app_id() {
        let frame = r"C:\Windows\System32\ApplicationFrameHost.exe";
        let term = r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal_1.21.0.0_x64__8wekyb3d8bbwe\WindowsTerminal.exe";
        let pins = [Pin::new("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App")];
        let wins = [
            store(1, term, "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"),
            store(2, frame, "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            store(3, frame, "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"),
            store(4, term, "microsoft.windowsterminal_8wekyb3d8bbwe!app"),
        ];
        let it = items(&pins, &wins);
        assert_eq!(it.len(), 3, "the frame host's windows are two apps, not one");
        assert_eq!(it[0].windows, vec![1, 4]);
        assert_eq!(it[0].icon, "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "a running Store pin keeps its logo");
        assert_eq!((it[1].pin, it[1].icon.as_str()), (None, "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"));
        assert_eq!(it[2].windows, vec![3]);
    }

    #[test]
    fn only_store_programs_are_asked_for_an_app_id() {
        assert!(maybe_store(r"C:\Windows\System32\ApplicationFrameHost.exe"));
        assert!(maybe_store(r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal_1_x64__8we\WindowsTerminal.exe"));
        assert!(!maybe_store(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"));
        assert!(!maybe_store(""));
    }

    #[test]
    fn a_started_program_s_new_window_is_found() {
        let e = Expected::new(r#""C:\Program Files\Edge\msedge.exe""#, vec![1, 2]);
        assert_eq!(e.exe.as_deref(), Some("msedge.exe"));
        assert_eq!(e.window(&[win(1, r"C:\Edge\msedge.exe"), win(2, r"C:\w\wt.exe")]), None);
        assert_eq!(e.window(&[win(1, r"C:\Edge\msedge.exe"), win(3, r"C:\w\wt.exe")]), None);
        assert_eq!(e.window(&[win(3, r"C:\w\wt.exe"), win(4, r"C:\Edge\MSEDGE.EXE")]), Some(4));
        // not an exe: any new window
        let e = Expected::new(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", vec![1]);
        assert_eq!(e.exe, None);
        assert_eq!(e.window(&[win(1, ""), win(5, r"C:\calc.exe")]), Some(5));
    }

    #[test]
    fn a_pin_is_an_exe_or_a_store_app() {
        assert_eq!(Pin::new("msedge.exe").exe, "msedge.exe");
        assert_eq!(Pin::new(r"C:\Program Files\App\App.EXE").exe, "app.exe");
        let store = Pin::new("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App");
        assert!(store.is_app_id());
        assert_eq!(store.exe, "");
    }

    #[test]
    fn windows_join_their_pin_and_others_get_an_icon_each_app() {
        let pins = [Pin::new("explorer.exe"), Pin::new("msedge.exe")];
        let wins = [
            win(1, r"C:\Program Files\Code\Code.exe"),
            win(2, r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
            win(3, r"C:\Program Files\Code\Code.exe"),
            win(4, ""),
        ];
        let it = items(&pins, &wins);
        assert_eq!(it.len(), 4);
        assert_eq!(it[0], DockItem { pin: Some(0), windows: vec![], icon: "explorer.exe".into() });
        assert_eq!(it[1].windows, vec![2]);
        assert!(it[1].icon.ends_with("msedge.exe") && it[1].icon.contains("Edge"), "the running exe's icon");
        assert_eq!(it[2], DockItem { pin: None, windows: vec![1, 3], icon: r"C:\Program Files\Code\Code.exe".into() });
        assert_eq!(it[3].windows, vec![4]);
    }

    #[test]
    fn two_unknown_exes_do_not_share_an_icon() {
        let it = items(&[], &[win(1, ""), win(2, "")]);
        assert_eq!(it.len(), 2);
    }

    #[test]
    fn a_click_starts_activates_cycles_or_minimizes() {
        let pinned = DockItem { pin: Some(3), windows: vec![], icon: String::new() };
        assert_eq!(click(&pinned, 0), Some(Click::Launch(3)));
        // the app's dialog is in front: its main window counts as the foreground one
        assert_eq!(foreground_of(&[10, 20], &[5, 5], 99, 20, 5), 20);
        // another window of the same process the dock does not list
        assert_eq!(foreground_of(&[10], &[5], 99, 99, 5), 10);
        assert_eq!(foreground_of(&[10], &[5], 99, 99, 6), 99);
        assert_eq!(foreground_of(&[10, 20], &[5, 5], 20, 20, 5), 20);
        let one = DockItem { pin: None, windows: vec![7], icon: String::new() };
        assert_eq!(click(&one, 9), Some(Click::Activate(7)));
        assert_eq!(click(&one, 7), Some(Click::Minimize(7)));
        let three = DockItem { pin: None, windows: vec![7, 8, 9], icon: String::new() };
        assert_eq!(click(&three, 8), Some(Click::Activate(9)));
        assert_eq!(click(&three, 9), Some(Click::Activate(7)));
        assert_eq!(click(&three, 1), Some(Click::Activate(7)));
    }

    #[test]
    fn the_dock_sits_centered_above_the_bottom_edge() {
        let m = DockMetrics::new(40.0, 1.0, 12.0, 1.0);
        let l = layout(3, &m, 1920.0, 1080.0);
        // cell 56, dock 8 + 3*56 + 2*4 + 8 = 192 wide, 56 + 16 = 72 high, 8 above the edge
        assert_eq!(l.frame, Bounds { x: 864.0, y: 1000.0, w: 192.0, h: 72.0 });
        assert_eq!(l.cells[1], Bounds { x: 68.0, y: 8.0, w: 56.0, h: 56.0 });
        assert_eq!(m.reserved(), 80);
        assert_eq!(l.cell_at(70.0, 30.0), Some(1));
        assert_eq!(l.cell_at(65.0, 30.0), None, "the gap between cells");
    }

    #[test]
    fn an_empty_dock_keeps_one_cell() {
        let m = DockMetrics::new(40.0, 2.0, 12.0, 1.0);
        let l = layout(0, &m, 2904.0, 1624.0);
        assert!(l.frame.w > 0.0 && l.cells.is_empty());
    }

    #[test]
    fn the_scene_marks_running_and_active_apps() {
        let m = DockMetrics::new(40.0, 1.0, 12.0, 1.0);
        let l = layout(3, &m, 1920.0, 1080.0);
        let icons = [
            IconState { image: 11, ..Default::default() },
            IconState { image: 12, running: true, ..Default::default() },
            IconState { image: 0, running: true, active: true, hover: 0.5, ..Default::default() },
        ];
        let s = dock_scene(&l, &icons, &m);
        let images = s.items.iter().filter(|i| matches!(i, Item::Image { .. })).count();
        assert_eq!(images, 2, "an icon not loaded yet draws nothing");
        assert!(s.items.iter().any(|i| matches!(i, Item::Circle { paint: Paint::Muted, .. })));
        assert!(s.items.iter().any(|i| matches!(i, Item::Fill { paint: Paint::Accent, .. })));
        assert!(s.items.iter().any(|i| matches!(i, Item::Fill { paint: Paint::Hover, alpha, .. } if *alpha == 0.5)));
        for i in &s.items {
            if let Item::Image { bounds, .. } = i {
                assert!(bounds.bottom() <= s.height && bounds.right() <= s.width);
            }
        }
    }

    #[test]
    fn winrust_programs_take_the_place_of_windows_ones_when_installed() {
        let pf = r"C:\Program Files";
        let all = |_: &str| true;
        let none = |_: &str| false;
        assert_eq!(resolve_pin("explorer.exe", pf, None, all).as_deref(), Some(r"C:\Program Files\rust-explorer\rust-explorer.exe"));
        assert_eq!(resolve_pin("explorer.exe", pf, None, none).as_deref(), Some("explorer.exe"));
        assert_eq!(resolve_pin("WinRust:Settings", pf, None, all).as_deref(), Some(r"C:\Program Files\rust-settings\rust-settings.exe"));
        assert_eq!(resolve_pin("winrust:settings", pf, None, none), None, "not there: no pin");
        assert_eq!(resolve_pin("msedge.exe", pf, None, all).as_deref(), Some("msedge.exe"));
        assert_eq!(resolve_pin("  ", pf, None, all), None);
        // the resolved pin groups the WinRust program's windows
        assert_eq!(Pin::new(&resolve_pin("explorer.exe", pf, None, all).unwrap()).exe, "rust-explorer.exe");
    }

    #[test]
    fn a_built_but_not_installed_program_is_found_next_to_veloce() {
        let dir = r"C:\src\veloce\target\debug";
        let built_only = |p: &str| p.starts_with(dir);
        assert_eq!(
            resolve_pin("winrust:taskmgr", r"C:\Program Files", Some(dir), built_only).as_deref(),
            Some(r"C:\src\veloce\target\debug\rtaskmgr-win32.exe")
        );
        // installed wins over built
        let both = |_: &str| true;
        assert!(resolve_pin("explorer.exe", r"C:\Program Files", Some(dir), both).unwrap().starts_with(r"C:\Program Files"));
    }
}
