//! The dock's window: which windows are open, their apps' icons, clicks. What it shows and what a click does is
//! decided in the pure `dock.rs`. The window does not take the focus when clicked (`WS_EX_NOACTIVATE`), so the app in
//! front stays in front and a click on its icon can minimize it.

use crate::anim::Fade;
use crate::dock::{self, Click, DockItem, DockLayout, DockMetrics, Expected, IconState, Pin, Win};
use crate::layout::Bounds;
use crate::palette::Palette;
use crate::renderer::{Frame, Gpu, Renderer};
use crate::win::{App, WM_MOUSELEAVE, client_point, log, register_class, track_leave, with_app};
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{DeleteObject, HGDIOBJ, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Shell::{IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, Result, w};

const CLASS: PCWSTR = w!("WinRustVeloceDock");

pub fn register() -> Result<()> {
    register_class(CLASS, Some(dock_proc))
}

pub struct Dock {
    pub hwnd: HWND,
    rect: RECT,
    renderer: Option<Renderer>,
    pins: Vec<Pin>,
    /// Each pin as `veloce.toml` writes it (before WinRust names are resolved), for "Unpin from dock".
    specs: Vec<String>,
    items: Vec<DockItem>,
    /// Picture key of each item's icon.
    keys: Vec<u64>,
    /// Icons that could not be read: not tried again on every frame.
    failed: HashSet<u64>,
    /// Every listed window in the order it first appeared, so icons keep their places whatever comes to the front.
    seen: Vec<isize>,
    foreground: isize,
    metrics: DockMetrics,
    layout: DockLayout,
    monitor: Bounds,
    hover: Vec<Fade>,
    hovered: Option<usize>,
    pressed: Option<usize>,
    tracking_leave: bool,
}

impl Dock {
    pub fn new() -> Result<Dock> {
        // SAFETY: a window of a class this program registered; the strings are static.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS,
                w!("veloce dock"),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?
        };
        Ok(Dock {
            hwnd,
            rect: RECT::default(),
            renderer: None,
            pins: Vec::new(),
            specs: Vec::new(),
            items: Vec::new(),
            keys: Vec::new(),
            failed: HashSet::new(),
            seen: Vec::new(),
            foreground: 0,
            metrics: DockMetrics::new(40.0, 1.0, 12.0, 1.0),
            layout: DockLayout::default(),
            monitor: Bounds::default(),
            hover: Vec::new(),
            hovered: None,
            pressed: None,
            tracking_leave: false,
        })
    }

    /// Size, place and pins: at startup, on a display or DPI change and when the settings change.
    pub fn place(&mut self, monitor: Bounds, scale: f32, palette: &Palette, icon_size: f32, pins: &[String]) {
        self.monitor = monitor;
        self.metrics = DockMetrics::new(icon_size, scale, palette.layout.pill_radius * 1.4, palette.layout.border_width);
        let program_files = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
        let exists = |p: &str| std::path::Path::new(p).is_file();
        let own_dir = crate::runcopy::sys::source_dir();
        let resolved: Vec<(String, Pin)> = pins
            .iter()
            .filter_map(|p| dock::resolve_pin(p, &program_files, own_dir.as_deref(), exists).map(|r| (p.clone(), Pin::new(&r))))
            .collect();
        (self.specs, self.pins) = resolved.into_iter().unzip();
        self.keys.clear();
        self.failed.clear();
        self.renderer = None;
        self.refresh();
        self.relayout();
    }

    /// What the right-clicked icon can do: unpin its pin (true), or pin its running app by its exe (false).
    pub fn menu_pin(&self) -> Option<(String, bool)> {
        let item = self.items.get(self.hovered?)?;
        match item.pin {
            Some(p) => self.specs.get(p).map(|s| (s.clone(), true)),
            None => {
                // a Store app's icon is its app id (see dock::items), which is what gets pinned
                let exe = item.icon.trim();
                // A Store app's frame host is not the app: it cannot be pinned by its exe.
                let frame = dock::exe_key(exe) == "applicationframehost.exe";
                (!exe.is_empty() && !frame).then(|| (exe.to_string(), false))
            }
        }
    }

    /// The right-clicked icon's open windows: (window, title), and which one is in front.
    pub fn menu_windows(&self) -> (Vec<(isize, String)>, isize) {
        let Some(item) = self.hovered.and_then(|i| self.items.get(i)) else { return (Vec::new(), 0) };
        let titles = item
            .windows
            .iter()
            .map(|&w| {
                let mut buf = [0u16; 256];
                // SAFETY: `buf` outlives the call and its length is passed.
                let n = unsafe { GetWindowTextW(HWND(w as *mut _), &mut buf) }.max(0) as usize;
                let t = String::from_utf16_lossy(&buf[..n]);
                (w, if t.trim().is_empty() { "(untitled)".to_string() } else { t })
            })
            .collect();
        // SAFETY: plain query.
        let front = unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) }.0 as isize;
        (titles, front)
    }

    /// What starts one more of the right-clicked icon's app: its pin, or the exe of its windows.
    pub fn menu_new(&self) -> Option<String> {
        let item = self.hovered.and_then(|i| self.items.get(i))?;
        if let Some(pin) = item.pin.and_then(|p| self.pins.get(p)) {
            return Some(if pin.is_app_id() { format!(r"shell:AppsFolder\{}", pin.spec) } else { icon_path(&pin.spec).unwrap_or_else(|| pin.spec.clone()) });
        }
        let exe = item.icon.trim();
        if Pin::new(exe).is_app_id() {
            return Some(format!(r"shell:AppsFolder\{exe}"));
        }
        let frame = dock::exe_key(exe) == "applicationframehost.exe";
        (exe.to_ascii_lowercase().ends_with(".exe") && !frame).then(|| exe.to_string())
    }

    /// The strip at the bottom of the screen the dock keeps.
    pub fn reserved(&self) -> i32 {
        self.metrics.reserved()
    }

    /// Reads the open windows and the one in front again. True if the dock must be drawn again.
    pub fn refresh(&mut self) -> bool {
        let wins = list_windows(&mut self.seen);
        bring_expected(&wins);
        let items = dock::items(&self.pins, &wins);
        // SAFETY: plain value out.
        let fg = unsafe { GetForegroundWindow() }.0 as isize;
        let changed = items != self.items || fg != self.foreground;
        if items.len() != self.items.len() {
            self.hover = vec![Fade::default(); items.len()];
            self.hovered = None;
            self.pressed = None;
        }
        self.keys = items.iter().map(|i| image_key(&i.icon, i.windows.first().copied())).collect();
        let resize = items.len() != self.items.len();
        self.items = items;
        self.foreground = fg;
        if resize {
            self.relayout();
        }
        changed
    }

    fn relayout(&mut self) {
        self.layout = dock::layout(self.items.len(), &self.metrics, self.monitor.w, self.monitor.h);
        let f = self.layout.frame;
        let rect = RECT {
            left: self.monitor.x as i32 + f.x as i32,
            top: self.monitor.y as i32 + f.y as i32,
            right: self.monitor.x as i32 + f.right() as i32,
            bottom: self.monitor.y as i32 + f.bottom() as i32,
        };
        if rect == self.rect {
            return;
        }
        self.rect = rect;
        self.renderer = None;
        // SAFETY: our own window; plain numbers.
        let moved = unsafe {
            SetWindowPos(self.hwnd, Some(HWND_TOPMOST), rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, SWP_NOACTIVATE)
        };
        if let Err(e) = moved {
            log("dock SetWindowPos", &e);
        }
    }

    pub fn drop_renderer(&mut self) {
        self.renderer = None;
    }

    pub fn show(&self, visible: bool) {
        // SAFETY: our own window.
        let _ = unsafe { ShowWindow(self.hwnd, if visible { SW_SHOWNA } else { SW_HIDE }) };
    }

    /// Draws the dock. False when the GPU device was lost (the caller builds it again).
    pub fn paint(&mut self, gpu: &Rc<Gpu>, palette: &Palette) -> bool {
        if self.renderer.is_none() {
            let (w, h) = ((self.rect.right - self.rect.left) as u32, (self.rect.bottom - self.rect.top) as u32);
            match Renderer::new(gpu, self.hwnd, w, h) {
                Ok(r) => self.renderer = Some(r),
                Err(e) => {
                    log("dock renderer", &e);
                    return true;
                }
            }
        }
        let px = self.metrics.icon as i32;
        for (item, &key) in self.items.iter().zip(&self.keys) {
            if !gpu.has_image(key) && !self.failed.contains(&key) && !load_icon(gpu, key, item, px) {
                self.failed.insert(key);
            }
        }
        let icons: Vec<IconState> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| IconState {
                image: if gpu.has_image(self.keys[i]) { self.keys[i] } else { 0 },
                running: !item.windows.is_empty(),
                active: item.windows.contains(&self.foreground),
                hover: self.hover.get(i).map_or(0.0, Fade::eased),
                pressed: self.pressed == Some(i),
            })
            .collect();
        let scene = dock::dock_scene(&self.layout, &icons, &self.metrics);
        let Some(r) = &self.renderer else { return true };
        match r.draw(&scene, palette, 1.0) {
            Ok(Frame::Shown) => true,
            Ok(Frame::DeviceLost) => false,
            Err(e) => {
                log("dock draw", &e);
                true
            }
        }
    }

    /// Moves the hover fades on. True while one still moves.
    pub fn anim_step(&mut self, dt: f32) -> bool {
        let mut moving = false;
        for f in &mut self.hover {
            if f.moving() {
                moving |= f.step(dt);
            }
        }
        moving
    }

    pub fn fading(&self) -> bool {
        self.hover.iter().any(Fade::moving)
    }

    fn set_hovered(&mut self, h: Option<usize>) -> bool {
        if h == self.hovered {
            return false;
        }
        self.hovered = h;
        for (i, f) in self.hover.iter_mut().enumerate() {
            f.to(if Some(i) == h { 1.0 } else { 0.0 });
        }
        if self.pressed.is_some() && self.pressed != h {
            self.pressed = None;
        }
        true
    }

    /// A click on icon `i` (also Win+1…9).
    pub fn click(&mut self, i: usize) {
        let Some(item) = self.items.get(i) else { return };
        // SAFETY: plain value out. The dock never takes the focus, so this is the user's app.
        let raw = unsafe { GetForegroundWindow() };
        let pid_of = |h: HWND| {
            let mut pid = 0u32;
            // SAFETY: plain value out.
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            pid
        };
        let pids: Vec<u32> = item.windows.iter().map(|&w| pid_of(HWND(w as *mut _))).collect();
        // SAFETY: plain query.
        let root = unsafe { GetAncestor(raw, GA_ROOTOWNER) };
        let fg = dock::foreground_of(&item.windows, &pids, raw.0 as isize, root.0 as isize, pid_of(raw));
        let action = dock::click(item, fg);
        if cfg!(debug_assertions) {
            eprintln!("veloce: dock click on icon {i} ({} window(s), in front {:#x} as {fg:#x}): {action:?}", item.windows.len(), raw.0 as isize);
        }
        match action {
            Some(Click::Launch(p)) => {
                if let Some(pin) = self.pins.get(p) {
                    // An exe name is made a full path first (App Paths, the Windows folder): started by name alone,
                    // the launch goes through `runas`, which does not search the App Paths and fails without a word.
                    let row = if pin.is_app_id() {
                        format!(r"shell:AppsFolder\{}", pin.spec)
                    } else {
                        icon_path(&pin.spec).unwrap_or_else(|| pin.spec.clone())
                    };
                    let _ = std::thread::Builder::new().name("launch".into()).spawn(move || crate::popup::launch_row(row));
                }
            }
            Some(Click::Activate(h)) => winrust_common::fg::force_restore(h as *mut core::ffi::c_void),
            Some(Click::Minimize(h)) => {
                // SAFETY: a window of another program; minimizing is what its taskbar button would do.
                let _ = unsafe { ShowWindow(HWND(h as *mut _), SW_MINIMIZE) };
            }
            None => {}
        }
    }
}

