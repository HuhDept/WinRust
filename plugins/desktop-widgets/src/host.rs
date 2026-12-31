//! Hidden control window: message loop host, minute timer, power/session/network notifications and startup.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::*};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::NetworkManagement::IpHelper::{CancelMibChangeNotify2, NotifyIpInterfaceChange, MIB_IPINTERFACE_ROW, MIB_NOTIFICATION_TYPE};
use windows_sys::Win32::Networking::WinSock::AF_UNSPEC;
use windows_sys::Win32::System::Power::{RegisterPowerSettingNotification, UnregisterPowerSettingNotification, POWERBROADCAST_SETTING};
use windows_sys::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winrust_common::widgets::{self, Kind, ALL};
use crate::app;
use crate::providers::{apps, calendar, cleanup, focus, github, media, notes, screentime, sysinfo, weather};
use crate::window;

const WM_NET: u32 = WM_APP + 4;
const TID_CLOCK: usize = 1;
const TID_TICK: usize = 2;
const TID_FOCUS: usize = 3;
const TID_SEC: usize = 4;
/// `GUID_CONSOLE_DISPLAY_STATE`.
const GUID_DISPLAY: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);

static LAST_DAY: AtomicU32 = AtomicU32::new(0);
static POWER_NOTIFY: AtomicIsize = AtomicIsize::new(0);
static NET_NOTIFY: AtomicIsize = AtomicIsize::new(0);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn check_fullscreen() {
    app::set_fullscreen(crate::fullscreen::active());
}

