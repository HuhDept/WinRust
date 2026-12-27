//! Menus that an app draws itself but shows to the accessibility system (WPF, Qt): their names, and the app opens them. Only
//! windows of those two kinds are asked. A browser and everything built on one never is: it gets slower once asked.

use super::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Accessibility::*;

#[derive(Clone, Default)]
struct Found {
    win: isize,
    names: Vec<String>,
    row: i32, // the menu row's height when it is the first thing under the title, else 0
}

static FOUND: Mutex<Vec<Found>> = Mutex::new(Vec::new());
static ASKED: AtomicIsize = AtomicIsize::new(0); // the window asked last

pub(super) fn may_ask(class: &str) -> bool {
    class.starts_with("HwndWrapper[") || (class.starts_with("Qt") && class.contains("QWindow"))
}

unsafe fn class_of(w: HWND) -> String {
    let mut c = [0u16; 128];
    let n = GetClassNameW(w, c.as_mut_ptr(), 128).max(0) as usize;
    String::from_utf16_lossy(&c[..n])
}

fn known(w: HWND) -> Option<Found> {
    FOUND.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|f| f.win == w as isize).cloned()
}

/// The menus found so far; the app is asked in the background each time it comes to the front.
pub(super) unsafe fn names(w: HWND) -> Vec<Menu> {
    if ASKED.swap(w as isize, Relaxed) != w as isize && may_ask(&class_of(w)) {
        let win = w as isize;
        crate::shared::spawn(move || with_menu(win, |bar| note(win, bar)));
    }
    let names = known(w).map(|f| f.names).unwrap_or_default();
    (0..).zip(names).map(|(i, name)| Menu { name, from: From::Auto(i) }).collect()
}

/// The px of the menu row that can go with the title row.
pub(super) fn row(w: HWND) -> i32 {
    known(w).map_or(0, |f| f.row)
}

/// Opens the menu `i`: the app shows it.
pub(super) unsafe fn open(w: HWND, i: i32) {
    force_fg(w);
    let win = w as isize;
    crate::shared::spawn(move || {
        with_menu(win, |bar| unsafe {
            let Some(it) = items(bar).into_iter().nth(i as usize) else { return };
            if let Ok(p) = it.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) {
                let _ = p.Expand();
            } else if let Ok(p) = it.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                let _ = p.Invoke();
            }
        })
    });
}

/// Runs `f` with the menu bar of the window, when it has one right in it.
fn with_menu(win: isize, f: impl FnOnce(&IUIAutomationElement)) {
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        if let Some(bar) = find(win) {
            f(&bar);
        }
        if com { CoUninitialize(); }
    }
}

unsafe fn find(win: isize) -> Option<IUIAutomationElement> {
    let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
    let root = a.ElementFromHandle(windows::Win32::Foundation::HWND(win as _)).ok()?;
    let kids = root.FindAll(TreeScope_Children, &a.CreateTrueCondition().ok()?).ok()?;
    (0..kids.Length().ok()?.min(60)).filter_map(|i| kids.GetElement(i).ok()).find(|k| k.CurrentControlType().is_ok_and(|t| t == UIA_MenuBarControlTypeId || t == UIA_MenuControlTypeId))
}

unsafe fn items(bar: &IUIAutomationElement) -> Vec<IUIAutomationElement> {
    let Ok(a) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else { return Vec::new() };
    let Some(kids) = a.CreateTrueCondition().ok().and_then(|c| bar.FindAll(TreeScope_Children, &c).ok()) else { return Vec::new() };
    let all = (0..kids.Length().unwrap_or(0).min(24)).filter_map(|i| kids.GetElement(i).ok());
    all.filter(|k| k.CurrentControlType().is_ok_and(|t| t == UIA_MenuItemControlTypeId) && k.CurrentName().is_ok_and(|n| !n.is_empty())).collect()
}

fn note(win: isize, bar: &IUIAutomationElement) {
    unsafe {
        let names: Vec<String> = items(bar).iter().filter_map(|i| i.CurrentName().ok()).map(|n| menus::label(&n.to_string()).0).collect();
        let (mut r, mut c, mut at): (RECT, RECT, POINT) = (zeroed(), zeroed(), zeroed());
        let w = win as HWND;
        GetClientRect(w, &mut c);
        ClientToScreen(w, &mut at);
        if let Ok(b) = bar.CurrentBoundingRectangle() {
            r = RECT { left: b.left, top: b.top, right: b.right, bottom: b.bottom };
        }
        let first = (r.top - at.y).abs() <= 2 && (r.right - r.left) * 10 >= c.right * 9;
        let row = if first && !names.is_empty() { (r.bottom - at.y).clamp(0, 60) } else { 0 };
        let mut all = FOUND.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|f| f.win != win && IsWindow(f.win as HWND) != 0);
        all.push(Found { win, names, row });
    }
}