/// The start veloce waits for, and when it gives up.
static EXPECTED: std::sync::Mutex<Option<(Expected, std::time::Instant)>> = std::sync::Mutex::new(None);
const EXPECT_FOR: std::time::Duration = std::time::Duration::from_secs(15);

/// Called before veloce starts `target` (on any thread): its first window is brought to the front when it shows.
pub fn expect_window(target: &str) {
    let before = list_windows(&mut Vec::new()).iter().map(|w| w.hwnd).collect();
    if let Ok(mut e) = EXPECTED.lock() {
        *e = Some((Expected::new(target, before), std::time::Instant::now()));
    }
}

fn bring_expected(wins: &[Win]) {
    let Ok(mut slot) = EXPECTED.lock() else { return };
    let Some((e, since)) = slot.as_ref() else { return };
    if since.elapsed() > EXPECT_FOR {
        *slot = None;
        return;
    }
    let Some(h) = e.window(wins) else { return };
    *slot = None;
    drop(slot);
    // SAFETY: plain query.
    if unsafe { GetForegroundWindow() }.0 as isize != h {
        if cfg!(debug_assertions) {
            eprintln!("veloce: bringing the new window {h:#x} to the front");
        }
        winrust_common::fg::force_restore(h as *mut core::ffi::c_void);
    }
}

