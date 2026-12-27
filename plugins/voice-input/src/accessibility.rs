use crate::native::*;
use std::ffi::c_void;
use std::hash::{Hash, Hasher};

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
#[repr(C)]
struct Variant {
    vt: u16,
    reserved: [u16; 3],
    value: [u64; 2],
}
impl Variant {
    fn empty() -> Self {
        Self {
            vt: 0,
            reserved: [0; 3],
            value: [0; 2],
        }
    }
    fn boolean(&self) -> Option<bool> {
        (self.vt == 11).then_some(self.value[0] as u16 != 0)
    }
}
impl Drop for Variant {
    fn drop(&mut self) {
        unsafe {
            VariantClear(self);
        }
    }
}
#[link(name = "oleaut32")]
unsafe extern "system" {
    fn VariantClear(v: *mut Variant) -> i32;
    fn SafeArrayGetLBound(a: *mut c_void, d: u32, b: *mut i32) -> i32;
    fn SafeArrayGetUBound(a: *mut c_void, d: u32, b: *mut i32) -> i32;
    fn SafeArrayAccessData(a: *mut c_void, p: *mut *mut c_void) -> i32;
    fn SafeArrayUnaccessData(a: *mut c_void) -> i32;
    fn SafeArrayDestroy(a: *mut c_void) -> i32;
}
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(p: *mut c_void, flags: u32) -> i32;
    fn CoCreateInstance(
        c: *const Guid,
        o: *mut c_void,
        ctx: u32,
        i: *const Guid,
        out: *mut *mut c_void,
    ) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn GetClassNameW(h: Handle, name: *mut u16, size: i32) -> i32;
    fn GetWindowLongPtrW(h: Handle, index: i32) -> isize;
    fn MonitorFromPoint(point: Point, flags: u32) -> Handle;
    fn GetMonitorInfoW(monitor: Handle, info: *mut MonitorInfo) -> i32;
}
#[repr(C)]
#[derive(Default)]
struct MonitorInfo {
    size: u32,
    monitor: Rect,
    work: Rect,
    flags: u32,
}

