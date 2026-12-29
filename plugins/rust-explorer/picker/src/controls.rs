//! The buttons, text fields and the file type box: Windows' own controls, so that keyboard and screen readers know them, painted
//! like the explorer's. Every one has a name: its window text, or a STATIC made right before it.
use super::*;
use look::{focus_card, luma, put};
use winrust_common::{backbuf::BackBuffer, edits, paint::chrome_hover_color, style::mix};

const NO_CUES: u32 = 0x200; // ODS_NOFOCUSRECT: the keyboard has not been used yet, Windows shows no focus
const OLD: windows_sys::core::PCWSTR = windows_sys::core::w!("WinRust.Proc");

type Proc = unsafe extern "system" fn(HWND, u32, usize, isize) -> isize;

/// Puts `new` before the window procedure of `h`. Not SetWindowSubclass: comctl32 5, which the bar and WinRust Settings load,
/// is not sure to export it by name, and a missing import keeps a program from starting.
pub(crate) unsafe fn subclass(h: HWND, new: Proc) {
    SetPropW(h, OLD, GetWindowLongPtrW(h, GWLP_WNDPROC) as _);
    SetWindowLongPtrW(h, GWLP_WNDPROC, new as *const () as isize);
}

/// The window procedure under `subclass`: every one of ours ends here.
pub(crate) unsafe fn below(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    let old = GetPropW(h, OLD) as isize;
    if m == WM_NCDESTROY {
        SetWindowLongPtrW(h, GWLP_WNDPROC, old);
        RemovePropW(h, OLD);
    }
    CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(old), h, m, wp, lp)
}

/// WM_MOUSELEAVE comes once the pointer leaves `h`.
pub(crate) unsafe fn watch_leave(h: HWND) {
    TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
}

pub(crate) unsafe fn text(h: HWND) -> String {
    let mut b = vec![0u16; (GetWindowTextLengthW(h)+1).clamp(1, 32768) as usize];
    let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32);
    String::from_utf16_lossy(&b[..n as usize])
}

pub(crate) fn tool_glyph(id: i32) -> Option<&'static str> {
    Some(match id { BACK => "\u{E72B}", FORWARD => "\u{E72A}", UP => "\u{E74A}", REFRESH => "\u{E72C}", NEW => "\u{E710}", _ => return None })
}

/// WM_DRAWITEM of a button.
pub(crate) unsafe fn draw_button(v: &View, item: &DRAWITEMSTRUCT) {
    let (l, r, id) = (v.look(), item.rcItem, item.CtlID as i32);
    let c = l.c;
    thread_local!(static FRAME: BackBuffer = const { BackBuffer::new() });
    let dc = FRAME.with(|f| f.get(item.hDC, r.right, r.bottom));
    if dc.is_null() { return; }
    let is = |bit: u32| item.itemState & bit != 0;
    let (hot, down, off) = (v.hot.get() == item.hwndItem, is(ODS_SELECTED), is(ODS_DISABLED));
    let focus = is(ODS_FOCUS) && !is(NO_CUES);
    let glyph = tool_glyph(id);
    let lit = if off { 0.0 } else if down { 0.20 } else if hot { 0.10 } else { 0.0 };
    FillRect(dc, &r, l.bg);
    let (face, ink) = if off { (if glyph.is_some() { c.bg } else { c.hover }, c.off) }
        else if c.contrast { if hot || down || id == IDOK { (c.accent, c.on_accent) } else { (c.bg, c.text) } }
        else if id == IDOK { (mix(c.accent, if luma(c.on_accent) > luma(c.accent) { 0 } else { 0xFF_FFFF }, lit), c.on_accent) } // away from its text
        else if glyph.is_some() { (if hot || down { mix(chrome_hover_color(c.bg, c.light, c.accent, c.hover), c.text, lit-0.10) } else { c.bg }, c.text) }
        else { (mix(c.hover, c.text, lit), c.text) };
    // the colour of a disabled button of a contrast theme is that of its text only
    let face = if off && c.contrast { c.bg } else { face };
    let rad = l.px(8);
    if focus {
        // the keyboard's outline has to differ from the button: a gap shows it on the accent-coloured one
        focus_card(dc, &l, r, c.bg, rad);
        let gap = l.px(3).max(3);
        fill(dc, RECT { left: gap, top: gap, right: r.right-gap, bottom: r.bottom-gap }, face, (rad-gap).max(0));
    } else {
        if c.contrast && !off && glyph.is_none() { fill(dc, r, c.text, rad); }
        let edge = (c.contrast && !off && glyph.is_none()) as i32;
        if face != c.bg || edge != 0 { fill(dc, RECT { left: edge, top: edge, right: r.right-edge, bottom: r.bottom-edge }, face, rad); }
    }
    match glyph {
        Some(g) if id != NEW => put(dc, l.glyph, g, r, ink, DT_CENTER),
        Some(g) => {
            put(dc, l.chevron, g, RECT { left: l.px(10), right: l.px(28), ..r }, ink, DT_CENTER);
            put(dc, l.small, &text(item.hwndItem), RECT { left: l.px(34), right: r.right-l.px(8), ..r }, ink, DT_LEFT);
        }
        None => put(dc, l.text, &text(item.hwndItem), RECT { left: l.px(6), right: r.right-l.px(6), ..r }, ink, DT_CENTER),
    }
    FRAME.with(|f| f.show(item.hDC, &r));
}