/// The picture key of an icon: its source, or the window it is read from when its exe is unknown.
fn image_key(icon: &str, window: Option<isize>) -> u64 {
    let mut h = DefaultHasher::new();
    if icon.is_empty() {
        ("window", window.unwrap_or(0)).hash(&mut h);
    } else {
        icon.to_lowercase().hash(&mut h);
    }
    h.finish()
}

/// The windows a taskbar would show a button for, oldest first.
fn list_windows(seen: &mut Vec<isize>) -> Vec<Win> {
    let mut found: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into `found`, which outlives the call.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut found as *mut Vec<HWND> as isize)) };
    let now: Vec<isize> = found.iter().map(|h| h.0 as isize).collect();
    seen.retain(|w| now.contains(w));
    // EnumWindows goes front to back; the back is usually the oldest.
    for &w in now.iter().rev() {
        if !seen.contains(&w) {
            seen.push(w);
        }
    }
    seen.iter()
        .map(|&w| {
            let mut pid = 0u32;
            // SAFETY: out value outlives the call.
            unsafe { GetWindowThreadProcessId(HWND(w as *mut _), Some(&mut pid)) };
            let path = winrust_common::proc::exe_path(pid).unwrap_or_default();
            let app = if dock::maybe_store(&path) { store_app_id(HWND(w as *mut _), pid) } else { String::new() };
            Win { hwnd: w, path, app }
        })
        .collect()
}

