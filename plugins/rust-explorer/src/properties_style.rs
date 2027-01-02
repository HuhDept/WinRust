//! Style only the shell property sheets hosted by this Explorer instance.
//! The property sheet manager still owns every tab, verb, shortcut and child.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::{
    Graphics::Gdi::*,
    System::Threading::GetCurrentThreadId,
    UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent, HIGHCONTRASTW, HCF_HIGHCONTRASTON}
};
use winrust_common::style::atmos;
mod tabs;
mod focus;
mod marks;
mod controls;
mod panel;
mod typeface;
mod summary;
const THEME_ID: usize = 0x57525053;
const TAB_ID: i32 = 0x3020;
const SHEET: usize = 0;
const PAGE: usize = 1;
const SYSTEM: usize = 2;

pub(super) struct Observer(HWINEVENTHOOK);
impl Drop for Observer {
    fn drop(&mut self) {
        if !self.0.is_null() { unsafe { UnhookWinEvent(self.0); } }
    }
}

pub(super) fn init() -> Observer {
    ui::dark_mode();
    // Limit all notifications to our own process. Win32 creates the sheet on a shell STA.
    unsafe { Observer(SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW,
        GetModuleHandleW(ptr::null()), Some(shown), std::process::id(), 0, WINEVENT_INCONTEXT)) }
}

unsafe fn dialog_bg(dc: HDC, r: RECT) {
    atmos::fill(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, ui::pal().bg);
}

unsafe fn high_contrast() -> bool {
    let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, &mut hc as *mut _ as _, 0) != 0
        && hc.dwFlags & HCF_HIGHCONTRASTON != 0
}

unsafe fn class(h: HWND) -> String {
    let mut name = [0; 64];
    let len = GetClassNameW(h, name.as_mut_ptr(), name.len() as i32);
    String::from_utf16_lossy(&name[..len.max(0) as usize])
}

// Shell owns ShowWindow. Watch only the property tab's parent, and wait until
// the dialog manager has laid out its pages before applying any style.
unsafe extern "system" fn before_show(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    let showing = (m == WM_SHOWWINDOW && wp != 0) || (m == WM_WINDOWPOSCHANGING && lp != 0
        && (*(lp as *const WINDOWPOS)).flags & SWP_SHOWWINDOW != 0);
    if showing || m == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(before_show), id);
        if showing { observe(h); }
    }
    DefSubclassProc(h, m, wp, lp)
}

unsafe extern "system" fn shown(_: HWINEVENTHOOK, event: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    if event == EVENT_OBJECT_DESTROY || obj != OBJID_WINDOW || child != 0 || h.is_null() { return; }
    if event == EVENT_OBJECT_CREATE && GetDlgCtrlID(h) != TAB_ID { return; }
    let mut pid = 0;
    if GetWindowThreadProcessId(h, &mut pid) != GetCurrentThreadId() || pid != std::process::id() { return; }
    if event == EVENT_OBJECT_CREATE {
        let root = GetParent(h);
        if !root.is_null() && GetClassLongW(root, GCW_ATOM) == 32770 && GetAncestor(root, GA_ROOT) == root
            && IsWindowVisible(root) == 0 && class(h) == "SysTabControl32"
        {
            SetWindowSubclass(root, Some(before_show), THEME_ID, 0);
        }
        return;
    }
    observe(h);
}

// EVENT_OBJECT_SHOW also covers sheets that were created before the observer,
// delayed pages, and dialogs whose controls did not yet have IDs at creation.
unsafe fn observe(h: HWND) {
    let sheet = GetAncestor(h, GA_ROOT);
    let mut state = 0;
    if GetClassLongW(h, GCW_ATOM) != 32770 {
        // The shell can populate Previous Versions after the page is already visible.
        if GetWindowSubclass(sheet, Some(dialog), THEME_ID, &mut state) != 0 && state == SHEET {
            panel::attach(h, sheet, &class(h), false);
        }
        return;
    }
    let tabs = GetDlgItem(sheet, TAB_ID);
    if tabs.is_null() || class(tabs) != "SysTabControl32" { return; }
    if h != sheet && GetParent(h) != sheet && !panel::hardware(h, sheet) { return; }
    if GetWindowSubclass(sheet, Some(dialog), THEME_ID, &mut state) == 0 {
        if SetWindowSubclass(sheet, Some(dialog), THEME_ID, SYSTEM) == 0 { return; }
        refresh(sheet, SYSTEM);
    } else if state == SHEET && h != sheet && GetWindowSubclass(h, Some(dialog), THEME_ID, &mut state) == 0 {
        style_child(h, sheet as isize);
        EnumChildWindows(h, Some(style_child), sheet as isize);
        RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
    }
    // Complete pending paint before the next compositor frame, including a
    // newly visited page. Do not change visibility, focus or the shell's owner.
    if IsWindowVisible(h) != 0 && GetWindowSubclass(sheet, Some(dialog), THEME_ID, &mut state) != 0 && state == SHEET {
        RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_UPDATENOW | RDW_ALLCHILDREN);
    }
}

