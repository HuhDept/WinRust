use super::bg_menu::new_menu_client::NewMenuClient;
use super::ole_pump::pump_ole_messages;
use std::{ffi::c_void, path::{Path, PathBuf}};
use windows::{core::*, Win32::{Foundation::*, System::Ole::*, UI::{Shell::*, WindowsAndMessaging::*}}};
use super::{is_portable, bg_menu::{BgSiteGuard, ContextMenus, ShellEntry, SINGLE_FIRST, SINGLE_LAST, desktop_combined_context_menus, entry_contains_id, folder_bg_context_menu, insert_top_entries}, clip::selection_ui, menu_util::{CMIC_MASK_ASYNCOK, CMIC_MASK_NOASYNC, QUERY_TIMEOUT_MS, SHELL_MENU_BUSY, MENU_HOST_REG, MenuMessagesGuard, MenuChoice, command_verb_offset, shell_verb_is_read_only, invoke_shell_verb_offset, menu_host_proc}};
#[cfg(test)]
use super::{clip::ui, menu_util::{command_verb, is_plain_command, query_populated}};

pub(super) enum MenuTarget {
    Selection(Vec<PathBuf>),
    FolderBg(PathBuf),
    DesktopBg { dir: PathBuf, top: Vec<ShellEntry>, force_shift: bool },
}

impl MenuTarget {
    fn is_portable(&self) -> bool {
        matches!(self, Self::Selection(paths) if paths.iter().any(is_portable))
    }
    fn top_entries(&self) -> &[ShellEntry] {
        match self { Self::DesktopBg { top, .. } => top, _ => &[] }
    }
    unsafe fn context_menus(&self, hwnd: HWND, desktop: bool, client: Option<INewMenuClient>) -> Result<ContextMenus> {
        match self {
            Self::Selection(paths) => selection_ui(hwnd, paths, desktop).map(|cm| ContextMenus::single(cm, BgSiteGuard::none())),
            Self::FolderBg(dir) => unsafe { folder_bg_context_menu(hwnd, dir, client).map(|(cm, site)| ContextMenus::single(cm, site)) },
            Self::DesktopBg { dir, .. } => unsafe { desktop_combined_context_menus(hwnd, dir) },
        }
    }
    fn query_flags(&self, shift: bool) -> u32 {
        let (base, ext) = match self {
            Self::Selection(_) => (CMF_NORMAL, shift),
            Self::FolderBg(_) => (CMF_NORMAL | CMF_EXPLORE, shift),
            Self::DesktopBg { force_shift, .. } => (CMF_NORMAL | CMF_EXPLORE | CMF_NODEFAULT, shift || *force_shift),
        };
        if ext { base | CMF_EXTENDEDVERBS } else { base }
    }
    fn extra_at_bottom(&self) -> bool { matches!(self, Self::FolderBg(_) | Self::DesktopBg { .. }) }
    fn intercept_properties(&self) -> bool {
        match self { Self::Selection(paths) => !paths.is_empty(), Self::FolderBg(_) | Self::DesktopBg { .. } => true }
    }
    fn intercept_open_with(&self) -> bool {
        matches!(self, Self::Selection(paths) if paths.len() == 1 && paths[0].is_file())
    }
    fn is_bin_item(&self) -> bool {
        matches!(self, Self::Selection(paths) if paths.len() == 1 && crate::is_bin(&paths[0]))
    }
    fn intercept_verb(&self, verb: Option<&str>, undoable: bool, explorer_ready: bool) -> Option<MenuChoice> {
        match verb {
            // the native verb's confirmation/progress UI needs a pumping STA; this thread has none and ends after the call (#4225)
            Some("empty") if self.is_bin_item() => Some(MenuChoice::EmptyBin),
            // the shell's "properties" verb fails from this host (#1106, #2625): ours opens it
            Some("properties") if self.intercept_properties() => Some(MenuChoice::Custom(crate::MENU_PROPERTIES)),
            // without Explorer as the shell, Windows' "openas" spawns an invisible OpenWith.exe (#3559, #3710): use ours
            Some("openas") if !explorer_ready && self.intercept_open_with() => Some(MenuChoice::Custom(crate::MENU_OPEN_WITH)),
            Some("delete") if undoable => Some(MenuChoice::Delete),
            Some("rename") if undoable => Some(MenuChoice::Rename),
            Some("paste") if undoable => Some(MenuChoice::Paste),
            _ => None,
        }
    }
    /// Where the verb's program starts: the folder on screen, as in Explorer. Without it a program starts in our own folder (#4352).
    fn invoke_dir(&self) -> Option<&Path> {
        match self {
            Self::Selection(paths) => paths.first().filter(|p| p.is_absolute() && !is_portable(p)).and_then(|p| p.parent()),
            Self::FolderBg(dir) | Self::DesktopBg { dir, .. } => Some(dir.as_path()),
        }
    }
}

