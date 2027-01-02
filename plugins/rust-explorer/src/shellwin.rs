//! Makes the file manager findable as a shell window, so `SHOpenFolderAndSelectItems` ("Show in folder" in browsers, chat apps...)
//! selects the file in it. Explorer finds the window in `IShellWindows` by folder, then asks it for `Document`, the folder-view
//! service, and calls `IShellView::SelectItem`. Everything else the shell might ask for answers "not implemented".
//!
//! Only a window that already exists when the app calls is found: when there is none, Windows starts the folder's handler and
//! waits 20 s for a window of its own that never comes. So the always-running desktop process also registers stand-ins for
//! the common folders (Downloads...); their `SelectItem` opens a real window on the file.
use std::{cell::RefCell, ffi::c_void, os::windows::ffi::OsStrExt, path::{Path, PathBuf}, sync::{Arc, Mutex, OnceLock}};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, Ole::*, Variant::*}, UI::{Controls::*, Shell::{Common::ITEMIDLIST, *}, WindowsAndMessaging::*}}};

struct Reg { sw: IShellWindows, cookie: i32, live: bool, desktop_pidl: bool } // live: the window whose folder changes (not a stand-in)
thread_local! { static REG: RefCell<Vec<Reg>> = const { RefCell::new(Vec::new()) }; }
static DIR: Mutex<String> = Mutex::new(String::new());

fn nope<T>() -> Result<T> { Err(E_NOTIMPL.into()) }
fn url(dir: &str) -> String { format!("file:///{}", cur(dir).replace('\\', "/")) }
/// The folder an entry stands for: its own, or (empty) the one the live window shows now.
fn cur(dir: &str) -> String { if dir.is_empty() { DIR.lock().unwrap().clone() } else { dir.to_string() } }
fn wide(s: &std::ffi::OsStr) -> Vec<u16> { s.encode_wide().chain([0]).collect() }

pub(crate) fn norm_dir_key(s: &str) -> String {
    let low = s.replace('/', "\\").to_ascii_lowercase();
    let trimmed = low.trim_end_matches('\\');
    if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' { format!("{trimmed}\\") }
    else if trimmed.is_empty() && !low.is_empty() { "\\".into() }
    else { trimmed.to_string() }
}

fn pidl_variant(dir: &Path, desktop_pidl: bool) -> Option<VARIANT> {
    unsafe {
        let mut pidl = std::ptr::null_mut();
        if desktop_pidl {
            // Chromium parses folder names with a trailing separator through the desktop IShellFolder.
            // Windows can give that spelling a different PIDL from SHParseDisplayName's canonical one.
            let mut path = dir.to_path_buf();
            path.push("");
            let mut name = wide(path.as_os_str());
            SHGetDesktopFolder().ok()?.ParseDisplayName(
                HWND::default(), None::<&IBindCtx>, PWSTR(name.as_mut_ptr()), None, &mut pidl, std::ptr::null_mut(),
            ).ok()?;
        } else {
            let name = wide(dir.as_os_str());
            SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut pidl, 0, None).ok()?;
        }
        let variant = InitVariantFromBuffer(pidl as *const c_void, ILGetSize(Some(pidl))).ok();
        CoTaskMemFree(Some(pidl as *const c_void));
        variant
    }
}

pub(super) fn add(hwnd: isize, dir: &Path, resident: bool, desktop_pidl: bool) -> Result<()> {
    unsafe {
        let location = pidl_variant(dir, desktop_pidl).ok_or(E_INVALIDARG)?;
        let sw: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let me: IWebBrowser2 = Browser { hwnd, dir: if resident { dir.to_string_lossy().into_owned() } else { String::new() }, resident }.into();
        let cookie = sw.Register(&me.cast::<IDispatch>()?, hwnd as i32, SWC_BROWSER)?;
        if let Err(err) = sw.OnNavigate(cookie, &location) {
            let _ = sw.Revoke(cookie);
            return Err(err);
        }
        REG.with_borrow_mut(|r| r.push(Reg { sw, cookie, live: !resident, desktop_pidl }));
    }
    Ok(())
}