fn same_guid(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

fn day_key() -> u32 {
    let mut st = unsafe { std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>() };
    unsafe { GetLocalTime(&mut st) };
    st.wYear as u32 * 10_000 + st.wMonth as u32 * 100 + st.wDay as u32
}

fn arm_clock(hwnd: HWND) {
    let mut st = unsafe { std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>() };
    unsafe { GetLocalTime(&mut st) };
    let elapsed = st.wSecond as u32 * 1000 + st.wMilliseconds as u32;
    let wait = (60_000 - elapsed).clamp(300, 60_000);
    unsafe { SetTimer(hwnd, TID_CLOCK, wait, None) };
}

unsafe extern "system" fn net_callback(_context: *const c_void, _row: *const MIB_IPINTERFACE_ROW, _event: MIB_NOTIFICATION_TYPE) {
    let h = app::ctrl_hwnd();
    if h != 0 {
        unsafe { PostMessageW(h as HWND, WM_NET, 0, 0) };
    }
}

fn arm_focus(hwnd: HWND) { unsafe { if focus::running() { SetTimer(hwnd, TID_FOCUS, 1000, None); } else { KillTimer(hwnd, TID_FOCUS); } } }

/// The Clock seconds rail only ticks while the session is active; paused/locked/fullscreen kills its timer.
fn arm_sec(hwnd: HWND) { unsafe { if app::paused() { KillTimer(hwnd, TID_SEC); } else { SetTimer(hwnd, TID_SEC, 1000, None); } } }

/// Applies provider settings after startup or a widgets.txt change.
fn sync_workers(hwnd: HWND) {
    focus::configure(app::focus_mode());
    arm_focus(hwnd);
    let (gh_on, gh_user) = app::github_config();
    github::configure(gh_on, gh_user);
    screentime::set_enabled(app::screen_time_enabled());
    if app::widget_state(Kind::Notes).on {
        notes::reload();
    }
    if app::widget_state(Kind::Apps).on {
        apps::reload();
    }
    if app::widget_state(Kind::Cleanup).on {
        cleanup::scan();
    }
}

fn on_resume() {
    weather::refresh();
    github::refresh();
    app::apply_config(true);
    let h = app::ctrl_hwnd();
    if h != 0 {
        arm_clock(h as HWND);
        arm_sec(h as HWND);
    }
}

unsafe extern "system" fn ctrl_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if msg == widgets::changed_msg() {
            app::reload_cfg();
            app::apply_config(true);
            weather::tick();
            sync_workers(hwnd);
            return 0;
        } else if msg == widgets::quit_msg() {
            DestroyWindow(hwnd);
            return 0;
        } else if msg == winrust_common::style::msg() {
            winrust_common::style::reload();
            app::apply_config(true);
            return 0;
        }
        match msg {
            WM_TIMER => {
                match wparam {
                    TID_CLOCK => {
                        arm_clock(hwnd);
                        let key = day_key();
                        let prev = LAST_DAY.swap(key, AcqRel);
                        if !app::paused() {
                            window::repaint_kind(Kind::Clock);
                            window::repaint_kind(Kind::Prayer);
                            if prev != 0 && prev != key {
                                calendar::reset_selection();
                                window::repaint_kind(Kind::Calendar);
                            }
                        }
                    }
                    TID_TICK => {
                        check_fullscreen();
                        arm_sec(hwnd);
                        if !app::paused() {
                            weather::tick();
                            github::tick();
                            cleanup::tick();
                        }
                    }
                    TID_SEC => {
                        if !app::paused() {
                            window::repaint_kind(Kind::Clock);
                        }
                    }
                    TID_FOCUS => {
                        if focus::advance() {
                            SetTimer(hwnd, TID_FOCUS, 1000, None);
                        } else {
                            KillTimer(hwnd, TID_FOCUS);
                        }
                        if !app::paused() {
                            window::repaint_kind(Kind::Focus);
                        }
                    }
                    _ => {}
                }
                0
            }
            app::WM_DATA => {
                if let Some(&kind) = ALL.get(wparam) {
                    if kind == Kind::Battery {
                        app::apply_config(false);
                    }
                    if kind == Kind::Focus {
                        arm_focus(hwnd);
                    }
                    if !app::paused() {
                        window::repaint_kind(kind);
                    }
                }
                0
            }
            app::WM_APPLY => {
                app::reload_cfg();
                app::apply_config(true);
                weather::tick();
                sync_workers(hwnd);
                0
            }
            WM_NET => {
                weather::refresh();
                0
            }
            WM_POWERBROADCAST => {
                match wparam as u32 {
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => on_resume(),
                    PBT_POWERSETTINGCHANGE => {
                        let pbs = lparam as *const POWERBROADCAST_SETTING;
                        if !pbs.is_null() && same_guid(&(*pbs).PowerSetting, &GUID_DISPLAY) && (*pbs).DataLength >= 4 {
                            let state = std::ptr::read_unaligned((*pbs).Data.as_ptr() as *const u32);
                            app::set_display_off(state == 0);
                            arm_sec(hwnd);
                        }
                    }
                    _ => {}
                }
                1
            }
            WM_WTSSESSION_CHANGE => {
                match wparam as u32 {
                    WTS_SESSION_LOCK => app::set_locked(true),
                    WTS_SESSION_UNLOCK => app::set_locked(false),
                    _ => {}
                }
                arm_sec(hwnd);
                0
            }
            WM_DISPLAYCHANGE => {
                app::apply_config(true);
                0
            }
            WM_SETTINGCHANGE => {
                // personalization, work area and font settings can all change the cards
                winrust_common::style::reload();
                app::apply_config(true);
                0
            }
            WM_DESTROY => {
                KillTimer(hwnd, TID_CLOCK);
                KillTimer(hwnd, TID_TICK);
                KillTimer(hwnd, TID_FOCUS);
                KillTimer(hwnd, TID_SEC);
                let pn = POWER_NOTIFY.swap(0, AcqRel);
                if pn != 0 {
                    UnregisterPowerSettingNotification(pn as _);
                }
                WTSUnRegisterSessionNotification(hwnd);
                let nn = NET_NOTIFY.swap(0, AcqRel);
                if nn != 0 {
                    CancelMibChangeNotify2(nn as HANDLE);
                }
                window::destroy_all();
                app::set_ctrl(0);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

pub fn register(hinst: windows_sys::Win32::Foundation::HINSTANCE) -> bool {
    let class = wide("WinRustWidgetsHost");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(ctrl_proc),
        hInstance: hinst,
        lpszClassName: class.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { RegisterClassExW(&wc) != 0 }
}

pub fn start(hinst: windows_sys::Win32::Foundation::HINSTANCE) -> bool {
    unsafe {
        app::reload_cfg();
        let class = wide("WinRustWidgetsHost");
        let title = wide("WinRust Desktop Widgets");
        let hwnd = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), hinst, null());
        if hwnd.is_null() {
            return false;
        }
        app::set_ctrl(hwnd as isize);
        window::create_all(hinst);
        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        let pn = RegisterPowerSettingNotification(hwnd as HANDLE, &GUID_DISPLAY, DEVICE_NOTIFY_WINDOW_HANDLE);
        POWER_NOTIFY.store(pn as isize, Release);
        let mut net: HANDLE = null_mut();
        if NotifyIpInterfaceChange(AF_UNSPEC, Some(net_callback), null(), false, &mut net) == 0 && !net.is_null() {
            NET_NOTIFY.store(net as isize, Release);
        }
        sysinfo::start();
        media::start();
        LAST_DAY.store(day_key(), Release);
        check_fullscreen();
        app::apply_config(true);
        weather::tick();
        sync_workers(hwnd);
        SetTimer(hwnd, TID_TICK, 5_000, None);
        arm_clock(hwnd);
        arm_sec(hwnd);
        true
    }
}
