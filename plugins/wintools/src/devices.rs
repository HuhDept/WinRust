//! Device Manager: on the left the devices by class with a search and filters (`list`, painted by `rows`), on the right the
//! picked one: how it is, what to do about a problem, and buttons for what can be done (`details`). The changes are Windows'
//! own calls (`change`) and need administrator. The Action menu and a right-click menu have the same commands.
use crate::gui::*;
use std::cell::{Cell, RefCell};
use std::ptr::null_mut;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use winrust_common::t;

mod change;
mod details;
mod driver;
mod guard;
mod icons;
mod list;
mod menu;
mod properties;
mod rows;
mod text;

use change::Driver;

#[derive(Clone)]
struct Dev {
    data: SP_DEVINFO_DATA,
    name: String,
    group: String, // the class as Windows names it for people
    class: String,
    maker: String,
    hwid: String,
    problem: u32,
    absent: bool,
}

/// A top row of the tree.
#[derive(Clone)]
struct Class {
    item: HTREEITEM,
    name: String,
    glyph: &'static str,
    count: usize,
    bad: bool,
    off: bool, // one is disabled
}

thread_local! {
    static DEVS: RefCell<Vec<Dev>> = const { RefCell::new(Vec::new()) };
    static SET: Cell<HDEVINFO> = const { Cell::new(0 as HDEVINFO) };
    static CTL: Cell<[isize; 4]> = const { Cell::new([0; 4]) }; // tree, search, the two filters
    static HIDDEN: Cell<bool> = const { Cell::new(false) }; // absent devices are listed too
    static ONLY_BAD: Cell<bool> = const { Cell::new(false) };
    static CLASSES: RefCell<Vec<Class>> = const { RefCell::new(Vec::new()) };
}

const T_CHANGED: usize = 1;
const BUTTON: usize = 100; // added to the command id of a button: the menu's commands come with the plain one

fn ctl_h(i: usize) -> HWND {
    CTL.get()[i] as HWND
}

fn property(set: HDEVINFO, d: &SP_DEVINFO_DATA, what: u32) -> String {
    let mut b = [0u16; 512];
    let ok = unsafe { SetupDiGetDeviceRegistryPropertyW(set, d, what, null_mut(), b.as_mut_ptr().cast(), 1022, null_mut()) } != 0;
    if ok { from_w(&b) } else { String::new() } // a multi-string gives its first line
}

fn selected_param() -> Option<isize> {
    tree_param(ctl_h(0), tree_next(ctl_h(0), TVGN_CARET, 0))
}

fn selected_dev() -> Option<Dev> {
    let i = selected_param().filter(|&i| i >= 0)? as usize;
    DEVS.with_borrow(|v| v.get(i).cloned())
}

fn selected_class() -> Option<String> {
    let i = selected_param().filter(|&i| i < 0 && i != list::COMPUTER)?;
    CLASSES.with_borrow(|v| v.get((-1 - i) as usize).map(|c| c.name.clone()))
}

fn create(h: HWND) {
    let search = search_field(h, 20, text::search());
    let bad = ctl(h, "BUTTON", text::problems(), WS_TABSTOP, 0, BUTTON + 12);
    let absent = ctl(h, "BUTTON", text::show_absent(), WS_TABSTOP, 0, BUTTON + 9);
    CTL.set([rows::create(h) as isize, search as isize, bad as isize, absent as isize]);
    details::create(h);
    let items: Vec<Item> = [1, 2, 0, 6, 7, 8, 10, 11, 0, 9, 3, 4, 5].map(|id| (id, text::label(id))).to_vec();
    menu(h, &[(t!("Действие", "Action", ar: "الإجراء", zh: "操作", tw: "動作", uk: "Дія", es: "Acción", fr: "Action", de: "Aktion", tr: "Eylem", pl: "Akcja"), &items)]);
    list::load();
}

/// The width of the left part.
fn split(cx: i32) -> i32 {
    (cx * 2 / 5).max(px(340))
}

fn arrange(h: HWND) {
    let (cx, cy) = client(h);
    let (gap, left) = (px(12), split(cx));
    let (wide, half) = (left - gap, (left - gap - px(8)) / 2);
    place(ctl_h(1), gap, gap, wide, px(36));
    place(ctl_h(2), gap, gap + px(46), half, px(30));
    place(ctl_h(3), gap + half + px(8), gap + px(46), wide - half - px(8), px(30));
    place(ctl_h(0), gap, gap + px(86), wide, rows::whole(cy - gap - px(86) - px(8)));
    details::update();
}

/// Lights the button of a filter that is on.
fn mark(button: HWND, on: bool) {
    unsafe {
        SetPropW(button, w("wr-active").as_ptr(), on as usize as HANDLE);
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(button, std::ptr::null(), 0);
    }
}

fn command(h: HWND, cmd: usize) {
    match cmd {
        1 => change::change(h, true),
        2 => change::change(h, false),
        3 => change::rescan(),
        4 => list::load(),
        5 => elevate(h, "devices"),
        6 => change::driver(h, Driver::Update),
        7 => change::driver(h, Driver::Rollback),
        8 => change::driver(h, Driver::Uninstall),
        9 => {
            HIDDEN.set(!HIDDEN.get());
            mark(ctl_h(3), HIDDEN.get());
            list::load();
        }
        10 => properties::open(h),
        11 => details::copy(h),
        12 => {
            ONLY_BAD.set(!ONLY_BAD.get());
            mark(ctl_h(2), ONLY_BAD.get());
            list::refill();
        }
        13 => focus_search(ctl_h(1)),
        14 => set_text(ctl_h(1), ""), // sends EN_CHANGE
        _ => {}
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => create(h),
        WM_SIZE => arrange(h),
        WM_GETMINMAXINFO => unsafe { (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: px(820), y: px(520) } },
        WM_PAINT => details::paint(h),
        WM_NOTIFY => return rows::notify(h, lp),
        WM_CONTEXTMENU if wp as isize == CTL.get()[0] => menu::open(h, lp),
        // something was plugged in or out: once it has settled the list is read again
        WM_DEVICECHANGE => unsafe {
            SetTimer(h, T_CHANGED, 700, None);
            return 1;
        },
        WM_TIMER if wp == T_CHANGED => {
            if !change::busy() {
                unsafe { KillTimer(h, T_CHANGED) };
                list::load();
            }
        }
        WM_COMMAND => match (wp & 0xffff, (wp >> 16) as u32) {
            (cmd, _) if lp == 0 => command(h, cmd),
            (20, EN_CHANGE) => list::refill(),
            (cmd @ BUTTON.., BN_CLICKED) => command(h, cmd - BUTTON),
            (id @ details::FIRST.., BN_CLICKED) => details::pressed(h, id),
            _ => {}
        },
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

pub fn run() {
    let h = window("wintools-devices", t!("Диспетчер устройств", "Device Manager", ar: "إدارة الأجهزة", zh: "设备管理器", tw: "裝置管理員", uk: "Диспетчер пристроїв", es: "Administrador de dispositivos", fr: "Gestionnaire de périphériques", de: "Geräte-Manager", tr: "Aygıt Yöneticisi", pl: "Menedżer urządzeń"), 980, 680, proc, MAIN, 0);
    keep_focus(h);
    unsafe { SetFocus(ctl_h(0)) };
    crate::gui::run(h, &[(false, VK_F5, 4), (true, b'F' as u16, 13), (false, VK_ESCAPE, 14)]);
}