thread_local! {
    /// Store app ids found so far, by window: a window's app does not change once it is known.
    static APP_IDS: std::cell::RefCell<std::collections::HashMap<isize, String>> = Default::default();
}

/// The Store app a window shows: the id the window carries (as the taskbar groups by it), else the id of its process
/// (a packaged exe such as Terminal), else, for a frame host window, the id of the app's own window inside it. ""
/// while none is known (a frame that is still starting its app): asked again on the next refresh.
fn store_app_id(h: HWND, pid: u32) -> String {
    if let Some(id) = APP_IDS.with(|c| c.borrow().get(&(h.0 as isize)).cloned()) {
        return id;
    }
    let mut id = window_app_id(h);
    if id.is_empty() {
        id = process_app_id(pid);
    }
    if id.is_empty() {
        // SAFETY: plain lookup of a child window by class.
        if let Ok(core) = unsafe { FindWindowExW(Some(h), None, w!("Windows.UI.Core.CoreWindow"), PCWSTR::null()) } {
            let mut child = 0u32;
            // SAFETY: out value outlives the call.
            unsafe { GetWindowThreadProcessId(core, Some(&mut child)) };
            if child != 0 && child != pid {
                id = process_app_id(child);
            }
        }
    }
    if !id.is_empty() {
        APP_IDS.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() > 512 {
                // closed windows: forget them all, the open ones are found again
                c.clear();
            }
            c.insert(h.0 as isize, id.clone());
        });
    }
    id
}

