#![cfg_attr(windows, windows_subsystem = "windows")]
#[allow(dead_code)]
#[path = "../../src/native.rs"] mod native;
use native::*;
use std::cell::Cell;
thread_local! {
    static FIELDS: Cell<[Handle; 4]> = const { Cell::new([0; 4]) };
    static STEP: Cell<usize> = const { Cell::new(0) };
    static TICKS: Cell<usize> = const { Cell::new(0) };
    static FAILED: Cell<bool> = const { Cell::new(false) };
}
#[link(name="user32")]
unsafe extern "system" {
    fn SetFocus(hwnd: Handle) -> Handle;
    fn DestroyWindow(hwnd: Handle) -> i32;
    fn GetFocus() -> Handle;
    fn IsWindowVisible(hwnd: Handle) -> i32;
    fn GetDlgCtrlID(hwnd: Handle) -> i32;
}
#[link(name="kernel32")]
unsafe extern "system" { fn LoadLibraryW(name: *const u16) -> Handle; }
unsafe extern "system" fn wnd(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        match msg {
            1 => {
                let edit = CreateWindowExW(0x200, wide("EDIT").as_ptr(), wide("").as_ptr(),
                    0x50010080, 20, 50, 440, 32, hwnd, 1, GetModuleHandleW(std::ptr::null()), std::ptr::null_mut());
                CreateWindowExW(0, wide("STATIC").as_ptr(), wide("Edit / rich / read-only / password").as_ptr(),
                    0x50000000, 20, 20, 300, 22, hwnd, 2, GetModuleHandleW(std::ptr::null()), std::ptr::null_mut());
                LoadLibraryW(wide("Msftedit.dll").as_ptr());
                let mut fields = [edit, 0, 0, 0];
                for (class, style, y, id) in [
                    ("RICHEDIT50W", 0x50010044, 94, 3),
                    ("EDIT", 0x50010880, 148, 4),
                    ("EDIT", 0x500100a0, 192, 5),
                ] {
                    fields[(id - 2) as usize] = CreateWindowExW(0x200, wide(class).as_ptr(), wide("").as_ptr(), style,
                        20, y, 440, 32, hwnd, id, GetModuleHandleW(std::ptr::null()), std::ptr::null_mut());
                }
                FIELDS.with(|f| f.set(fields));
                SetFocus(edit);
                SetTimer(hwnd, 1, 1000, 0);
                0
            }
            0x113 => {
                let timed_out = TICKS.with(|n| { n.set(n.get() + 1); n.get() > 15 });
                if timed_out {
                    FAILED.with(|f| f.set(true));
                    DestroyWindow(hwnd);
                    return 0;
                }
                if GetForegroundWindow() != hwnd { return 0; }
                let overlay = FindWindowW(wide("WinRustVoiceInput").as_ptr(), std::ptr::null());
                let visible = overlay != 0 && IsWindowVisible(overlay) != 0;
                let settings = FindWindowW(wide("WinRustVoiceSettings").as_ptr(), std::ptr::null());
                let settings_visible = settings != 0 && IsWindowVisible(settings) != 0;
                let focus_id = GetDlgCtrlID(GetFocus());
                STEP.with(|step| {
                    let expected = [1, 3, 4, 5][step.get()];
                    if focus_id != expected || visible != (expected == 1 || expected == 3) {
                        FAILED.with(|f| f.set(true));
                    }
                });
                let mut bounds = Rect::default();
                if visible { GetWindowRect(overlay, &mut bounds); }
                let line = format!("focus_id={focus_id} overlay_visible={visible} settings_visible={settings_visible} size={}x{}\n",
                    bounds.right-bounds.left, bounds.bottom-bounds.top);
                let path = std::env::temp_dir().join("voice-input-focus-test.log");
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                    let _ = f.write_all(line.as_bytes());
                }
                STEP.with(|step| {
                    let next = step.get() + 1;
                    step.set(next);
                    if next >= 4 { DestroyWindow(hwnd); }
                    else { FIELDS.with(|f| { SetFocus(f.get()[next]); }); }
                });
                0
            }
            2 => { PostQuitMessage(0); 0 }
            0x10 => { DestroyWindow(hwnd); 0 }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}
fn main() {
    let _ = std::fs::remove_file(std::env::temp_dir().join("voice-input-focus-test.log"));
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let name = wide("VoiceInputFocusTest");
        let class = Class { style:0, proc:Some(wnd), cls_extra:0, wnd_extra:0, instance:inst,
            icon:0, cursor:0, background:6, menu:std::ptr::null(), name:name.as_ptr() };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(0, name.as_ptr(), wide("Voice Input — test field").as_ptr(),
            0x10cf0000, i32::MIN, i32::MIN, 520, 280, 0, 0, inst, std::ptr::null_mut());
        if hwnd == 0 { return; }
        let mut msg = Msg::default();
        while winrust_common::msg::next(&mut msg) { TranslateMessage(&msg); DispatchMessageW(&msg); }
    }
    let passed = !FAILED.with(Cell::get) && STEP.with(Cell::get) == 4;
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true)
        .open(std::env::temp_dir().join("voice-input-focus-test.log")) {
        let _ = writeln!(f, "passed={passed}");
    }
    if !passed { std::process::exit(1); }
}