unsafe extern "system" fn button_proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    if let Some(v) = view(GetParent(h)) {
        match m {
            WM_MOUSEMOVE if v.hot.get() != h => { v.hot.set(h); watch_leave(h); InvalidateRect(h, null(), 0); }
            WM_MOUSELEAVE => { v.hot.set(null_mut()); InvalidateRect(h, null(), 0); }
            WM_ERASEBKGND => return 1,
            _ => {}
        }
    }
    below(h, m, wp, lp)
}

unsafe extern "system" fn edit_proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    if m == WM_CHAR && wp == edits::CTRL_BACKSPACE { edits::delete_word(h); return 0; }
    let r = below(h, m, wp, lp);
    if m == WM_PAINT && GetDlgCtrlID(h) == QUERY && GetWindowTextLengthW(h) == 0 && let Some(v) = view(GetParent(h)) {
        // Windows' own cue is a grey that can hardly be read on a dark field
        let (l, mut at, dc) = (v.look(), RECT::default(), GetDC(h));
        GetClientRect(h, &mut at);
        put(dc, l.text, strings::search(), at, l.c.dim, DT_LEFT);
        ReleaseDC(h, dc);
    }
    r
}

/// The file type box closed: a field like the others with a chevron. Its list is Windows'.
unsafe fn draw_types(v: &View, h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let wdc = BeginPaint(h, &mut ps);
    let (l, mut r) = (v.look(), RECT::default());
    GetClientRect(h, &mut r);
    thread_local!(static FRAME: BackBuffer = const { BackBuffer::new() });
    let dc = FRAME.with(|f| f.get(wdc, r.right, r.bottom));
    if !dc.is_null() {
        FillRect(dc, &r, l.bg);
        frame(dc, &l, r, GetFocus() == h || v.hot.get() == h && l.c.contrast);
        let i = SendMessageW(h, CB_GETCURSEL, 0, 0);
        let n = SendMessageW(h, CB_GETLBTEXTLEN, i as usize, 0);
        if i >= 0 && n >= 0 {
            let mut b = vec![0u16; n as usize+1];
            SendMessageW(h, CB_GETLBTEXT, i as usize, b.as_mut_ptr() as isize);
            put(dc, l.text, &String::from_utf16_lossy(&b[..n as usize]), RECT { left: l.px(12), right: r.right-l.px(32), ..r }, l.c.text, DT_LEFT);
        }
        put(dc, l.chevron, "\u{E70D}", RECT { left: r.right-l.px(32), right: r.right-l.px(6), ..r }, l.c.dim, DT_CENTER);
        FRAME.with(|f| f.show(wdc, &r));
    }
    EndPaint(h, &ps);
}

