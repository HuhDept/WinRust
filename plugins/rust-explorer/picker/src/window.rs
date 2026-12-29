//! The window: its procedure, its controls and what is painted between them.
use super::*;
use controls::{Maker, frame};
use look::put;
use winrust_common::{backbuf::BackBuffer, shortcuts::{self, Action}, style};

const MIDDLE: u32 = 0x200; // SS_CENTERIMAGE: a STATIC's line is in the middle of its height

pub(crate) unsafe extern "system" fn wnd(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let Some(v) = view(h) else { return DefWindowProcW(h, msg, wp, lp) };
    match msg {
        WM_NCDESTROY => { SetWindowLongPtrW(h, GWLP_USERDATA, 0); }
        WM_ACTIVATE if wp & 0xFFFF == WA_INACTIVE as usize => v.keep_focus(),
        WM_ACTIVATE | WM_SETFOCUS if !v.last.get().is_null() => { // what a dialog of Windows' does itself: the focus is where it was
            let last = v.last.get();
            SetFocus(if IsChild(h, last) != 0 && IsWindowEnabled(last) != 0 { last } else { v.control(LIST) });
            return 0;
        }
        WM_CLOSE => { v.act(IDCANCEL, 0, 0); return 0; }
        WM_COMMAND => { command(v, (wp & 0xFFFF) as i32, (wp >> 16) as u32); return 0; }
        WM_NOTIFY if lp != 0 => { if let Some(r) = list::notify(v, lp as *const NMHDR) { return r; } }
        WM_APPCOMMAND => {
            let step = match lp >> 16 & 0xFFF { 1 => BACK, 2 => FORWARD, _ => 0 }; // the thumb buttons of a mouse
            if step != 0 { v.act(step, 0, 0); return 1; }
        }
        WM_CONTEXTMENU if wp as HWND == v.control(LIST) => {
            let at = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            list::menu(v, (lp != -1).then_some(at));
            return 0;
        }
        READY | ACTION => { v.late.borrow_mut().push((msg, wp, lp)); return 0; } // `run` posts it once more
        ICONS => { list::icons_ready(v); return 0; }
        DRIVES => { places::ready(v); return 0; }
        WM_DPICHANGED if lp != 0 => {
            let r = &*(lp as *const RECT);
            restyle(v, (wp & 0xFFFF) as i32);
            SetWindowPos(h, null_mut(), r.left, r.top, r.right-r.left, r.bottom-r.top, SWP_NOZORDER|SWP_NOACTIVATE);
            layout(v); // it may come with the size the window has
            return 0;
        }
        WM_SIZE if wp != SIZE_MINIMIZED as usize => { layout(v); return 0; }
        WM_ERASEBKGND => return 1,
        WM_PAINT => { paint(h, v); return 0; }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let (l, id) = (v.look(), GetDlgCtrlID(lp as _));
            let field = msg != WM_CTLCOLORSTATIC && id != PLACES;
            SetTextColor(wp as _, if id != STATUS { l.c.text } else if v.failed.get() { l.c.bad } else { l.c.dim });
            SetBkColor(wp as _, if field { l.c.pill } else { l.c.bg });
            return if field { l.pill } else { l.bg } as _;
        }
        WM_MEASUREITEM if lp != 0 && wp as i32 == PLACES => { places::measure(v, &mut *(lp as *mut MEASUREITEMSTRUCT)); return 1; }
        WM_DRAWITEM if lp != 0 => {
            let item = &*(lp as *const DRAWITEMSTRUCT);
            if item.CtlID as i32 == PLACES { places::draw(v, item); } else { controls::draw_button(v, item); }
            return 1;
        }
        WM_LBUTTONDOWN => { // the rounded ends and the glyph of a field belong to it
            let (x, y, p) = (lp as i16 as i32, (lp >> 16) as i16 as i32, v.parts.get());
            for (r, id) in [(p.address, LOCATION), (p.search, QUERY), (p.name, NAME)] {
                if (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y) { SetFocus(v.control(id)); }
            }
            return 0;
        }
        WM_GETMINMAXINFO if lp != 0 => {
            let l = v.look();
            (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: l.px(layout::MIN.0), y: l.px(layout::MIN.1) };
            return 0;
        }
        _ if msg == style::msg() || matches!(msg, WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_SETTINGCHANGE) => {
            // the host's own window may have taken the new look first: the messages of a theme count without it, too
            let new = if msg == style::msg() { style::reload(); true } else { style::refresh_windows_look() || msg != WM_SETTINGCHANGE || wp == SPI_SETNONCLIENTMETRICS as usize };
            if new {
                restyle(v, v.look().dpi);
                layout(v);
            }
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}

/// What a control says. The crumbs make way for the path as text while it has the focus.
unsafe fn command(v: &View, id: i32, event: u32) {
    if matches!(id, LOCATION | QUERY | NAME) && matches!(event, EN_SETFOCUS | EN_KILLFOCUS) {
        if id == LOCATION { crumbs::show(v, event == EN_KILLFOCUS); }
        InvalidateRect(v.hwnd.get(), null(), 0);
    }
    if id == QUERY && event == EN_CHANGE { InvalidateRect(v.control(QUERY), null(), 1); } // its cue comes or goes
    if id != PLACES && id != LIST { v.act(id, event, 0); } // those two post their own
}

/// The rounded boxes of the fields, their glyphs and the lines. The controls paint themselves.
unsafe fn paint(h: HWND, v: &View) {
    let mut ps = PAINTSTRUCT::default();
    let wdc = BeginPaint(h, &mut ps);
    let (l, p, mut r) = (v.look(), v.parts.get(), RECT::default());
    GetClientRect(h, &mut r);
    thread_local!(static FRAME: BackBuffer = const { BackBuffer::new() });
    let dc = FRAME.with(|f| f.get(wdc, r.right, r.bottom));
    if !dc.is_null() {
        FillRect(dc, &r, l.bg);
        for line in p.lines { fill(dc, line, l.c.line, 0); }
        let focus = GetFocus();
        for (id, r, glyph) in [(LOCATION, p.address, "\u{E838}"), (QUERY, p.search, "\u{E721}"), (NAME, p.name, "")] {
            let on = focus == v.control(id);
            frame(dc, &l, r, on);
            put(dc, l.glyph, glyph, RECT { left: r.left+l.px(10), right: r.left+l.px(38), ..r }, if on { l.c.accent } else { l.c.dim }, DT_CENTER);
        }
        FRAME.with(|f| f.show(wdc, &r));
    }
    EndPaint(h, &ps);
}

pub(crate) unsafe fn layout(v: &View) {
    let (l, h) = (v.look(), v.hwnd.get());
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let px = |x: i32| l.px(x);
    let text = |id: i32, font: HFONT, room: i32| l.width(font, &controls::text(v.control(id)))+px(room);
    let texts = layout::Texts {
        new: if v.folders { text(NEW, l.small, 46) } else { 0 }, name: text(LABEL, l.small, 2),
        native: text(NATIVE, l.text, 28), ok: text(IDOK, l.text, 36), cancel: text(IDCANCEL, l.text, 28),
    };
    let p = layout::parts((r.right, r.bottom), px, v.folders, texts);
    v.parts.set(p);
    let line = px(20);
    let inside = |r: RECT| RECT { left: r.left+px(3), top: r.top+px(3), right: r.right-px(9), bottom: r.bottom-px(3) };
    let mut all = vec![(BACK, p.back), (FORWARD, p.forward), (UP, p.up), (REFRESH, p.refresh), (CRUMBS, RECT { left: p.address.left+px(38), ..inside(p.address) }),
        (LOCATION, layout::field(p.address, px(28), line, px)), (QUERY, layout::field(p.search, px(28), line, px)), (PLACES, RECT { top: p.places.top+px(8), ..p.places }), (LIST, p.list),
        (LABEL, p.label), (NAME, layout::field(p.name, 0, line, px)), (NATIVE, p.native), (STATUS, p.status), (IDOK, p.ok), (IDCANCEL, p.cancel)];
    all.push(if v.folders { (NEW, p.new) } else { (TYPES, RECT { bottom: p.types.top+px(320), ..p.types }) }); // the box and its open list
    let mut at = BeginDeferWindowPos(all.len() as i32);
    for (id, r) in all {
        let c = v.control(id);
        if !c.is_null() && !at.is_null() { at = DeferWindowPos(at, c, null_mut(), r.left, r.top, r.right-r.left, r.bottom-r.top, SWP_NOZORDER|SWP_NOACTIVATE); }
    }
    if !at.is_null() { EndDeferWindowPos(at); }
    controls::size_types(v);
    list::fit(v);
    InvalidateRect(h, null(), 0);
}

/// Another scale or style: everything made from the look is made again.
unsafe fn restyle(v: &View, dpi: i32) {
    let old = v.look.replace(Rc::new(Look::new(dpi)));
    dress(v);
    drop(old); // the controls have let go of its fonts
    RedrawWindow(v.hwnd.get(), null(), null_mut(), RDW_INVALIDATE|RDW_ERASE|RDW_FRAME|RDW_ALLCHILDREN);
}

/// Gives the window and its controls the look.
unsafe fn dress(v: &View) {
    let (h, c) = (v.hwnd.get(), v.look().c);
    style::set_dark_title_bar(h, !c.light);
    let set = |attr: i32, value: u32| { DwmSetWindowAttribute(h, attr as u32, &value as *const _ as _, 4); };
    set(DWMWA_WINDOW_CORNER_PREFERENCE, if style::style().square() { 1 } else { 2 });
    let [border, caption, text] = if c.contrast { [u32::MAX; 3] } else { [c.line, c.bg, c.text] }; // Windows' own in a contrast theme
    set(DWMWA_BORDER_COLOR, border);
    set(DWMWA_CAPTION_COLOR, caption);
    set(DWMWA_TEXT_COLOR, text);
    controls::restyle(v);
    list::restyle(v);
    places::restyle(v);
    crumbs::restyle(v);
}

/// Everything in the window, in the order of Tab. False when Windows gives none.
pub(crate) unsafe fn controls(v: &View, filters: &[(&str, &str)]) -> bool {
    let _v6 = host::Controls6::enter();
    let h = v.hwnd.get();
    let mut m = Maker { v, ok: true };
    for (id, label) in [(BACK, strings::back()), (FORWARD, strings::forward()), (UP, strings::up()), (REFRESH, strings::refresh())] { m.button(id, label); }
    if v.folders { m.button(NEW, strings::new_folder()); }
    m.ok &= !crumbs::create(h, v).is_null();
    m.name(strings::address());
    m.edit(LOCATION);
    m.name(strings::search());
    m.edit(QUERY);
    m.name(strings::places());
    m.ok &= !places::create(h, v).is_null();
    m.name(strings::items());
    m.ok &= !list::create(h, v).is_null();
    m.add(LABEL, "STATIC", strings::name_label(v.folders), WS_VISIBLE|MIDDLE);
    m.edit(NAME);
    if !v.folders { m.types(filters); }
    m.button(IDOK, strings::accept(v.folders));
    m.button(IDCANCEL, strings::cancel());
    m.button(NATIVE, strings::native());
    let status = m.add(STATUS, "STATIC", "", WS_VISIBLE|MIDDLE|0x4000|0x80); // SS_ENDELLIPSIS, SS_NOPREFIX
    controls::tell(status, None);
    let tip = |label: &str, a: Action| {
        let key = shortcuts::get(a);
        if key.is_none() { label.to_owned() } else { format!("{label} ({})", key.display()) }
    };
    let mut tips = vec![(BACK, tip(strings::back(), Action::ExplorerBack)), (FORWARD, tip(strings::forward(), Action::ExplorerForward)),
        (UP, tip(strings::up(), Action::ExplorerParent)), (REFRESH, tip(strings::refresh(), Action::ExplorerRefresh))];
    if v.folders { tips.push((NEW, tip(strings::new_folder(), Action::ExplorerNewFolder))); }
    m.tips(&tips);
    for id in [BACK, FORWARD, UP] { EnableWindow(v.control(id), 0); } // until there is somewhere to go
    SendMessageW(h, WM_CHANGEUISTATE, UIS_INITIALIZE as usize, 0); // no focus outlines before the keyboard is used
    dress(v);
    layout(v);
    m.ok
}

pub(crate) fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\"))
}