// Keep only the sheet's listener while Windows draws it. This also covers a
// sheet opened with Atmosphere off or with high contrast already enabled.
unsafe fn refresh(h: HWND, state: usize) {
    let enable = atmos::unified_windows() && !high_contrast();
    if !enable && state == SYSTEM { return; }
    if SetWindowSubclass(h, Some(dialog), THEME_ID, if enable { SHEET } else { SYSTEM }) == 0 { return; }
    summary::clear_icon(h);
    tabs::attach(GetDlgItem(h, TAB_ID), 0, !enable);
    if enable {
        ui::dark_title(h);
        EnumChildWindows(h, Some(style_child), h as isize);
    } else {
        EnumChildWindows(h, Some(style_child), 0);
        for (attr, value) in [(20, 0i32), (33, 0), (34, -1), (35, -1), (36, -1)] {
            windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(h, attr, &value as *const _ as _, 4);
        }
    }
    RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
}

unsafe extern "system" fn style_child(h: HWND, sheet: isize) -> i32 {
    let restore = sheet == 0;
    let sheet = if restore { GetAncestor(h, GA_ROOT) } else { sheet as HWND };
    let parent = GetParent(h);
    let kind = class(h);
    panel::attach(h, sheet, &kind, restore);
    if parent != sheet && GetParent(parent) != sheet && !panel::hardware(parent, sheet) { return 1; }
    let style = GetWindowLongW(h, GWL_STYLE) as u32;
    typeface::control(h, &kind, style, restore);
    controls::apply(h, &kind, style, restore);
    match kind.as_str() {
        "#32770" if parent == sheet || panel::hardware(h, sheet) => {
            summary::arrange(h, restore);
            if restore {
                RemoveWindowSubclass(h, Some(dialog), THEME_ID);
                EnableThemeDialogTexture(h, ETDT_ENABLE | ETDT_USETABTEXTURE);
                return 1;
            }
            SetWindowSubclass(h, Some(dialog), THEME_ID, PAGE);
            EnableThemeDialogTexture(h, ETDT_DISABLE);
        }
        "Static" if style & 0x1f == 0x10 => tabs::attach(h, 1, restore),
        "SysLink" => {
            let item = LITEM { mask: LIF_ITEMINDEX | LIF_STATE, state: if restore { 0 } else { LIS_DEFAULTCOLORS }, stateMask: LIS_DEFAULTCOLORS, ..Default::default() };
            SendMessageW(h, LM_SETITEM, 0, (&item as *const LITEM) as _);
        }
        "SysListView32" if style & LVS_OWNERDRAWFIXED == 0 => {
            if restore {
                RemoveWindowSubclass(h, Some(tabs::list), THEME_ID);
                let hdr = SendMessageW(h, LVM_GETHEADER, 0, 0) as HWND;
                if !hdr.is_null() { SetWindowTheme(hdr, ptr::null(), ptr::null()); }
                SetWindowTheme(h, ptr::null(), ptr::null());
                for (msg,index) in [(LVM_SETBKCOLOR,COLOR_WINDOW),(LVM_SETTEXTBKCOLOR,COLOR_WINDOW),(LVM_SETTEXTCOLOR,COLOR_WINDOWTEXT)] {
                    SendMessageW(h, msg, 0, GetSysColor(index) as isize);
                }
                RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_FRAME);
                return 1;
            }
            let p = ui::pal();
            // The Explorer theme paints a second blue selection over NM_CUSTOMDRAW.
            // Keep the native list, but let the page supply its row colours.
            // The Details list owns its group captions. Keep its dark renderer:
            // asking shell providers for group strings during paint is reentrant.
            if SendMessageW(h, LVM_ISGROUPVIEWENABLED, 0, 0) != 0 {
                SetWindowTheme(h, w("DarkMode_ItemsView").as_ptr(), ptr::null());
            } else {
                SetWindowTheme(h, w("").as_ptr(), w("").as_ptr());
            }
            for (msg,c) in [(LVM_SETBKCOLOR,p.bg),(LVM_SETTEXTBKCOLOR,p.bg),(LVM_SETTEXTCOLOR,p.text)] {
                SendMessageW(h, msg, 0, c as isize);
            }
            let hdr = SendMessageW(h,LVM_GETHEADER,0,0) as HWND;
            if !hdr.is_null() {
                SetWindowTheme(hdr, w("DarkMode_ItemsView").as_ptr(), ptr::null());
                SetWindowSubclass(h, Some(tabs::list), THEME_ID, hdr as usize);
            }
            RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_FRAME);
        }
        "Button" | "Edit" | "SysTreeView32" | "ComboBox" if restore => {
            SetWindowTheme(h, ptr::null(), ptr::null());
        }
        "Button" if style & 15 == BS_GROUPBOX as u32 => {
            SetWindowTheme(h, w("").as_ptr(), w("").as_ptr());
        }
        "Button" | "Edit" | "SysTreeView32" | "ComboBox" => {
            SetWindowTheme(h, w("DarkMode_Explorer").as_ptr(), ptr::null());
        }
        _ => {}
    }
    1
}