/// `IShellWindows::OnNavigate` updates a window's PIDL without firing `WindowRegistered`, which
/// `SHOpenFolderAndSelectItems` waits on after starting the handler. Pulse it once all PIDLs are set.
fn pulse_registered(hwnd: isize) {
    if hwnd == 0 { return; }
    unsafe {
        let Ok(sw) = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL) else { return };
        if let Ok(cookie) = sw.Register(None::<&IDispatch>, hwnd as i32, SWC_BROWSER) { let _ = sw.Revoke(cookie); }
    }
}

/// Registers both PIDL spellings for a single-window handoff stand-in and pulses `WindowRegistered`.
pub(super) fn register_transient(hwnd: isize, dir: &Path) {
    let any = [false, true].into_iter().fold(false, |ok, desk| ok | add(hwnd, dir, true, desk).is_ok());
    if any { pulse_registered(hwnd); }
}

/// The always-running desktop process: stand-ins for `dirs`, so "Show in folder" there opens a window on the file.
pub fn register_resident(dirs: &[PathBuf]) {
    // the shell may bring this window to the front; a hidden one on its own keeps the desktop where it is
    let h = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None) };
    if let Ok(h) = h {
        let mut any = false;
        for dir in dirs {
            for desktop_pidl in [false, true] { any |= add(h.0 as isize, dir, true, desktop_pidl).is_ok(); }
        }
        if any { pulse_registered(h.0 as isize); }
    }
}

/// Keep the live browser's path current even on partial success, pulse `WindowRegistered` after all
/// PIDL variants have been written via `OnNavigate`, and memoize only a complete pair.
fn publish_both(dir: &Path, publish: impl FnMut(bool) -> bool, notify: impl FnOnce()) -> bool {
    let prev = std::mem::replace(&mut *DIR.lock().unwrap(), dir.to_string_lossy().into_owned());
    let published = [false, true].map(publish); // canonical PIDL and Chromium's desktop-parsed PIDL
    if published == [false, false] { *DIR.lock().unwrap() = prev; }
    else { notify(); }
    published == [true, true]
}

#[derive(Default)]
struct WorkerState {
    pending: Option<(isize, PathBuf)>,
    revoke: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum WorkerAction {
    Idle,
    Navigate(isize, PathBuf),
    Revoke,
}

impl WorkerState {
    fn queue_navigate(&mut self, hwnd: isize, dir: PathBuf) {
        self.pending = Some((hwnd, dir));
    }

    fn queue_revoke(&mut self) {
        self.pending = None;
        self.revoke = true;
    }