pub struct Focused {
    pub target: (Handle, u64),
    pub bounds: Option<Rect>,
}
unsafe fn method(p: *mut c_void, n: usize) -> *const c_void {
    unsafe { *(*(p as *mut *mut *const c_void)).add(n) }
}
unsafe fn release(p: *mut c_void) {
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(method(p, 2));
        f(p);
    }
}
unsafe fn property(e: *mut c_void, id: i32) -> Variant {
    unsafe {
        let get: unsafe extern "system" fn(*mut c_void, i32, i32, *mut Variant) -> i32 =
            std::mem::transmute(method(e, 11));
        let mut v = Variant::empty();
        if get(e, id, 1, &mut v) < 0 {
            return Variant::empty();
        }
        v
    }
}
unsafe fn runtime_id(e: *mut c_void) -> Option<u64> {
    unsafe {
        let get: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(method(e, 4));
        let mut a = std::ptr::null_mut();
        if get(e, &mut a) < 0 || a.is_null() {
            return None;
        }
        let (mut lo, mut hi, mut p) = (0, 0, std::ptr::null_mut());
        let mut result = None;
        if SafeArrayGetLBound(a, 1, &mut lo) >= 0
            && SafeArrayGetUBound(a, 1, &mut hi) >= 0
            && hi >= lo
            && hi - lo < 256
            && SafeArrayAccessData(a, &mut p) >= 0
        {
            if !p.is_null() {
                let ids = std::slice::from_raw_parts(p as *const i32, (hi - lo + 1) as usize);
                let mut h = std::collections::hash_map::DefaultHasher::new();
                ids.hash(&mut h);
                result = Some(h.finish());
            }
            SafeArrayUnaccessData(a);
        }
        SafeArrayDestroy(a);
        result
    }
}
unsafe fn bounds(e: *mut c_void) -> Option<Rect> {
    unsafe {
        let v = property(e, 30001);
        if v.vt != (0x2000 | 5) {
            return None;
        }
        let a = v.value[0] as *mut c_void;
        let (mut lo, mut hi, mut p) = (0, 0, std::ptr::null_mut());
        if a.is_null()
            || SafeArrayGetLBound(a, 1, &mut lo) < 0
            || SafeArrayGetUBound(a, 1, &mut hi) < 0
            || hi - lo != 3
            || SafeArrayAccessData(a, &mut p) < 0
        {
            return None;
        }
        let mut result = None;
        if !p.is_null() {
            let b = std::slice::from_raw_parts(p as *const f64, 4);
            if b.iter().all(|n| n.is_finite() && n.abs() < 1_000_000.0) && b[2] > 0.0 && b[3] > 0.0
            {
                result = Some(Rect {
                    left: b[0] as i32,
                    top: b[1] as i32,
                    right: (b[0] + b[2]) as i32,
                    bottom: (b[1] + b[3]) as i32,
                });
            }
        }
        SafeArrayUnaccessData(a);
        result
    }
}
// Document controls can expose editability through the text range instead of ValuePattern.
unsafe fn text_read_only(e: *mut c_void) -> Option<bool> {
    unsafe {
        let iid = Guid(
            0x32eba289,
            0x3583,
            0x42c9,
            [0x9c, 0x59, 0x3b, 0x6d, 0x9a, 0x1e, 0x9b, 0x6a],
        );
        let get: unsafe extern "system" fn(*mut c_void, i32, *const Guid, *mut *mut c_void) -> i32 =
            std::mem::transmute(method(e, 14));
        let mut pattern = std::ptr::null_mut();
        if get(e, 10014, &iid, &mut pattern) < 0 || pattern.is_null() {
            return None;
        }
        let document: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(method(pattern, 7));
        let mut range = std::ptr::null_mut();
        let mut result = None;
        if document(pattern, &mut range) >= 0 && !range.is_null() {
            let attr: unsafe extern "system" fn(*mut c_void, i32, *mut Variant) -> i32 =
                std::mem::transmute(method(range, 9));
            let mut v = Variant::empty();
            if attr(range, 40015, &mut v) >= 0 {
                result = v.boolean();
            }
            release(range);
        }
        release(pattern);
        result
    }
}
unsafe fn native_edit(hwnd: Handle) -> Option<Focused> {
    unsafe {
        let tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
        let mut g = GuiInfo {
            size: std::mem::size_of::<GuiInfo>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(tid, &mut g) == 0 || g.focus == 0 {
            return None;
        }
        let mut name = [0u16; 128];
        let n = GetClassNameW(g.focus, name.as_mut_ptr(), name.len() as i32);
        if n <= 0 {
            return None;
        }
        let class = String::from_utf16_lossy(&name[..n as usize]).to_ascii_lowercase();
        if class != "edit" && !class.starts_with("richedit") && !class.starts_with("richeredit") {
            return None;
        }
        // ES_READONLY and ES_PASSWORD
        if GetWindowLongPtrW(g.focus, -16) & (0x0800 | 0x0020) != 0 {
            return None;
        }
        let mut rect = Rect::default();
        let bounds = (GetWindowRect(g.focus, &mut rect) != 0).then_some(rect);
        Some(Focused {
            target: (hwnd, g.focus as u64),
            bounds,
        })
    }
}
pub fn editable() -> Option<Focused> {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut pid = 0;
        if hwnd == 0 {
            return None;
        }
        GetWindowThreadProcessId(hwnd, &mut pid);
        // Settings and the overlay must never be treated as insertion targets.
        if pid == 0 || pid == GetCurrentProcessId() {
            return None;
        }
        thread_local! { static INIT: () = unsafe { CoInitializeEx(std::ptr::null_mut(), 2); }; }
        INIT.with(|_| ());
        let cls = Guid(
            0xff48dba4,
            0x60ef,
            0x4201,
            [0xaa, 0x87, 0x54, 0x10, 0x3e, 0xef, 0x59, 0x4e],
        );
        let iid = Guid(
            0x30cbe57d,
            0xd9d0,
            0x452a,
            [0xab, 0x13, 0x7a, 0xc5, 0xac, 0x48, 0x25, 0xee],
        );
        let mut a = std::ptr::null_mut();
        if CoCreateInstance(&cls, std::ptr::null_mut(), 1, &iid, &mut a) < 0 || a.is_null() {
            return native_edit(hwnd);
        }
        let focus: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(method(a, 8));
        let mut e = std::ptr::null_mut();
        let mut result = None;
        let mut blocked = false;
        if focus(a, &mut e) >= 0 && !e.is_null() {
            let kind = property(e, 30003);
            let kind = (kind.vt == 3).then_some(kind.value[0] as i32);
            let password = property(e, 30019).boolean();
            let enabled = property(e, 30010).boolean();
            let offscreen = property(e, 30022).boolean();
            blocked = password == Some(true) || enabled == Some(false) || offscreen == Some(true);
            if !blocked && password == Some(false) && matches!(kind, Some(50004 | 50030)) {
                let ro = property(e, 30046).boolean().or_else(|| text_read_only(e));
                blocked = ro == Some(true);
                let writable = ro == Some(false) || (kind == Some(50004) && ro.is_none());
                if writable {
                    if let Some(id) = runtime_id(e) {
                        result = Some(Focused {
                            target: (hwnd, id),
                            bounds: bounds(e),
                        });
                    }
                }
            }
            release(e);
        }
        release(a);
        if result.is_some() || blocked {
            result
        } else {
            native_edit(hwnd)
        }
    }
}
pub fn fit_to_monitor(x: i32, y: i32, width: i32, height: i32, bounds: Option<Rect>) -> (i32, i32) {
    unsafe {
        let anchor = bounds.map_or(Point { x, y }, |b| Point {
            x: b.left + (b.right - b.left) / 2,
            y: b.top,
        });
        let monitor = MonitorFromPoint(anchor, 2);
        let mut info = MonitorInfo {
            size: std::mem::size_of::<MonitorInfo>() as u32,
            ..Default::default()
        };
        if monitor == 0 || GetMonitorInfoW(monitor, &mut info) == 0 {
            return (x, y);
        }
        let r = info.work;
        let x = if x + width > r.right {
            bounds.map_or(r.right - width, |b| b.right - width - 4)
        } else {
            x
        };
        (
            x.clamp(r.left, (r.right - width).max(r.left)),
            y.clamp(r.top, (r.bottom - height).max(r.top)),
        )
    }
}