/// PKEY_AppUserModel_ID of a window, "" if it has none.
fn window_app_id(h: HWND) -> String {
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    let key = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };
    (|| -> Option<String> {
        // SAFETY: a window handle and a key; the returned string is freed below.
        unsafe {
            let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
            let p = PropVariantToStringAlloc(&store.GetValue(&key).ok()?).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        }
    })()
    .unwrap_or_default()
}

/// The app id of a packaged process, "" for any other.
fn process_app_id(pid: u32) -> String {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: the handle is closed below; the buffer and its length outlive the call.
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        let ok = GetApplicationUserModelId(p, &mut len, Some(windows::core::PWSTR(buf.as_mut_ptr()))) == windows::Win32::Foundation::ERROR_SUCCESS;
        let _ = CloseHandle(p);
        if !ok {
            return String::new();
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..n])
    }
}

unsafe extern "system" fn collect(h: HWND, lp: LPARAM) -> BOOL {
    // SAFETY: `lp` is the Vec handed to EnumWindows, alive for the whole enumeration.
    let found = unsafe { &mut *(lp.0 as *mut Vec<HWND>) };
    if listed(h) {
        found.push(h);
    }
    BOOL(1)
}

/// The rule of the taskbar: visible, on this desktop, not a tool window, unowned unless it asks for a button, titled
/// unless it asks for a button, and not one of ours or the desktop's.
fn listed(h: HWND) -> bool {
    use winrust_common::window_list::{listed, owner_allows};
    // SAFETY: plain queries of a window handle; a vanished window just answers "no".
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return false;
        }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 && ex & WS_EX_APPWINDOW.0 == 0 {
            return false;
        }
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if !owner_allows(owned, ex) || !listed(GetWindowTextLengthW(h) > 0, ex) {
            return false;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4).is_ok() && cloaked != 0 {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return false;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(h, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        !matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
    }
}

/// Reads an item's icon into the GPU as picture `key`, `px` pixels square. False if there is none.
fn load_icon(gpu: &Gpu, key: u64, item: &DockItem, px: i32) -> bool {
    if let Some(path) = icon_path(&item.icon) {
        if load_shell_icon(gpu, key, &path, px) {
            return true;
        }
    }
    // No file to read (a process we cannot open, a Store app's frame): the window's own icon.
    let Some(&w) = item.windows.first() else { return false };
    let icon = window_icon(HWND(w as *mut _));
    !icon.is_invalid() && gpu.add_image_from_hicon(key, icon).is_ok()
}

