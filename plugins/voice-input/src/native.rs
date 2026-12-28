use std::ffi::c_void;
pub type Handle = isize;
pub type Proc = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[repr(C)]
#[derive(Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
pub use windows_sys::Win32::UI::WindowsAndMessaging::MSG as Msg;
#[repr(C)]
pub struct Class {
    pub style: u32,
    pub proc: Option<Proc>,
    pub cls_extra: i32,
    pub wnd_extra: i32,
    pub instance: Handle,
    pub icon: Handle,
    pub cursor: Handle,
    pub background: Handle,
    pub menu: *const u16,
    pub name: *const u16,
}
#[repr(C)]
#[derive(Default)]
pub struct GuiInfo {
    pub size: u32,
    pub flags: u32,
    pub active: Handle,
    pub focus: Handle,
    pub capture: Handle,
    pub menu: Handle,
    pub move_size: Handle,
    pub caret: Handle,
    pub caret_rect: Rect,
}
#[link(name = "user32")]
unsafe extern "system" {
    pub fn RegisterClassW(c: *const Class) -> u16;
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
#[repr(C)]
#[derive(Default)]
pub struct Paint {
    pub dc: Handle,
    pub erase: i32,
    pub rect: Rect,
    pub restore: i32,
    pub inc_update: i32,
    pub reserved: [u8; 32],
}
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