    fn take_work(&mut self) -> WorkerAction {
        if self.revoke {
            self.revoke = false;
            WorkerAction::Revoke
        } else if let Some((hwnd, dir)) = self.pending.take() {
            WorkerAction::Navigate(hwnd, dir)
        } else {
            WorkerAction::Idle
        }
    }
}

struct ShellWorker {
    state: Arc<Mutex<WorkerState>>,
    event: isize, // auto-reset Win32 event HANDLE, valid for process lifetime
}

static WORKER: OnceLock<Option<ShellWorker>> = OnceLock::new();

fn publish_live(hwnd: isize, dir: &Path) -> bool {
    publish_both(dir, |desktop_pidl| {
        // Take just this live registration out while calling COM. Leave resident stand-ins alone.
        let live = REG.with_borrow_mut(|rs| rs.iter().position(|r| r.live && r.desktop_pidl == desktop_pidl).map(|i| rs.swap_remove(i)));
        let Some(r) = live else { return add(hwnd, dir, false, desktop_pidl).is_ok() };
        if let Some(loc) = pidl_variant(dir, desktop_pidl) && unsafe { r.sw.OnNavigate(r.cookie, &loc) }.is_ok() {
            REG.with_borrow_mut(|rs| rs.push(r));
            true
        } else {
            unsafe { let _ = r.sw.Revoke(r.cookie); } // a retry will register this variant afresh
            false
        }
    }, || pulse_registered(hwnd))
}

fn worker() -> Option<&'static ShellWorker> {
    WORKER.get_or_init(|| {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
            System::Threading::{CreateEventW, INFINITE},
            UI::WindowsAndMessaging::{
                DispatchMessageW, IsWindow, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx,
                PM_REMOVE, PeekMessageW, QS_ALLINPUT, TranslateMessage,
            },
        };
        const RETRY_MS: u32 = 2_000;
        const MAX_RETRIES: u8 = 3;
        let ev = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        if ev.is_null() { return None; }
        let state = Arc::new(Mutex::new(WorkerState::default()));
        let worker_state = state.clone();
        let ev_raw = ev as isize;
        let spawned = std::thread::Builder::new().name("shellwin".into()).spawn(move || {
            let _com = unsafe { crate::actions::ComGuard::init_sta() };
            // Declared after `_com` so COM proxies in `REG` always revoke before `CoUninitialize`, even on unwind.
            struct RevokeOnDrop;
            impl Drop for RevokeOnDrop {
                fn drop(&mut self) { revoke_local(); }
            }
            let _revoke = RevokeOnDrop;
            let event = ev_raw as HANDLE;
            let mut retry: Option<(isize, PathBuf, u8)> = None;
            loop {
                unsafe {
                    let mut msg: MSG = std::mem::zeroed();
                    while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                let action = worker_state.lock().unwrap_or_else(|e| e.into_inner()).take_work();
                match action {
                    WorkerAction::Revoke => {
                        retry = None;
                        revoke_local();
                        continue;
                    }
                    WorkerAction::Navigate(hwnd, dir) => {
                        retry = None;
                        if unsafe { IsWindow(hwnd as _) } == 0 {
                            revoke_local();
                            continue;
                        }
                        let ok = publish_live(hwnd, &dir);
                        let revoked = worker_state.lock().unwrap_or_else(|e| e.into_inner()).revoke;
                        if revoked || unsafe { IsWindow(hwnd as _) } == 0 {
                            revoke_local();
                        } else if !ok {
                            retry = Some((hwnd, dir, MAX_RETRIES));
                        }
                        continue;
                    }
                    WorkerAction::Idle => {}
                }
                let timeout = if retry.is_some() { RETRY_MS } else { INFINITE };
                let wait = unsafe { MsgWaitForMultipleObjectsEx(1, &event, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
                if wait == WAIT_TIMEOUT {
                    if let Some((hwnd, dir, left)) = retry.take() {
                        if left > 0 && unsafe { IsWindow(hwnd as _) } != 0 {
                            let ok = publish_live(hwnd, &dir);
                            let revoked = worker_state.lock().unwrap_or_else(|e| e.into_inner()).revoke;
                            if revoked || unsafe { IsWindow(hwnd as _) } == 0 {
                                revoke_local();
                            } else if !ok && left > 1 {
                                retry = Some((hwnd, dir, left - 1));
                            }
                        } else {
                            revoke_local();
                        }
                    }
                } else if wait != WAIT_OBJECT_0 && wait != WAIT_OBJECT_0 + 1 {
                    break;
                }
            }
        });
        if spawned.is_err() {
            unsafe { CloseHandle(ev); }
            return None;
        }
        Some(ShellWorker { state, event: ev_raw })
    }).as_ref()
}

/// Enqueues an `IShellWindows` navigation update onto the dedicated STA worker thread so out-of-proc
/// Shell COM activation never stalls the UI thread on startup or folder navigation.
/// Returns `true` when the update is enqueued; transient publish failures are retried by the worker.
pub fn navigated(hwnd: isize, dir: &Path) -> bool {
    if crate::desk() || hwnd == 0 { return false; }
    let Some(w) = worker() else { return false; };
    w.state.lock().unwrap_or_else(|e| e.into_inner()).queue_navigate(hwnd, dir.to_path_buf());
    unsafe { windows_sys::Win32::System::Threading::SetEvent(w.event as windows_sys::Win32::Foundation::HANDLE); }
    true
}

fn revoke_local() {
    for r in REG.take() { unsafe { let _ = r.sw.Revoke(r.cookie); } }
}

pub(super) fn revoke() {
    revoke_local();
    if let Some(Some(w)) = WORKER.get() {
        w.state.lock().unwrap_or_else(|e| e.into_inner()).queue_revoke();
        unsafe { windows_sys::Win32::System::Threading::SetEvent(w.event as windows_sys::Win32::Foundation::HANDLE); }
    }
}

#[implement(IWebBrowser2, IServiceProvider)]
struct Browser { hwnd: isize, dir: String, resident: bool }
impl IServiceProvider_Impl for Browser_Impl {
    fn QueryService(&self, _svc: *const GUID, riid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if unsafe { *riid == IShellBrowser::IID } {
            let sb: IShellBrowser = ShellBrowser { hwnd: self.hwnd, dir: self.dir.clone(), resident: self.resident }.into();
            return unsafe { sb.query(&*riid, out).ok() };
        }
        let v: IShellView = View { hwnd: self.hwnd, dir: self.dir.clone(), resident: self.resident }.into();
        unsafe { v.query(&*riid, out).ok() }
    }
}
impl IDispatch_Impl for Browser_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> { Ok(0) }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> { nope() }
    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> { nope() }
    fn Invoke(&self, _: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, _: *const DISPPARAMS, _: *mut VARIANT, _: *mut EXCEPINFO, _: *mut u32) -> Result<()> { nope() }
}

#[implement(IShellBrowser)]
struct ShellBrowser { hwnd: isize, dir: String, resident: bool }
impl IOleWindow_Impl for ShellBrowser_Impl {
    fn GetWindow(&self) -> Result<HWND> { Ok(HWND(self.hwnd as *mut c_void)) }
    fn ContextSensitiveHelp(&self, _: BOOL) -> Result<()> { Ok(()) }
}
impl IShellBrowser_Impl for ShellBrowser_Impl {
    fn InsertMenusSB(&self, _: HMENU, _: *mut OLEMENUGROUPWIDTHS) -> Result<()> { nope() }
    fn SetMenuSB(&self, _: HMENU, _: isize, _: HWND) -> Result<()> { Ok(()) }
    fn RemoveMenusSB(&self, _: HMENU) -> Result<()> { Ok(()) }
    fn SetStatusTextSB(&self, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn EnableModelessSB(&self, _: BOOL) -> Result<()> { Ok(()) }
    fn TranslateAcceleratorSB(&self, _: *const MSG, _: u16) -> Result<()> { nope() }
    fn BrowseObject(&self, _: *const ITEMIDLIST, _: u32) -> Result<()> { nope() }
    fn GetViewStateStream(&self, _: u32) -> Result<IStream> { nope() }
    fn GetControlWindow(&self, _: u32) -> Result<HWND> { nope() }
    fn SendControlMsg(&self, _: u32, _: u32, _: WPARAM, _: LPARAM, _: *mut LRESULT) -> Result<()> { nope() }
    fn QueryActiveShellView(&self) -> Result<IShellView> {
        Ok(View { hwnd: self.hwnd, dir: self.dir.clone(), resident: self.resident }.into())
    }
    fn OnViewWindowActive(&self, _: Ref<'_, IShellView>) -> Result<()> { Ok(()) }
    fn SetToolbarItems(&self, _: *const TBBUTTON, _: u32, _: u32) -> Result<()> { Ok(()) }
}

/// What `Document` returns: only the folder-view service is answered.
#[implement(IDispatch, IServiceProvider)]
struct Doc { hwnd: isize, dir: String, resident: bool }
impl IDispatch_Impl for Doc_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> { Ok(0) }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> { nope() }
    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> { nope() }
    fn Invoke(&self, _: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, _: *const DISPPARAMS, _: *mut VARIANT, _: *mut EXCEPINFO, _: *mut u32) -> Result<()> { nope() }
}
impl IServiceProvider_Impl for Doc_Impl {
    fn QueryService(&self, _svc: *const GUID, riid: *const GUID, out: *mut *mut c_void) -> Result<()> {
       
        let v: IShellView = View { hwnd: self.hwnd, dir: self.dir.clone(), resident: self.resident }.into();
        unsafe { v.query(&*riid, out).ok() }
    }
}

#[implement(IShellView)]
struct View { hwnd: isize, dir: String, resident: bool }
impl IOleWindow_Impl for View_Impl {
    fn GetWindow(&self) -> Result<HWND> { Ok(HWND(self.hwnd as *mut c_void)) }
    fn ContextSensitiveHelp(&self, _: BOOL) -> Result<()> { Ok(()) }
}
impl IShellView_Impl for View_Impl {
    fn TranslateAccelerator(&self, _: *const MSG) -> HRESULT { E_NOTIMPL }
    fn EnableModeless(&self, _: BOOL) -> Result<()> { Ok(()) }
    fn UIActivate(&self, _: u32) -> Result<()> { Ok(()) }
    fn Refresh(&self) -> Result<()> { Ok(()) }
    fn CreateViewWindow(&self, _: Ref<IShellView>, _: *const FOLDERSETTINGS, _: Ref<IShellBrowser>, _: *const RECT) -> Result<HWND> { nope() }
    fn DestroyViewWindow(&self) -> Result<()> { Ok(()) }
    fn GetCurrentInfo(&self) -> Result<FOLDERSETTINGS> { nope() }
    fn AddPropertySheetPages(&self, _: u32, _: LPFNSVADDPROPSHEETPAGE, _: LPARAM) -> Result<()> { nope() }
    fn SaveViewState(&self) -> Result<()> { Ok(()) }
    fn SelectItem(&self, pidl: *const ITEMIDLIST, _flags: u32) -> Result<()> {
        let path = item_path(pidl, &cur(&self.dir)).ok_or(E_FAIL)?;
        if self.resident { crate::startup::on_resident_select(&path, &cur(&self.dir))?; }
        else { crate::wm::SHELL_SELECT.post(self.hwnd, path).map_err(|_| E_FAIL)?; }
        Ok(())
    }
    fn GetItemObject(&self, _: &_SVGIO, _: *const GUID, _: *mut *mut c_void) -> Result<()> { nope() }
}

/// The file system path of the item the shell sent: relative to the folder we showed (or absolute).
fn item_path(pidl: *const ITEMIDLIST, dir: &str) -> Option<PathBuf> {
    let name = |p: *const ITEMIDLIST| unsafe {
        let s = SHGetNameFromIDList(p, SIGDN_FILESYSPATH).ok()?;
        let r = s.to_string().ok();
        CoTaskMemFree(Some(s.0 as *const c_void));
        r.map(PathBuf::from)
    };
    let dir_key = norm_dir_key(dir);
    if let Some(abs) = name(pidl)
        && abs.parent().is_some_and(|d| norm_dir_key(&d.to_string_lossy()) == dir_key)
    {
        return Some(abs);
    }
    let w = wide(std::ffi::OsStr::new(dir));
    let joined = unsafe {
        let mut base = std::ptr::null_mut();
        SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut base, 0, None).ok().and_then(|_| {
            let abs = ILCombine(Some(base), Some(pidl));
            let p = name(abs);
            ILFree(Some(abs));
            CoTaskMemFree(Some(base as *const c_void));
            p
        })
    };
    joined
        .filter(|p| p.parent().is_some_and(|d| norm_dir_key(&d.to_string_lossy()) == dir_key) || p.exists())
        .or_else(|| name(pidl))
}

// the rest of the browser interface: nothing to offer
impl IWebBrowser_Impl for Browser_Impl {
    fn GoBack(&self) -> Result<()> { nope() }
    fn GoForward(&self) -> Result<()> { nope() }
    fn GoHome(&self) -> Result<()> { nope() }
    fn GoSearch(&self) -> Result<()> { nope() }
    fn Navigate(&self, _url: &BSTR, _flags: *const windows::Win32::System::Variant::VARIANT, _targetframename: *const windows::Win32::System::Variant::VARIANT, _postdata: *const windows::Win32::System::Variant::VARIANT, _headers: *const windows::Win32::System::Variant::VARIANT) -> Result<()> { nope() }
    fn Refresh(&self) -> Result<()> { nope() }
    fn Refresh2(&self, _level: *const windows::Win32::System::Variant::VARIANT) -> Result<()> { nope() }
    fn Stop(&self) -> Result<()> { nope() }
    fn Application(&self) -> Result<windows::Win32::System::Com::IDispatch> { nope() }
    fn Parent(&self) -> Result<windows::Win32::System::Com::IDispatch> { nope() }
    fn Container(&self) -> Result<windows::Win32::System::Com::IDispatch> { nope() }
    fn Document(&self) -> Result<IDispatch> { Ok(Doc { hwnd: self.hwnd, dir: self.dir.clone(), resident: self.resident }.into()) }
    fn TopLevelContainer(&self) -> Result<VARIANT_BOOL> { nope() } fn Type(&self) -> Result<BSTR> { nope() }
    fn Left(&self) -> Result<i32> { nope() } fn SetLeft(&self, _: i32) -> Result<()> { nope() }
    fn Top(&self) -> Result<i32> { nope() } fn SetTop(&self, _: i32) -> Result<()> { nope() }
    fn Width(&self) -> Result<i32> { nope() } fn SetWidth(&self, _: i32) -> Result<()> { nope() }
    fn Height(&self) -> Result<i32> { nope() } fn SetHeight(&self, _: i32) -> Result<()> { nope() }
    fn LocationName(&self) -> Result<BSTR> { Ok(BSTR::from(url(&self.dir))) }
    fn LocationURL(&self) -> Result<BSTR> { Ok(BSTR::from(url(&self.dir))) }
    fn Busy(&self) -> Result<VARIANT_BOOL> { nope() }
}
impl IWebBrowserApp_Impl for Browser_Impl {
    fn Quit(&self) -> Result<()> { nope() } fn ClientToWindow(&self, _: *mut i32, _: *mut i32) -> Result<()> { nope() }
    fn PutProperty(&self, _: &BSTR, _: &VARIANT) -> Result<()> { nope() } fn GetProperty(&self, _: &BSTR) -> Result<VARIANT> { nope() }
    fn Name(&self) -> Result<BSTR> { nope() } fn HWND(&self) -> Result<SHANDLE_PTR> { Ok(SHANDLE_PTR(self.hwnd)) }
    fn FullName(&self) -> Result<BSTR> { nope() } fn Path(&self) -> Result<BSTR> { nope() }
    fn Visible(&self) -> Result<VARIANT_BOOL> { Ok(VARIANT_TRUE) } fn SetVisible(&self, _: VARIANT_BOOL) -> Result<()> { nope() }
    fn StatusBar(&self) -> Result<VARIANT_BOOL> { nope() } fn SetStatusBar(&self, _: VARIANT_BOOL) -> Result<()> { nope() }
    fn StatusText(&self) -> Result<BSTR> { nope() } fn SetStatusText(&self, _: &BSTR) -> Result<()> { nope() }
    fn ToolBar(&self) -> Result<i32> { nope() } fn SetToolBar(&self, _: i32) -> Result<()> { nope() }
    fn MenuBar(&self) -> Result<VARIANT_BOOL> { nope() } fn SetMenuBar(&self, _: VARIANT_BOOL) -> Result<()> { nope() }
    fn FullScreen(&self) -> Result<VARIANT_BOOL> { nope() } fn SetFullScreen(&self, _: VARIANT_BOOL) -> Result<()> { nope() }
}
impl IWebBrowser2_Impl for Browser_Impl {
    fn Navigate2(&self, _: *const VARIANT, _: *const VARIANT, _: *const VARIANT, _: *const VARIANT, _: *const VARIANT) -> Result<()> { nope() }
    fn QueryStatusWB(&self, _: OLECMDID) -> Result<OLECMDF> { nope() }
    fn ExecWB(&self, _: OLECMDID, _: OLECMDEXECOPT, _: *const VARIANT, _: *mut VARIANT) -> Result<()> { nope() }
    fn ShowBrowserBar(&self, _: *const VARIANT, _: *const VARIANT, _: *const VARIANT) -> Result<()> { nope() }
    fn ReadyState(&self) -> Result<READYSTATE> { nope() }
    fn Offline(&self) -> Result<VARIANT_BOOL> { nope() } fn SetOffline(&self, _: VARIANT_BOOL) -> Result<()> { nope() }
    fn Silent(&self) -> Result<VARIANT_BOOL> { nope() } fn SetSilent(&self, _: VARIANT_BOOL) -> Result<()> { nope() }
    fn RegisterAsBrowser(&self) -> Result<VARIANT_BOOL> { nope() } fn SetRegisterAsBrowser(&self, _: VARIANT_BOOL) -> Result<()> { nope() }
    fn RegisterAsDropTarget(&self) -> Result<VARIANT_BOOL> { nope() } fn SetRegisterAsDropTarget(&self, _: VARIANT_BOOL) -> Result<()> { nope() }
    fn TheaterMode(&self) -> Result<VARIANT_BOOL> { nope() } fn SetTheaterMode(&self, _: VARIANT_BOOL) -> Result<()> { nope() }
    fn AddressBar(&self) -> Result<VARIANT_BOOL> { nope() } fn SetAddressBar(&self, _: VARIANT_BOOL) -> Result<()> { nope() }
    fn Resizable(&self) -> Result<VARIANT_BOOL> { nope() } fn SetResizable(&self, _: VARIANT_BOOL) -> Result<()> { nope() }
}

#[cfg(test)]
mod tests {
    use super::norm_dir_key;