/// What the shell can read an icon from: a full path as it is, a Store app id through the Apps folder, an exe name
/// through the App Paths (as the Run box finds it) or the Windows folder.
pub(crate) fn icon_path(icon: &str) -> Option<String> {
    if icon.is_empty() {
        return None;
    }
    if icon.contains('\\') {
        return Some(icon.to_string());
    }
    if icon.contains('!') {
        return Some(format!(r"shell:AppsFolder\{icon}"));
    }
    for root in ["HKCU", "HKLM"] {
        let key = format!(r"{root}\Software\Microsoft\Windows\CurrentVersion\App Paths\{icon}");
        if let Some(p) = winrust_common::reg::get_text(&key, "") {
            let p = expand(p.trim().trim_matches('"'));
            if !p.is_empty() {
                return Some(p);
            }
        }
    }
    let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    [format!(r"{windir}\{icon}"), format!(r"{windir}\System32\{icon}")].into_iter().find(|p| std::path::Path::new(p).exists())
}

/// `%Name%` replaced by the environment variable (App Paths values may be REG_EXPAND_SZ).
fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut parts = s.split('%');
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    let rest: Vec<&str> = parts.collect();
    let mut i = 0;
    while i < rest.len() {
        if i + 1 < rest.len() {
            match std::env::var(rest[i]) {
                Ok(v) => out.push_str(&v),
                Err(_) => {
                    out.push('%');
                    out.push_str(rest[i]);
                    out.push('%');
                }
            }
            out.push_str(rest[i + 1]);
            i += 2;
        } else {
            out.push('%');
            out.push_str(rest[i]);
            i += 1;
        }
    }
    out
}

/// System.AppUserModel.PackageInstallPath and System.Tile.SmallLogoPath (propkey.h; not in the windows crate).
const PKEY_PACKAGE_INSTALL_PATH: windows::Win32::Foundation::PROPERTYKEY =
    windows::Win32::Foundation::PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 15 };
const PKEY_TILE_SMALL_LOGO_PATH: windows::Win32::Foundation::PROPERTYKEY =
    windows::Win32::Foundation::PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x86d40b4d_9069_443c_819a_2a54090dccec), pid: 2 };

/// A Store app's unplated logo file for `px` pixels (see `logo.rs`): the Apps folder entry `path`
/// (`shell:AppsFolder\Family!App`) names its package's folder and its list logo.
fn store_logo(path: &str, px: i32) -> Option<std::path::PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::IShellItem2;
    if !path.contains('!') {
        return None;
    }
    // SAFETY: shell COM objects on this STA thread; each string the shell gives is freed once copied.
    let text = |item: &IShellItem2, key| unsafe {
        let p = item.GetString(&key).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty())
    };
    // SAFETY: as above; the HSTRING outlives the call.
    let item: IShellItem2 = unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }.ok()?;
    let install = text(&item, PKEY_PACKAGE_INSTALL_PATH)?;
    let logo = std::path::Path::new(&install).join(text(&item, PKEY_TILE_SMALL_LOGO_PATH)?);
    let dir = logo.parent()?;
    let name = logo.file_name()?.to_string_lossy().into_owned();
    let files: Vec<String> = std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned())).collect();
    crate::logo::pick(&name, &files, px.max(1) as u32).map(|f| dir.join(f))
}

/// Puts the icon of `path` (a file, a shortcut, an Apps folder entry) into the GPU as picture `key`, `px` pixels square:
/// a Store app's own unplated logo where it has one (as Start shows it), else the shell's icon. False if neither.
pub(crate) fn load_shell_icon(gpu: &Gpu, key: u64, path: &str, px: i32) -> bool {
    match store_logo(path, px) {
        Some(file) => {
            if gpu.add_image_from_file(key, &file).is_ok() {
                return true;
            }
            if cfg!(debug_assertions) {
                eprintln!("veloce: logo {} did not load", file.display());
            }
        }
        None if cfg!(debug_assertions) && path.contains('!') => eprintln!("veloce: no package logo for {path}: the shell's tile"),
        None => {}
    }
    let Some(bitmap) = shell_image(path, px) else { return false };
    let ok = gpu.add_image_from_hbitmap(key, bitmap).is_ok();
    // SAFETY: the bitmap the shell made for us; WIC copied it.
    let _ = unsafe { DeleteObject(HGDIOBJ(bitmap.0)) };
    ok
}