unsafe extern "system" fn types_proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    let Some(v) = view(GetParent(h)) else { return below(h, m, wp, lp) };
    match m {
        WM_PAINT => { draw_types(v, h); return 0; }
        WM_ERASEBKGND => return 1,
        WM_MOUSEWHEEL if SendMessageW(h, CB_GETDROPPEDSTATE, 0, 0) == 0 => return 0, // no other file type by accident
        _ => {}
    }
    let r = below(h, m, wp, lp);
    // Windows draws the box at once on these, over ours
    if matches!(m, WM_SETFOCUS | WM_KILLFOCUS | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_MOUSELEAVE | WM_KEYDOWN | WM_CHAR | WM_ENABLE | WM_CAPTURECHANGED | WM_COMMAND | CB_SETCURSEL | CB_SHOWDROPDOWN) {
        InvalidateRect(h, null(), 0);
    }
    r
}

/// The rounded box of a field: its outline is in the accent colour while the field has the focus.
pub(crate) unsafe fn frame(dc: HDC, l: &Look, r: RECT, focus: bool) {
    let b = if focus { l.px(2).max(2) } else { 1 };
    fill(dc, r, if focus { l.c.accent } else { l.c.line }, l.px(18));
    fill(dc, RECT { left: r.left+b, top: r.top+b, right: r.right-b, bottom: r.bottom-b }, l.c.pill, l.px(18)-b);
}

/// Makes everything but the list, the pane and the crumbs; each STATIC names what comes after it. In the order of Tab.
pub(crate) struct Maker<'a> { pub(crate) v: &'a View, pub(crate) ok: bool }

impl Maker<'_> {
    pub(crate) unsafe fn add(&mut self, id: i32, class: &str, label: &str, flags: u32) -> HWND {
        let c = CreateWindowExW(0, w(class).as_ptr(), w(label).as_ptr(), WS_CHILD|WS_CLIPSIBLINGS|flags, 0, 0, 1, 1, self.v.hwnd.get(), id as usize as _, GetModuleHandleW(null()), null());
        self.ok &= !c.is_null();
        c
    }

    /// The name of the next control for screen readers. It is not on screen.
    pub(crate) unsafe fn name(&mut self, label: &str) { self.add(0xFFFF, "STATIC", label, 0); }

    pub(crate) unsafe fn button(&mut self, id: i32, label: &str) -> HWND {
        let h = self.add(id, "BUTTON", label, WS_VISIBLE|WS_TABSTOP|BS_OWNERDRAW as u32);
        subclass(h, button_proc);
        h
    }

    pub(crate) unsafe fn edit(&mut self, id: i32) -> HWND {
        let h = self.add(id, "EDIT", "", WS_VISIBLE|WS_TABSTOP|(ES_AUTOHSCROLL|ES_NOHIDESEL) as u32);
        subclass(h, edit_proc);
        SendMessageW(h, EM_SETLIMITTEXT, 32767, 0);
        h
    }

    pub(crate) unsafe fn types(&mut self, filters: &[(&str, &str)]) {
        self.name(strings::file_type());
        let h = self.add(TYPES, "COMBOBOX", "", WS_VISIBLE|WS_VSCROLL|WS_TABSTOP|CBS_DROPDOWNLIST as u32);
        subclass(h, types_proc);
        for &(label, _) in filters { SendMessageW(h, CB_ADDSTRING, 0, w(label).as_ptr() as _); }
        SendMessageW(h, CB_SETCURSEL, 0, 0);
    }

    /// What a button does and its shortcut, in Windows' own tip.
    pub(crate) unsafe fn tips(&mut self, tips: &[(i32, String)]) {
        let h = CreateWindowExW(WS_EX_TOPMOST, w("tooltips_class32").as_ptr(), null(), WS_POPUP|TTS_ALWAYSTIP|TTS_NOPREFIX, 0, 0, 0, 0, self.v.hwnd.get(), null_mut(), GetModuleHandleW(null()), null());
        if h.is_null() { return; }
        if !self.v.look().c.light { SetWindowTheme(h, windows_sys::core::w!("DarkMode_Explorer"), null()); }
        for (id, tip) in tips {
            let mut text = w(tip);
            let info = TTTOOLINFOW { cbSize: size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_IDISHWND|TTF_SUBCLASS, hwnd: self.v.hwnd.get(), uId: self.v.control(*id) as usize, lpszText: text.as_mut_ptr(), ..Default::default() };
            SendMessageW(h, TTM_ADDTOOLW, 0, &info as *const _ as isize);
        }
    }
}