/// `path` as the address field has it.
pub(crate) fn shown(path: &Path) -> String {
    if path == Path::new(THIS_PC) { strings::this_pc().into() } else { path.to_string_lossy().into_owned() }
}

// The common dialog can display just the profile name or a known folder,
// including when Vivaldi opens its file chooser at the user's home directory.
// Resolve only explicit filesystem locations, never an arbitrary relative path.
pub fn named_folder(label: &str) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::*;
    if label.is_empty() || label.contains(['\\','/',':']) { return None; }
    if let Some(profile)=std::env::var_os("USERPROFILE").map(PathBuf::from)
        && profile.file_name().is_some_and(|name|name.eq_ignore_ascii_case(label)) {
        return Some(profile);
    }
    [("Desktop",FOLDERID_Desktop),("Downloads",FOLDERID_Downloads),("Documents",FOLDERID_Documents),
     ("Pictures",FOLDERID_Pictures),("Music",FOLDERID_Music),("Videos",FOLDERID_Videos)]
        .iter().find(|(name,_)|name.eq_ignore_ascii_case(label)).and_then(|(_,id)|known_folder(id))
}

pub(crate) fn known_folder(id: &windows_sys::core::GUID) -> Option<PathBuf> {
    use windows_sys::Win32::{System::Com::CoTaskMemFree,UI::Shell::*};
    unsafe {
        let mut ptr=null_mut();
        if SHGetKnownFolderPath(id,KF_FLAG_DONT_VERIFY as u32,null_mut(),&mut ptr)<0 || ptr.is_null() { return None; }
        let mut len=0;
        while *ptr.add(len)!=0 { len+=1; }
        let path=PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(ptr,len)));
        CoTaskMemFree(ptr as _);
        Some(path)
    }
}