/// Runs the shell menu synchronously on the current thread (used for MTP portable items whose IShellItem lives in main TLS, or fallback).
unsafe fn show_inline(hwnd: HWND, target: &MenuTarget, extra: &[(u32, &str)], pt: POINT, shift: bool, desktop: bool, themed: bool, undoable: bool) -> Result<MenuChoice> {
    unsafe {
        let cms = target.context_menus(hwnd, desktop, None)?;
        let menu = CreatePopupMenu()?;
        let mut popup = crate::menu::Popup::new(menu.0);
        cms.populate(menu, target.query_flags(shift))?;
        insert_top_entries(menu, target.top_entries());
        cms.prepare(menu, extra, target.extra_at_bottom());
        if themed { popup.apply_shell_theme(); }
        let _guard = MenuMessagesGuard::set(cms.messages(crate::menu::themed_shell_active()));
        let _ = SetForegroundWindow(hwnd);
        let id = TrackPopupMenuEx(menu, TPM_RETURNCMD.0 | TPM_RIGHTBUTTON.0, pt.x, pt.y, hwnd, None).0;
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        drop(_guard);
        if id == 0 || extra.iter().any(|e| e.0 as i32 == id) || (id > 0 && entry_contains_id(target.top_entries(), id as u32)) {
            return Ok(if id == 0 { MenuChoice::Dismissed } else { MenuChoice::Custom(id as u32) });
        }
        if let Some((cm, offset)) = cms.resolve(id) {
            let verb = command_verb_offset(cm, offset);
            if let Some(choice) = target.intercept_verb(verb.as_deref(), undoable, winrust_common::settings::explorer_ready()) {
                return Ok(choice);
            }
            invoke_shell_verb_offset(cm, hwnd, offset, pt, CMIC_MASK_ASYNCOK, target.invoke_dir()).ok()?;
            let mutates = undoable && !verb.as_deref().is_some_and(shell_verb_is_read_only);
            return Ok(MenuChoice::Shell { mutates });
        }
        Ok(MenuChoice::Dismissed)
    }
}

/// The Shell New submenu is populated by WM_INITMENUPOPUP before a leaf can be selected.
fn is_shell_new_command(menu: HMENU, id: u32, verb: Option<&str>, folder_verb: impl Fn(u32) -> bool) -> bool {
    if verb == Some("newfolder") { return true; }
    let command_ids = |sub| (0..unsafe { GetMenuItemCount(Some(sub)) })
        .map(move |pos| unsafe { GetMenuItemID(sub, pos) })
        .filter(|id| (SINGLE_FIRST..=SINGLE_LAST).contains(id));
    (0..unsafe { GetMenuItemCount(Some(menu)) }).any(|pos| {
        let sub = unsafe { GetSubMenu(menu, pos) };
        !sub.is_invalid() && command_ids(sub).any(|cmd| cmd == id) && command_ids(sub).any(&folder_verb)
    })
}

fn wait_menu_event(done_ev: windows_sys::Win32::Foundation::HANDLE, ready: &std::sync::atomic::AtomicBool, cancelled: &std::sync::atomic::AtomicBool, timeout_ms: u64) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let started = std::time::Instant::now();
    let mut ole_hwnd: windows_sys::Win32::Foundation::HWND = std::ptr::null_mut();
    loop {
        // Service cross-STA COM calls (e.g. shell extensions querying an IDataObject we put on the clipboard)
        // without pumping unrelated mouse or app messages.
        unsafe { pump_ole_messages(&mut ole_hwnd); }
        let is_ready = ready.load(Relaxed);
        let wait_ms = if is_ready {
            100u32
        } else {
            let elapsed = started.elapsed().as_millis() as u64;
            if elapsed >= timeout_ms {
                cancelled.store(true, Relaxed);
                return false;
            }
            (timeout_ms - elapsed).min(50) as u32
        };
        let r = unsafe { MsgWaitForMultipleObjects(1, &done_ev, 0, wait_ms, QS_PAINT | QS_TIMER | QS_SENDMESSAGE | QS_POSTMESSAGE | QS_KEY) };
        if r == 0 { return true; } // WAIT_OBJECT_0: worker finished
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            // Keep the main window painting and responsive to DWM/SendMessage/COM while QueryContextMenu runs off-thread.
            pump_ole_messages(&mut ole_hwnd);
            while PeekMessageW(&mut msg, std::ptr::null_mut(), WM_PAINT, WM_PAINT, PM_REMOVE) != 0 { DispatchMessageW(&msg); }
            while PeekMessageW(&mut msg, std::ptr::null_mut(), WM_TIMER, WM_TIMER, PM_REMOVE) != 0 { DispatchMessageW(&msg); }
            while PeekMessageW(&mut msg, std::ptr::null_mut(), WM_KEYFIRST, WM_KEYLAST, PM_REMOVE) != 0 {
                if msg.message == WM_KEYDOWN && msg.wParam == 0x1B && !ready.load(Relaxed) {
                    cancelled.store(true, Relaxed);
                    return false;
                }
            }
            let _ = PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
        }
    }
}