/// Fonts, themes and heights the controls take from the look: at the start, on another monitor's scale and in another style.
pub(crate) unsafe fn restyle(v: &View) {
    let l = v.look();
    for id in [LOCATION, QUERY, NAME, TYPES] { SendMessageW(v.control(id), WM_SETFONT, l.text as usize, 0); }
    SendMessageW(v.control(STATUS), WM_SETFONT, l.status as usize, 0);
    SendMessageW(v.control(LABEL), WM_SETFONT, l.small as usize, 0);
    for id in [LOCATION, QUERY, NAME] { SendMessageW(v.control(id), EM_SETMARGINS, (EC_LEFTMARGIN|EC_RIGHTMARGIN) as usize, 0); }
    let types = v.control(TYPES);
    if types.is_null() { return; }
    let theme = |h: HWND, dark: windows_sys::core::PCWSTR| SetWindowTheme(h, if l.c.light || l.c.contrast { null() } else { dark }, null());
    theme(types, windows_sys::core::w!("DarkMode_CFD"));
    let mut info = COMBOBOXINFO { cbSize: size_of::<COMBOBOXINFO>() as u32, ..Default::default() };
    if GetComboBoxInfo(types, &mut info) != 0 { theme(info.hwndList, windows_sys::core::w!("DarkMode_Explorer")); }
    SendMessageW(types, CB_SETITEMHEIGHT, 0, l.px(28) as isize);
}

/// The closed file type box is as tall as the name field. Windows adds its borders to the height it is given, and forgets that
/// height when the box is moved.
pub(crate) unsafe fn size_types(v: &View) {
    let (h, mut r) = (v.control(TYPES), RECT::default());
    let inner = SendMessageW(h, CB_GETITEMHEIGHT, usize::MAX, 0) as i32;
    if GetWindowRect(h, &mut r) != 0 { SendMessageW(h, CB_SETITEMHEIGHT, usize::MAX, (v.look().px(36)-(r.bottom-r.top-inner)) as isize); }
}

/// What screen readers are told about `h` beyond what Windows says: `name`, or, without one, that its text is to be read when it changes.
pub(crate) unsafe fn tell(h: HWND, name: Option<&str>) {
    use windows::{Win32::{System::{Com::*, Variant::VARIANT}, UI::Accessibility::*}, core::{GUID, HSTRING}};
    const NAME: GUID = GUID::from_u128(0x608D3DF8_8128_4AA7_A428_F55E49267291);
    const LIVE_SETTING: GUID = GUID::from_u128(0xC12BCD8E_2A8E_4950_8AE7_3625111D58EB);
    let Ok(to) = CoCreateInstance::<_, IAccPropServices>(&CAccPropServices, None, CLSCTX_INPROC_SERVER) else { return };
    let (h, client) = (windows::Win32::Foundation::HWND(h as _), OBJID_CLIENT as u32);
    let _ = match name {
        Some(name) => to.SetHwndPropStr(h, client, 0, NAME, &HSTRING::from(name)),
        None => to.SetHwndProp(h, client, 0, LIVE_SETTING, &VARIANT::from(1i32)), // polite
    };
}