/// The shell's icon of a file, a shortcut or an Apps folder entry, at `px` pixels, as a 32-bit bitmap with alpha.
fn shell_image(path: &str, px: i32) -> Option<windows::Win32::Graphics::Gdi::HBITMAP> {
    // SAFETY: shell COM objects on this STA thread; the HSTRING outlives the call.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let factory: IShellItemImageFactory = item.cast().ok()?;
        factory.GetImage(SIZE { cx: px, cy: px }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()
    }
}

/// A window's big icon: what it says when asked (briefly: a hung window does not hold the dock up), or its class's.
fn window_icon(h: HWND) -> HICON {
    let mut r = 0usize;
    // SAFETY: a message with no pointers; a hung window times out after 100 ms.
    unsafe {
        if SendMessageTimeoutW(h, WM_GETICON, WPARAM(ICON_BIG as usize), LPARAM(0), SMTO_ABORTIFHUNG, 100, Some(&mut r)).0 != 0 && r != 0 {
            return HICON(r as *mut _);
        }
        HICON(GetClassLongPtrW(h, GCLP_HICON) as *mut _)
    }
}

/// Windows opening, closing and coming to the front: the dock is refreshed a moment later (`App::dock_changed`).
pub fn watch_windows() {
    // SAFETY: out-of-context hooks, called on this thread's message loop, for the life of the process.
    unsafe {
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT);
        SetWinEventHook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT);
        SetWinEventHook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT);
        // a window that shows untitled and gets its title later joins the dock then
        SetWinEventHook(EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT);
    }
}

unsafe extern "system" fn on_event(_hook: HWINEVENTHOOK, event: u32, h: HWND, object: i32, child: i32, _thread: u32, _time: u32) {
    // Show, hide and destroy come for every caret and menu: only whole top-level windows count.
    let object_event = (EVENT_OBJECT_DESTROY..=EVENT_OBJECT_HIDE).contains(&event) || event == EVENT_OBJECT_NAMECHANGE;
    // SAFETY: plain query.
    if object_event && (object != OBJID_WINDOW.0 || child != 0 || unsafe { GetParent(h) }.is_ok_and(|p| !p.is_invalid())) {
        return;
    }
    with_app(App::dock_changed);
}

extern "system" fn dock_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let (x, y) = client_point(lp);
            let start = with_app(|a| {
                let d = a.dock.as_mut()?;
                let changed = d.set_hovered(d.layout.cell_at(x, y));
                let start = !std::mem::replace(&mut d.tracking_leave, true);
                if changed {
                    a.start_anim();
                }
                Some(start)
            });
            if start == Some(Some(true)) {
                track_leave(hwnd);
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with_app(|a| {
                if let Some(d) = a.dock.as_mut() {
                    d.tracking_leave = false;
                    if d.set_hovered(None) {
                        a.start_anim();
                    }
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            with_app(|a| {
                if let Some(d) = a.dock.as_mut() {
                    d.pressed = d.hovered;
                }
                a.paint_dock();
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            with_app(|a| {
                if let Some(d) = a.dock.as_mut() {
                    let clicked = d.pressed.take().filter(|p| Some(*p) == d.hovered);
                    if let Some(i) = clicked {
                        d.click(i);
                    }
                }
                a.paint_dock();
            });
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            with_app(|a| {
                let pin = a.dock.as_ref().and_then(|d| d.menu_pin());
                let (windows, front) = a.dock.as_ref().map(|d| d.menu_windows()).unwrap_or_default();
                let new = a.dock.as_ref().and_then(|d| d.menu_new());
                a.show_menu(pin, crate::DockMenu { windows, front, new });
            });
            return LRESULT(0);
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_PAINT => {
            // SAFETY: our own window; DirectComposition shows the last frame.
            let _ = unsafe { ValidateRect(Some(hwnd), None) };
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: default handling of a message for our own window.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}