static MENU_OWNER: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub fn is_busy() -> bool { SHELL_MENU_BUSY.load(std::sync::atomic::Ordering::Relaxed) }

/// True while our off-thread Shell context menu host (`RxShellMenuHost`) temporarily holds foreground
/// activation for `main`, so `SysListView32` keeps expanded thumbnail labels and focused selection intact.
pub fn menu_active_for(main: *mut c_void) -> bool {
    !main.is_null() && MENU_OWNER.load(std::sync::atomic::Ordering::Relaxed) == main as isize
}

#[cfg(test)]
pub(crate) fn set_test_menu_owner(main: *mut c_void) {
    MENU_OWNER.store(main as isize, std::sync::atomic::Ordering::Relaxed);
}

pub fn show(h: *mut c_void, paths: &[PathBuf], extra: &[(u32, &str)], at: Option<windows_sys::Win32::Foundation::POINT>, undoable: bool) -> Result<MenuChoice> {
    show_target(h, MenuTarget::Selection(paths.to_vec()), extra, at, undoable)
}

pub(super) fn show_target(h: *mut c_void, target: MenuTarget, extra: &[(u32, &str)], at: Option<windows_sys::Win32::Foundation::POINT>, undoable: bool) -> Result<MenuChoice> {
    use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}, mpsc};
    use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};
    if SHELL_MENU_BUSY.swap(true, Relaxed) { return Ok(MenuChoice::Dismissed); }
    struct BusyGuard;
    impl Drop for BusyGuard { fn drop(&mut self) { SHELL_MENU_BUSY.store(false, Relaxed); } }
    let _busy = BusyGuard;
    crate::ui::dark_mode();

    unsafe {
        let hwnd = HWND(h);
        let pt = match at {
            Some(at) => POINT { x: at.x, y: at.y },
            None => { let mut pt = POINT::default(); GetCursorPos(&mut pt)?; pt }
        };
        let shift = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) < 0; // VK_SHIFT
        let desktop = crate::desk();
        let themed = desktop && crate::desktop_menu_theme().exists();
        if target.is_portable() {
            return show_inline(hwnd, &target, extra, pt, shift, desktop, themed, undoable);
        }

        struct EventHandle(usize);
        impl EventHandle {
            fn raw(&self) -> windows_sys::Win32::Foundation::HANDLE { self.0 as _ }
            fn set(&self) { unsafe { SetEvent(self.raw()); } }
        }
        impl Drop for EventHandle {
            fn drop(&mut self) { if self.0 != 0 { unsafe { windows_sys::Win32::Foundation::CloseHandle(self.raw()); } } }
        }

        let done_ev = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
        if done_ev.is_null() { return show_inline(hwnd, &target, extra, pt, shift, desktop, themed, undoable); }
        let ev = Arc::new(EventHandle(done_ev as usize));
        let ev_w = Arc::clone(&ev);
        let main_raw = h as isize;
        let dpi = (crate::ui::sc(96) as u32).max(96);
        let extra_owned: Vec<(u32, String)> = extra.iter().map(|&(id, s)| (id, s.to_string())).collect();
        let ready = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::new(AtomicBool::new(false));
        let (ready_w, cancel_w) = (Arc::clone(&ready), Arc::clone(&cancelled));
        let (tx, rx) = mpsc::channel::<Result<MenuChoice>>();
        let target_fallback = match &target {
            MenuTarget::Selection(p) => MenuTarget::Selection(p.clone()),
            MenuTarget::FolderBg(d) => MenuTarget::FolderBg(d.clone()),
            MenuTarget::DesktopBg { dir, top, force_shift } => MenuTarget::DesktopBg { dir: dir.clone(), top: top.clone(), force_shift: *force_shift },
        };

        let origin = match &target {
            MenuTarget::FolderBg(dir) => crate::listing::NativeNewItem::origin(dir),
            _ => None,
        };

        struct MenuFocusGuard(isize);
        impl Drop for MenuFocusGuard {
            fn drop(&mut self) {
                MENU_OWNER.store(0, std::sync::atomic::Ordering::Relaxed);
                let list = crate::ST.with(|c| c.try_borrow().map_or(std::ptr::null_mut(), |s| s.list));
                if !list.is_null()
                    && unsafe {
                        windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() != self.0 as _
                            && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() != list
                    }
                {
                    unsafe {
                        windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                            list,
                            windows_sys::Win32::UI::WindowsAndMessaging::WM_KILLFOCUS,
                            0,
                            0,
                        );
                    }
                }
            }
        }
        MENU_OWNER.store(main_raw, Relaxed);
        let _focus_guard = MenuFocusGuard(main_raw);
        let spawned = std::thread::Builder::new().name("rx-shell-menu".into()).spawn(move || {
            struct OleGuard(bool);
            impl Drop for OleGuard { fn drop(&mut self) { if self.0 { unsafe { OleUninitialize(); } } } }
            struct HostGuard(HWND);
            impl Drop for HostGuard { fn drop(&mut self) { if !self.0.0.is_null() { unsafe { let _ = DestroyWindow(self.0); } } } }

            let ole_ok = OleInitialize(None).is_ok();
            let _ole = OleGuard(ole_ok);
            crate::ui::set_dpi(dpi);
            let inst = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
            let cls = crate::w("RxShellMenuHost");
            MENU_HOST_REG.call_once(|| {
                let wc = windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSW {
                    lpfnWndProc: Some(menu_host_proc), hInstance: inst, lpszClassName: cls.as_ptr(), ..std::mem::zeroed()
                };
                windows_sys::Win32::UI::WindowsAndMessaging::RegisterClassW(&wc);
            });
            let host_raw = windows_sys::Win32::UI::WindowsAndMessaging::CreateWindowExW(
                windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_TOOLWINDOW,
                cls.as_ptr(), std::ptr::null(), windows_sys::Win32::UI::WindowsAndMessaging::WS_POPUP,
                pt.x, pt.y, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null(),
            );
            let host = HWND(host_raw);
            let _host = HostGuard(host);

            let signal = |res: Result<MenuChoice>| {
                let _ = tx.send(res);
                ev_w.set();
            };

            let client = origin.as_ref().map(|_| NewMenuClient::new());
            let built = (|| -> Result<(ContextMenus, crate::menu::Popup, HMENU)> {
                let cms = target.context_menus(host, desktop, client.as_ref().map(ComObject::to_interface))?;
                let menu = CreatePopupMenu()?;
                let popup = crate::menu::Popup::new(menu.0);
                cms.populate(menu, target.query_flags(shift))?;
                Ok((cms, popup, menu))
            })();

            let (cms, mut popup, menu) = match built {
                Ok(v) => v,
                Err(e) => { signal(Err(e)); return; }
            };
            if cancel_w.load(Relaxed) { return; }

            insert_top_entries(menu, target.top_entries());
            cms.prepare(menu, &extra_owned, target.extra_at_bottom());
            if themed { popup.apply_shell_theme(); }
            let _guard = MenuMessagesGuard::set(cms.messages(crate::menu::themed_shell_active()));

            ready_w.store(true, Relaxed);
            let _ = SetForegroundWindow(host);
            let id = TrackPopupMenuEx(menu, TPM_RETURNCMD.0 | TPM_RIGHTBUTTON.0, pt.x, pt.y, host, None).0;
            let _ = PostMessageW(Some(host), WM_NULL, WPARAM(0), LPARAM(0));
            drop(_guard);

            if id == 0 || extra_owned.iter().any(|e| e.0 as i32 == id) || (id > 0 && entry_contains_id(target.top_entries(), id as u32)) {
                if !desktop && GetForegroundWindow() == host {
                    let _ = SetForegroundWindow(HWND(main_raw as *mut c_void));
                }
                signal(Ok(if id == 0 { MenuChoice::Dismissed } else { MenuChoice::Custom(id as u32) }));
                return;
            }
            let Some((cm, offset)) = cms.resolve(id) else { signal(Ok(MenuChoice::Dismissed)); return; };
            let verb = command_verb_offset(cm, offset);
            if let Some(choice) = target.intercept_verb(verb.as_deref(), undoable, winrust_common::settings::explorer_ready()) {
                if !desktop && GetForegroundWindow() == host {
                    let _ = SetForegroundWindow(HWND(main_raw as *mut c_void));
                }
                signal(Ok(choice));
                return;
            }
            // Release the UI before InvokeCommand, even when the Shell needs a confirmation dialog.
            let main = HWND(main_raw as *mut c_void);
            let invoke = || invoke_shell_verb_offset(cm, main, offset, pt, CMIC_MASK_NOASYNC, target.invoke_dir());
            if let (Some(origin), Some(client)) = (origin, client)
                && is_shell_new_command(menu, id as u32, verb.as_deref(), |cmd| {
                    command_verb_offset(cm, (cmd - SINGLE_FIRST) as usize).as_deref() == Some("newfolder")
                })
            {
                if GetForegroundWindow() == host { let _ = SetForegroundWindow(main); }
                let origin = origin.selected();
                signal(Ok(MenuChoice::NativeNewItem));
                let edit = client.invoke(invoke).and_then(|path| origin.edit_path(path));
                let _ = OleFlushClipboard();
                let _ = crate::wm::ROWS.post(main_raw, crate::listing::Answer::NativeNewItem(origin, edit));
            } else {
                let mutates = undoable && !verb.as_deref().is_some_and(shell_verb_is_read_only);
                signal(Ok(MenuChoice::Shell { mutates }));
                let _ = invoke();
                // Preserve clipboard data (Copy / Cut / Copy as path) before OleUninitialize.
                let _ = OleFlushClipboard();
                let _ = PostMessageW(Some(main), crate::WM_APP, WPARAM(0), LPARAM(0));
            }
            drop(popup);
        });

        if spawned.is_err() {
            return show_inline(hwnd, &target_fallback, extra, pt, shift, desktop, themed, undoable);
        }
        let finished = wait_menu_event(ev.raw(), &ready, &cancelled, QUERY_TIMEOUT_MS);
        if !finished { return Err(E_ABORT.into()); }
        rx.recv().unwrap_or(Ok(MenuChoice::Dismissed))
    }
}

