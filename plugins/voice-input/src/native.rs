use std::ffi::c_void;
pub type Handle = isize;
pub use windows_sys::Win32::Foundation::{POINT as Point, RECT as Rect};
pub use windows_sys::Win32::UI::WindowsAndMessaging::MSG as Msg;
pub fn register_class(name: *const u16, proc: unsafe extern "system" fn(windows_sys::Win32::Foundation::HWND, u32, usize, isize) -> isize,
    instance: Handle, icon: Handle, background: Handle) -> u16 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{RegisterClassW, WNDCLASSW};
    let class = WNDCLASSW {
        lpfnWndProc: Some(proc), hInstance: instance as _, hIcon: icon as _,
        lpszClassName: name, hbrBackground: background as _, ..Default::default()
    };
    unsafe { RegisterClassW(&class) }
}
pub use windows_sys::Win32::UI::WindowsAndMessaging::GUITHREADINFO as GuiInfo;
#[link(name = "user32")]
unsafe extern "system" {
    pub fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Handle,
        menu: Handle,
        inst: Handle,
        param: *mut c_void,
    ) -> Handle;
    pub fn DefWindowProcW(h: Handle, m: u32, w: usize, l: isize) -> isize;
    pub fn TranslateMessage(m: *const Msg) -> i32;
    pub fn DispatchMessageW(m: *const Msg) -> isize;
    pub fn SetTimer(h: Handle, id: usize, ms: u32, cb: usize) -> usize;
    pub fn GetForegroundWindow() -> Handle;
    pub fn GetWindowThreadProcessId(h: Handle, pid: *mut u32) -> u32;
    pub fn GetGUIThreadInfo(id: u32, info: *mut GuiInfo) -> i32;
    pub fn GetWindowRect(h: Handle, rect: *mut Rect) -> i32;
    pub fn ClientToScreen(h: Handle, pt: *mut Point) -> i32;
    pub fn SetWindowPos(
        h: Handle,
        after: Handle,
        x: i32,
        y: i32,
        w: i32,
        height: i32,
        flags: u32,
    ) -> i32;
    pub fn ShowWindow(h: Handle, cmd: i32) -> i32;
    pub fn PostMessageW(h: Handle, m: u32, w: usize, l: isize) -> i32;
    pub fn PostQuitMessage(code: i32);
    pub fn MessageBoxW(h: Handle, text: *const u16, title: *const u16, flags: u32) -> i32;
    pub fn InvalidateRect(h: Handle, rect: *const Rect, erase: i32) -> i32;
    pub fn BeginPaint(h: Handle, paint: *mut Paint) -> Handle;
    pub fn EndPaint(h: Handle, paint: *const Paint) -> i32;
    pub fn DrawTextW(dc: Handle, s: *const u16, n: i32, rect: *mut Rect, flags: u32) -> i32;
    pub fn SetWindowTextW(h: Handle, s: *const u16) -> i32;
}
pub use windows_sys::Win32::Graphics::Gdi::PAINTSTRUCT as Paint;
#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateSolidBrush(color: u32) -> Handle;
    pub fn DeleteObject(obj: Handle) -> i32;
    pub fn SetTextColor(dc: Handle, color: u32) -> u32;
    pub fn SetBkMode(dc: Handle, mode: i32) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> Handle;
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn SendMessageW(h: Handle, m: u32, w: usize, l: isize) -> isize;
    pub fn EnableWindow(h: Handle, enable: i32) -> i32;
    pub fn IsWindowVisible(h: Handle) -> i32;
    pub fn IsDialogMessageW(h: Handle, msg: *mut Msg) -> i32;
    pub fn SetForegroundWindow(h: Handle) -> i32;
    pub fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn GetStockObject(index: i32) -> Handle;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn CreateMutexW(attrs: *mut c_void, initial: i32, name: *const u16) -> Handle;
    pub fn GetLastError() -> u32;
    pub fn CloseHandle(h: Handle) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn GetWindowTextLengthW(h: Handle) -> i32;
    pub fn GetWindowTextW(h: Handle, text: *mut u16, max: i32) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn LoadIconW(instance: Handle, name: *const u16) -> Handle;
}

pub fn application_icon(instance: Handle) -> Handle {
    unsafe { LoadIconW(instance, std::ptr::without_provenance::<u16>(1)) }
}