    #[test]
    fn dir_keys_ignore_trailing_slashes_except_drive_root() {
        assert_eq!(norm_dir_key(r"C:\"), r"c:\");
        assert_eq!(norm_dir_key(r"c:/"), r"c:\");
        assert_eq!(norm_dir_key(r"D:\Games\"), r"d:\games");
        assert_eq!(norm_dir_key(r"d:/games"), r"d:\games");
    }

    #[test]
    fn partial_navigation_keeps_the_live_path_and_notifies_after_both_pidls() {
        let _lock = crate::wm::LISTING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = super::DIR.lock().unwrap().clone();
        let dir = std::path::Path::new(r"C:\Current");
        for missing in [false, true] {
            *super::DIR.lock().unwrap() = r"C:\Old".into();
            let events = std::cell::RefCell::new(Vec::new());
            assert!(!super::publish_both(
                dir,
                |desktop| { events.borrow_mut().push(if desktop { "desk" } else { "canon" }); desktop != missing },
                || events.borrow_mut().push("notify"),
            ));
            assert_eq!(*events.borrow(), ["canon", "desk", "notify"]);
            assert_eq!(super::cur(""), r"C:\Current");
            let retry = std::cell::RefCell::new(Vec::new());
            assert!(super::publish_both(
                dir,
                |desktop| { retry.borrow_mut().push(if desktop { "desk" } else { "canon" }); true },
                || retry.borrow_mut().push("notify"),
            ), "both variants are ready on retry");
            assert_eq!(*retry.borrow(), ["canon", "desk", "notify"]);
        }
        *super::DIR.lock().unwrap() = prev;
    }

    #[test]
    fn failed_navigation_restores_previous_registered_dir_without_notifying() {
        let _lock = crate::wm::LISTING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = super::DIR.lock().unwrap().clone();
        *super::DIR.lock().unwrap() = r"C:\Registered".into();
        let target = std::path::Path::new(r"C:\FailedTarget");
        let mut notified = false;
        assert!(!super::navigated(0, target));
        assert!(!super::publish_both(target, |_| false, || notified = true));
        assert!(!notified);
        assert_eq!(super::DIR.lock().unwrap().as_str(), r"C:\Registered");
        *super::DIR.lock().unwrap() = prev;
    }

    #[test]
    fn worker_state_coalesces_navigations_and_prioritizes_revoke() {
        use super::{WorkerAction, WorkerState};
        use std::path::PathBuf;
        let mut s = WorkerState::default();
        assert_eq!(s.take_work(), WorkerAction::Idle);
        s.queue_navigate(1, PathBuf::from(r"C:\First"));
        s.queue_navigate(1, PathBuf::from(r"C:\Second"));
        assert_eq!(s.take_work(), WorkerAction::Navigate(1, PathBuf::from(r"C:\Second")));
        assert_eq!(s.take_work(), WorkerAction::Idle);

        s.queue_navigate(1, PathBuf::from(r"C:\Stale"));
        s.queue_revoke();
        s.queue_navigate(2, PathBuf::from(r"C:\Fresh"));
        assert_eq!(s.take_work(), WorkerAction::Revoke);
        assert_eq!(s.take_work(), WorkerAction::Navigate(2, PathBuf::from(r"C:\Fresh")));
        assert_eq!(s.take_work(), WorkerAction::Idle);
    }
}