#[cfg(test)]
pub fn menu_dump(paths: &[PathBuf]) -> Vec<String> {
    use windows::Win32::UI::WindowsAndMessaging::{GetMenuItemCount, GetMenuItemID, GetMenuStringW, GetSubMenu, MF_BYPOSITION};
    fn walk(cm2: Option<&IContextMenu2>, m: HMENU, depth: usize, out: &mut Vec<String>) {
        unsafe {
            for i in 0..GetMenuItemCount(Some(m)).max(0) as u32 {
                let mut b = [0u16; 256];
                let n = GetMenuStringW(m, i, Some(&mut b), MF_BYPOSITION);
                out.push(format!("{}{} (id {})", "  ".repeat(depth), String::from_utf16_lossy(&b[..n.max(0) as usize]), GetMenuItemID(m, i as i32)));
                let sub = GetSubMenu(m, i as i32);
                if !sub.is_invalid() {
                    if let Some(c2) = cm2 { let _ = c2.HandleMenuMsg(0x0117, WPARAM(sub.0 as usize), LPARAM(0)); }
                    walk(cm2, sub, depth + 1, out);
                }
            }
        }
    }
    let mut out = vec![];
    unsafe {
        let cm: IContextMenu = ui(HWND::default(), paths).unwrap();
        let menu = CreatePopupMenu().unwrap();
        cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL).ok().unwrap();
        let cm2 = cm.cast::<IContextMenu2>().ok();
        walk(cm2.as_ref(), menu, 0, &mut out);
    }
    out
}