unsafe extern "system" fn dialog(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, page: usize) -> LRESULT {
    if m == WM_NCDESTROY { RemoveWindowSubclass(h, Some(dialog), id); }
    if page != PAGE && (m == winrust_common::style::msg() || (m == WM_SETTINGCHANGE && wp == SPI_SETHIGHCONTRAST as usize)) {
        if m != WM_SETTINGCHANGE { winrust_common::style::reload(); }
        refresh(h, page);
        return DefSubclassProc(h, m, wp, lp);
    }
    if page == SYSTEM { return DefSubclassProc(h, m, wp, lp); }
    if let Some(t) = atmos::current() {
        let p = t.pal;
        let bg = if page == SHEET { p.bg } else { t.surface };
        match m {
            WM_DRAWITEM if page == PAGE && summary::draw(h, lp, t) => return 1,
            WM_NOTIFY if page == PAGE && controls::checkbox(h, lp, t) => return CDRF_SKIPDEFAULT as isize,
            WM_NOTIFY if tabs::command(h, lp, t, page == PAGE) => return CDRF_SKIPDEFAULT as isize,
            WM_ERASEBKGND => {
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                if page == SHEET {
                    // The tab owns its complete rectangle. Erasing beneath it shows a
                    // blank strip until the final buffered paint has been presented.
                    let dc=wp as HDC;
                    let saved=SaveDC(dc);
                    let tab=GetDlgItem(h,TAB_ID);
                    let mut tr=RECT::default();
                    if saved!=0 && IsWindowVisible(tab)!=0 && GetWindowRect(tab,&mut tr)!=0 {
                        MapWindowPoints(ptr::null_mut(),h,&mut tr as *mut RECT as *mut POINT,2);
                        ExcludeClipRect(dc,tr.left,tr.top,tr.right,tr.bottom);
                    }
                    dialog_bg(dc,r);
                    if saved!=0 {RestoreDC(dc,saved);}
                }
                else {
                    SetDCBrushColor(wp as HDC, bg);
                    FillRect(wp as HDC, &r, GetStockObject(DC_BRUSH));
                }
                return 1;
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX | WM_CTLCOLOREDIT | WM_CTLCOLORDLG => {
                let dc = wp as HDC;
                let b = if m == WM_CTLCOLOREDIT { p.bg } else { bg };
                SetTextColor(dc, if m == WM_CTLCOLORSTATIC && class(lp as HWND) == "SysLink" { t.online }
                    else if m == WM_CTLCOLORSTATIC && page == PAGE && summary::secondary(h, lp as HWND) { p.dim }
                    else { p.text });
                SetBkColor(dc, b);
                SetDCBrushColor(dc, b);
                return GetStockObject(DC_BRUSH) as isize;
            }
            _ => {}
        }
    }
    DefSubclassProc(h, m, wp, lp)
}