#[cfg(test)]
mod menu_hang_tests {
    use super::*;
    use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}};

    #[test]
    fn only_commands_from_the_shell_new_submenu_are_eligible() {
        unsafe {
            let menu = CreatePopupMenu().unwrap();
            let popup = crate::menu::Popup::new(menu.0);
            let new = CreatePopupMenu().unwrap();
            let other = CreatePopupMenu().unwrap();
            for (sub, label) in [(new, w!("Create")), (other, w!("Other"))] {
                AppendMenuW(menu, MF_POPUP, sub.0 as usize, label).unwrap();
            }
            for (sub, id) in [(new, 20), (new, 21), (new, 22), (other, 30), (menu, 40), (menu, 41), (menu, 42)] {
                AppendMenuW(sub, MF_STRING, id, w!("Command")).unwrap();
            }
            let is_new = |id, verb| is_shell_new_command(menu, id, verb, |cmd| cmd == 20);
            assert!(is_new(20, Some("newfolder")));
            assert!(is_new(21, Some(".txt")));
            assert!(is_new(22, None));
            assert!(!is_new(30, Some(".txt")));
            assert!(!is_new(40, Some("copy")));
            assert!(!is_new(41, Some("paste")));
            assert!(!is_new(42, Some("delete")));
            assert!(!is_new(0, None));
            drop(popup);
        }
    }

    #[test]
    fn mixed_desktop_selection_keeps_same_named_files_distinct() {
        use std::fs;
        use super::super::drop_util::hdrop_paths;
        use windows::Win32::System::Com::IDataObject;

        super::super::init();
        let root = std::env::temp_dir().join(format!("rx-mixed-desktop-{}", std::process::id()));
        let paths = [root.join("user").join("same.txt"), root.join("public").join("same.txt")];
        for path in &paths {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"desktop selection fixture").unwrap();
        }
        unsafe {
            let data: IDataObject = selection_ui(HWND::default(), &paths, true).unwrap();
            let selected = hdrop_paths(&data).unwrap();
            let cm: IContextMenu = selection_ui(HWND::default(), &paths, true).unwrap();
            let menu = CreatePopupMenu().unwrap();
            let loaded = cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL);
            let menu_items = GetMenuItemCount(Some(menu));
            DestroyMenu(menu).unwrap();
            // the shell answers with long names, TEMP may be a short one (RUNNER~1 on CI)
            let real = |v: &[PathBuf]| { let mut v: Vec<PathBuf> = v.iter().map(|p| fs::canonicalize(p).unwrap()).collect(); v.sort(); v };
            let (got, want) = (real(&selected), real(&paths));
            let search: IDataObject = selection_ui(HWND::default(), &paths, false).unwrap();
            let search = real(&hdrop_paths(&search).unwrap());
            fs::remove_dir_all(root).unwrap();
            assert_eq!(got, want);
            assert_eq!(search, want);
            loaded.ok().unwrap();
            assert!(menu_items > 0);
        }
    }

    #[test]
    fn plain_command_filter_skips_submenus_separators_and_owner_draw() {
        assert!(is_plain_command(MFT_STRING.0, false, 42));
        assert!(!is_plain_command(MFT_STRING.0, true, 42));
        assert!(!is_plain_command(MFT_SEPARATOR.0, false, 42));
        assert!(!is_plain_command(MFT_OWNERDRAW.0, false, 42));
        assert!(!is_plain_command(MFT_STRING.0, false, 0));
        assert!(!is_plain_command(MFT_STRING.0, false, 0x9001));
    }

    #[test]
    fn recycle_bin_empty_verb_is_intercepted_only_for_the_bin_item() {
        let bin = MenuTarget::Selection(vec![PathBuf::from(crate::BIN)]);
        assert!(matches!(bin.intercept_verb(Some("empty"), false, true), Some(MenuChoice::EmptyBin)));
        assert!(bin.intercept_verb(Some("open"), false, true).is_none());
        let file = MenuTarget::Selection(vec![PathBuf::from(r"C:\Windows\empty.txt")]);
        assert!(file.intercept_verb(Some("empty"), false, true).is_none());
        let two = MenuTarget::Selection(vec![PathBuf::from(crate::BIN), PathBuf::from(r"C:\Windows\empty.txt")]);
        assert!(two.intercept_verb(Some("empty"), false, true).is_none());
        let folder = MenuTarget::FolderBg(PathBuf::from(crate::BIN));
        assert!(folder.intercept_verb(Some("empty"), true, true).is_none());
    }

    #[test]
    fn open_with_interception_only_applies_to_single_files() {
        let dir = std::env::temp_dir().join(format!("rx-openwith-target-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("clip.mp4");
        std::fs::write(&file, b"video").unwrap();
        let single = MenuTarget::Selection(vec![file.clone()]);
        assert!(matches!(single.intercept_verb(Some("openas"), true, false), Some(MenuChoice::Custom(id)) if id == crate::MENU_OPEN_WITH));
        assert!(single.intercept_verb(Some("openas"), true, true).is_none());
        assert!(MenuTarget::Selection(vec![file.clone(), file.clone()]).intercept_verb(Some("openas"), true, false).is_none());
        assert!(MenuTarget::Selection(vec![dir.clone()]).intercept_verb(Some("openas"), true, false).is_none());
        assert!(MenuTarget::Selection(vec![]).intercept_verb(Some("openas"), true, false).is_none());
        assert!(MenuTarget::FolderBg(dir.clone()).intercept_verb(Some("openas"), true, false).is_none());
        assert!(MenuTarget::DesktopBg { dir: dir.clone(), top: vec![], force_shift: false }.intercept_verb(Some("openas"), true, false).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_verb_starts_in_the_folder_of_the_selection() {
        let dir = |paths: &[&str]| MenuTarget::Selection(paths.iter().map(PathBuf::from).collect()).invoke_dir().map(Path::to_path_buf);
        assert_eq!(dir(&[r"C:\work\a.txt", r"C:\work\b.txt"]), Some(PathBuf::from(r"C:\work")));
        assert_eq!(dir(&[r"C:\work\sub"]), Some(PathBuf::from(r"C:\work"))); // a folder: the one that holds it
        assert_eq!(dir(&[r"\\srv\share\d\a.txt"]), Some(PathBuf::from(r"\\srv\share\d")));
        for none in [&[r"C:\"][..], &["::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"], &[]] {
            assert_eq!(dir(none), None, "{none:?}");
        }
        assert_eq!(MenuTarget::FolderBg(PathBuf::from(r"C:\work")).invoke_dir(), Some(Path::new(r"C:\work")));
    }

    #[test]
    #[ignore = "starts a console program"]
    fn a_bat_run_from_the_menu_sees_its_own_folder() {
        super::super::init();
        let d = std::env::temp_dir().join(format!("rx-verb-dir-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (bat, out) = (d.join("where.bat"), d.join("out.txt"));
        std::fs::write(&bat, "@cd > \"%~dp0out.txt\"\r\n").unwrap();
        let target = MenuTarget::Selection(vec![bat]);
        unsafe {
            let cms = target.context_menus(HWND::default(), false, None).unwrap();
            let menu = CreatePopupMenu().unwrap();
            cms.populate(menu, CMF_NORMAL).unwrap();
            let (cm, offset) = (0..GetMenuItemCount(Some(menu))).map(|i| GetMenuItemID(menu, i) as i32)
                .filter_map(|id| cms.resolve(id))
                .find(|&(cm, offset)| command_verb_offset(cm, offset).as_deref() == Some("open")).unwrap();
            invoke_shell_verb_offset(cm, HWND::default(), offset, POINT::default(), CMIC_MASK_NOASYNC, target.invoke_dir()).ok().unwrap();
            let _ = DestroyMenu(menu);
        }
        let seen = (0..50).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            std::fs::read_to_string(&out).ok().filter(|t| !t.trim().is_empty())
        });
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(seen.unwrap().trim().to_lowercase(), d.to_string_lossy().to_lowercase());
    }

    #[test]
    fn desktop_bg_target_uses_explore_flags_bottom_extra_and_safe_verb_interception() {
        let dir = PathBuf::from(r"C:\Users\Public\Desktop");
        let target = MenuTarget::DesktopBg { dir: dir.clone(), top: vec![], force_shift: false };
        assert_eq!(target.query_flags(false), CMF_NORMAL | CMF_EXPLORE | CMF_NODEFAULT);
        assert_eq!(target.query_flags(true), CMF_NORMAL | CMF_EXPLORE | CMF_NODEFAULT | CMF_EXTENDEDVERBS);
        assert!(target.extra_at_bottom());
        assert!(target.intercept_properties());
        assert_eq!(target.invoke_dir(), Some(dir.as_path()));
        assert!(matches!(target.intercept_verb(Some("properties"), true, false), Some(MenuChoice::Custom(id)) if id == crate::MENU_PROPERTIES));
        assert!(matches!(target.intercept_verb(Some("paste"), true, false), Some(MenuChoice::Paste)));
        assert!(target.intercept_verb(Some("display"), true, false).is_none());
        assert!(target.intercept_verb(Some("personalize"), true, false).is_none());
        assert!(target.intercept_verb(Some("openas"), true, false).is_none());
    }

    /// The handler of "Send to" finds the chosen row by its position (#4086).
    #[test]
    fn popup_messages_leave_the_shells_rows_in_place() {
        use windows::Win32::UI::WindowsAndMessaging::{AppendMenuW, CreatePopupMenu, DestroyMenu, GetMenuItemCount, MF_STRING};
        let sendto = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap()).join(r"Microsoft\Windows\SendTo");
        let names: Vec<String> = std::fs::read_dir(sendto).into_iter().flatten().flatten()
            .map(|e| e.path().file_stem().unwrap().to_string_lossy().into_owned()).chain(["Compressed (zipped) folder".into()]).collect();
        unsafe {
            let m = CreatePopupMenu().unwrap();
            for (i, name) in names.iter().enumerate() {
                AppendMenuW(m, MF_STRING, i + 1, windows::core::PCWSTR(crate::w(name).as_ptr())).unwrap();
            }
            super::super::menu_util::menu_host_proc(std::ptr::null_mut(), crate::WM_INITMENUPOPUP, m.0 as usize, 0);
            assert_eq!(GetMenuItemCount(Some(m)) as usize, names.len());
            let _ = DestroyMenu(m);
        }
    }

    #[test]
    fn wait_menu_event_times_out_and_cancels_hanging_query() {
        unsafe {
            let ev = windows_sys::Win32::System::Threading::CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            let ready = Arc::new(AtomicBool::new(false));
            let cancelled = Arc::new(AtomicBool::new(false));
            assert!(!wait_menu_event(ev, &ready, &cancelled, 60));
            assert!(cancelled.load(Relaxed));
            windows_sys::Win32::Foundation::CloseHandle(ev);
        }
    }

    #[test]
    fn wait_menu_event_services_cross_sta_com_calls_to_waiting_thread() {
        use std::sync::mpsc;
        use windows::Win32::System::Com::{DATADIR_GET, IDataObject};
        use windows_sys::Win32::System::Threading::{CreateEventW, SetEvent};

        #[link(name = "ole32")]
        unsafe extern "system" {
            fn CoMarshalInterThreadInterfaceInStream(
                riid: *const GUID,
                punk: *mut c_void,
                ppstm: *mut *mut c_void,
            ) -> HRESULT;
            fn CoGetInterfaceAndReleaseStream(
                pstm: *mut c_void,
                riid: *const GUID,
                ppv: *mut *mut c_void,
            ) -> HRESULT;
        }

        let root = std::env::temp_dir().join(format!("rx-com-wait-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("sample.txt");
        std::fs::write(&file, b"clipboard data").unwrap();

        unsafe {
            let ole_ok = OleInitialize(None).is_ok();
            let data: IDataObject = selection_ui(HWND::default(), std::slice::from_ref(&file), false).unwrap();
            let mut stream_ptr: *mut c_void = std::ptr::null_mut();
            CoMarshalInterThreadInterfaceInStream(&IDataObject::IID, data.as_raw(), &mut stream_ptr).ok().unwrap();
            let stream_raw = stream_ptr as usize;

            let ev = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            let ev_raw = ev as usize;
            let ready = Arc::new(AtomicBool::new(false));
            let cancelled = Arc::new(AtomicBool::new(false));
            let (tx, rx) = mpsc::channel();

            let worker = std::thread::spawn(move || {
                let w_ole = OleInitialize(None).is_ok();
                let mut proxy_ptr: *mut c_void = std::ptr::null_mut();
                let hr = CoGetInterfaceAndReleaseStream(
                    stream_raw as *mut c_void,
                    &IDataObject::IID,
                    &mut proxy_ptr,
                );
                let res = hr.ok().and_then(|()| {
                    let proxy = IDataObject::from_raw(proxy_ptr);
                    proxy.EnumFormatEtc(DATADIR_GET.0 as u32).map(|_| ())
                });
                let _ = tx.send(res);
                SetEvent(ev_raw as windows_sys::Win32::Foundation::HANDLE);
                if w_ole {
                    OleUninitialize();
                }
            });

            let finished = wait_menu_event(ev, &ready, &cancelled, 600);
            if !finished {
                // Drain OLE messages so the worker thread can unwind before join.
                let mut msg: windows_sys::Win32::UI::WindowsAndMessaging::MSG = std::mem::zeroed();
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
                while rx.try_recv().is_err() && std::time::Instant::now() < deadline {
                    while windows_sys::Win32::UI::WindowsAndMessaging::PeekMessageW(
                        &mut msg,
                        std::ptr::null_mut(),
                        0,
                        0,
                        windows_sys::Win32::UI::WindowsAndMessaging::PM_REMOVE,
                    ) != 0
                    {
                        windows_sys::Win32::UI::WindowsAndMessaging::DispatchMessageW(&msg);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            }
            let call_res = rx.try_recv();
            let _ = worker.join();
            windows_sys::Win32::Foundation::CloseHandle(ev);
            drop(data);
            if ole_ok {
                OleUninitialize();
            }
            let _ = std::fs::remove_dir_all(&root);

            assert!(finished, "wait_menu_event timed out while servicing cross-STA COM call");
            assert!(!cancelled.load(Relaxed));
            assert!(matches!(call_res, Ok(Ok(()))), "cross-STA COM call failed: {call_res:?}");
        }
    }

    #[test]
    fn wait_menu_event_leaves_non_ole_posted_messages_untouched() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::System::Threading::CreateEventW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;

        unsafe {
            let inst = GetModuleHandleW(std::ptr::null());
            let cls = crate::w("RxWaitNonOleTest");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: inst,
                lpszClassName: cls.as_ptr(),
                ..std::mem::zeroed()
            };
            let _ = RegisterClassW(&wc);
            let dummy = CreateWindowExW(
                0,
                cls.as_ptr(),
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                inst,
                std::ptr::null(),
            );
            assert!(!dummy.is_null());

            let custom_msg = WM_USER + 42;
            assert_ne!(PostMessageW(dummy, custom_msg, 123, 456), 0);

            let ev = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            let ready = Arc::new(AtomicBool::new(false));
            let cancelled = Arc::new(AtomicBool::new(false));

            assert!(!wait_menu_event(ev, &ready, &cancelled, 60));
            assert!(cancelled.load(Relaxed));

            let mut msg: MSG = std::mem::zeroed();
            let still_queued = PeekMessageW(&mut msg, dummy, custom_msg, custom_msg, PM_REMOVE) != 0;
            windows_sys::Win32::Foundation::CloseHandle(ev);
            let _ = DestroyWindow(dummy);

            assert!(still_queued, "wait_menu_event should not dispatch non-OLE posted messages");
            assert_eq!(msg.wParam, 123);
            assert_eq!(msg.lParam, 456);
        }
    }

    #[test]
    fn query_populated_keeps_partial_shell_menus_and_rejects_empty_failures() {
        assert!(query_populated(S_OK, 0));
        assert!(query_populated(HRESULT(0x0000_0070), 24));
        assert!(query_populated(E_FAIL, 5));
        assert!(!query_populated(E_FAIL, 0));
        assert!(!query_populated(E_FAIL, -1));
    }

    #[test]
    fn bat_file_context_menu_populates_shell_verbs() {
        super::super::init();
        let d = std::env::temp_dir().join(format!("rx-bat-menu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let bat = d.join("Grammar Correct (2).bat");
        std::fs::write(&bat, "@echo off\r\necho hi\r\n").unwrap();
        unsafe {
            let cm: IContextMenu = selection_ui(HWND::default(), std::slice::from_ref(&bat), false).unwrap();
            let menu = CreatePopupMenu().unwrap();
            let hr = cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL);
            let count = GetMenuItemCount(Some(menu));
            let mut verbs = Vec::new();
            for i in 0..count.max(0) {
                let id = GetMenuItemID(menu, i);
                if (1..=0x7FFF).contains(&id)
                    && let Some(v) = command_verb(&cm, id as i32) { verbs.push(v); }
            }
            let _ = DestroyMenu(menu);
            let _ = std::fs::remove_dir_all(&d);
            assert!(query_populated(hr, count));
            assert!(count > 0);
            assert!(verbs.iter().any(|v| v == "open"), "missing open verb: {verbs:?}");
            assert!(verbs.iter().any(|v| v == "edit"), "missing edit verb: {verbs:?}");
            assert!(verbs.iter().any(|v| v == "properties"), "missing properties verb: {verbs:?}");
        }
    }
}
