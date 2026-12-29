//! The left pane: Quick access, drives and network drives, a list box painted like the explorer's pane. The cursor of the list
//! box is the keyboard's; the place the open folder is in is marked on its own, because the arrows open nothing.
use super::*;
use look::{focus_card, put};
use std::{cell::OnceCell, sync::mpsc::{Receiver, channel}};
use windows_sys::{core::w, Win32::{System::Com::*, UI::Shell::SIID_DRIVENET}};
use winrust_common::{backbuf::BackBuffer, drives, file_text::free_text, launch, quick_access::{self, same_path}, style::{BAD, mix}, tr};

struct Place {
    title: String,
    path: PathBuf,
    glyph: &'static str,
    icon: i32, // of a drive, in the system's image list; -1 = the glyph
    cap: Option<(u64, u64)>, // (free, total) bytes of a drive
    head: Option<String>, // the title of the section that begins with it. It is no row of its own: the keyboard would stop there
}

/// What the thread has read.
struct Found { places: Vec<Place>, pins: bool }

#[derive(Default)]
pub(crate) struct Places {
    rows: RefCell<Vec<Place>>,
    found: OnceCell<Receiver<Found>>,
    compact: Cell<bool>, // the explorer's "Decrease space between items"
    here: RefCell<PathBuf>, // the open folder
    mark: Cell<Option<usize>>, // the place it is in
    hot: Cell<Option<usize>>,
    press: Cell<Option<usize>>,
}

fn drives_label() -> &'static str { tr!("rust_explorer.drives_2") }
fn network_label() -> &'static str { tr!("rust_explorer.network_2") }

fn quick() -> Vec<Place> {
    let row = |title: String, path: PathBuf, glyph| Place { title, path, glyph, icon: -1, cap: None, head: None };
    let known = quick_access::known_folders();
    let pins = quick_access::load(&known);
    let cloud = std::env::var_os("OneDrive").map(PathBuf::from)
        .filter(|p| !pins.iter().any(|q| same_path(p, q)) && !marker(r"WinRust\quick-access-onedrive-hidden.txt") && p.is_dir());
    let mut all = vec![row(strings::home().into(), home(), "\u{E80F}")];
    all.extend(pins.into_iter().map(|p| {
        let own = known.iter().find(|f| same_path(&f.path, &p)).map(|f| f.glyph);
        let glyph = own.unwrap_or(if p.to_string_lossy().starts_with(r"\\") { "\u{E8CE}" } else { "\u{E718}" });
        row(quick_access::title(&p, &known), p, glyph)
    }));
    all.extend(cloud.map(|p| row("OneDrive".into(), p, "\u{E753}")));
    all.push(row(strings::this_pc().into(), THIS_PC.into(), "\u{E7F4}"));
    all[0].head = Some(quick_access::heading().to_uppercase());
    all
}

fn drives() -> Vec<Place> {
    // with administrator rights no shell extension is loaded for the sake of an icon
    let (net, local): (Vec<_>, Vec<_>) = drives::inventory(!launch::elevated()).into_iter().partition(|d| d.icon == SIID_DRIVENET);
    let mut all = vec![];
    for (head, glyph, section) in [(drives_label(), "\u{EDA2}", local), (network_label(), "\u{E8CE}", net)] {
        let first = all.len();
        all.extend(section.into_iter().map(|d| Place { title: d.title, path: d.root.into(), glyph, icon: d.sys, cap: d.cap, head: None }));
        if let Some(p) = all.get_mut(first) { p.head = Some(head.to_uppercase()); }
    }
    all
}

/// Makes the list box (id PLACES, a child of `h`, WS_TABSTOP) and has two threads read what is in it: a disk may
/// hang, and a folder pinned there must not hold up the drives.
pub(crate) unsafe fn create(h: HWND, v: &View) -> HWND {
    let flags = (LBS_NOTIFY|LBS_OWNERDRAWVARIABLE|LBS_HASSTRINGS|LBS_NOINTEGRALHEIGHT) as u32; // with strings a screen reader has something to read
    let list = CreateWindowExW(0, w!("LISTBOX"), null(), WS_CHILD|WS_VISIBLE|WS_TABSTOP|WS_CLIPSIBLINGS|WS_VSCROLL|flags, 0, 0, 1, 1, h, PLACES as usize as _, GetModuleHandleW(null()), null());
    if list.is_null() { return list; }
    controls::subclass(list, proc);
    v.places.compact.set(option("UseCompactMode", r"WinRust\folder-compact"));
    let ((tx, found), window) = (channel(), h as isize);
    for pins in [true, false] {
        let tx = tx.clone();
        let _ = std::thread::Builder::new().spawn(move || {
            let com = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0; // for the icons
            if tx.send(Found { places: if pins { quick() } else { drives() }, pins }).is_ok() { PostMessageW(window as _, DRIVES, 0, 0); }
            if com { CoUninitialize(); }
        });
    }
    // the pins are there when the window opens, unless one of them hangs
    while let Ok(f) = found.recv_timeout(Duration::from_millis(25)) {
        let pins = f.pins;
        add(v, f);
        if pins { break; }
    }
    let _ = v.places.found.set(found);
    list
}

/// Puts what was found where it belongs: the pins above the drives.
unsafe fn add(v: &View, f: Found) {
    let (list, p) = (v.control(PLACES), &v.places);
    let said: Vec<_> = f.places.iter().map(|p| w(&p.cap.map_or_else(|| p.title.clone(), |c| format!("{}, {}", p.title, free_text(c))))).collect();
    let at = if f.pins { 0 } else { p.rows.borrow().len() };
    p.rows.borrow_mut().splice(at..at, f.places);
    for (i, s) in said.iter().enumerate() { SendMessageW(list, LB_INSERTSTRING, at+i, s.as_ptr() as _); }
}

/// Adds what the thread has found since the last time.
unsafe fn take(v: &View) -> bool {
    let new: Vec<_> = v.places.found.get().into_iter().flat_map(|r| r.try_iter()).collect();
    let any = !new.is_empty();
    for f in new { add(v, f); }
    any
}

/// DRIVES: takes the drives the thread has read.
pub(crate) unsafe fn ready(v: &View) { if take(v) { mark(v); } }

/// Marks the place the open folder `path` is in.
pub(crate) unsafe fn follow(v: &View, path: &Path) {
    v.places.here.replace(path.into());
    take(v); // at the start the drives are often read before the window shows
    mark(v);
}

unsafe fn mark(v: &View) {
    let (list, p) = (v.control(PLACES), &v.places);
    let to = deepest(p.rows.borrow().iter().map(|r| r.path.as_path()), &p.here.borrow());
    let from = p.mark.replace(to);
    if from != to { for i in [from, to].into_iter().flatten() { redraw(list, i); } }
    if GetFocus() != list { cursor_to_mark(v, list); }
}

/// Without the keyboard its cursor waits on the marked place. The pane is not scrolled for that.
unsafe fn cursor_to_mark(v: &View, list: HWND) {
    let to = v.places.mark.get().map_or(-1, |i| i as isize);
    if SendMessageW(list, LB_GETCURSEL, 0, 0) == to { return; }
    let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0) as usize;
    for (m, wp) in [(WM_SETREDRAW, 0), (LB_SETCURSEL, to as usize), (LB_SETTOPINDEX, top), (WM_SETREDRAW, 1)] { SendMessageW(list, m, wp, 0); }
}

/// The place with the longest path that `open` is or lies in.
fn deepest<'a>(places: impl Iterator<Item = &'a Path>, open: &Path) -> Option<usize> {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let open = lower(open);
    places.map(lower).enumerate().filter(|(_, p)| open.starts_with(p)).max_by_key(|(_, p)| p.as_os_str().len()).map(|(i, _)| i)
}

/// Where place `i` leads.
pub(crate) fn path(v: &View, i: usize) -> Option<PathBuf> { v.places.rows.borrow().get(i).map(|p| p.path.clone()) }

/// Pixels of a section's heading and of the row below it. Together they are one row of the list box, which keeps its height in a byte.
fn heights(px: impl Fn(i32) -> i32, compact: bool, head: bool, drive: bool) -> (i32, i32) {
    let [title, row, tall] = if compact { [24, 26, 46] } else { [32, 34, 52] };
    let row = px(if drive { tall } else { row }).min(255);
    (if head { px(title).min(255-row) } else { 0 }, row)
}

fn size(v: &View, i: usize) -> Option<(i32, i32)> {
    let l = v.look();
    v.places.rows.borrow().get(i).map(|p| heights(|x| l.px(x), v.places.compact.get(), p.head.is_some(), p.cap.is_some()))
}

pub(crate) unsafe fn restyle(v: &View) {
    let (list, c) = (v.control(PLACES), v.look().c);
    SetWindowTheme(list, if c.contrast { null() } else if c.light { w!("Explorer") } else { w!("DarkMode_Explorer") }, null());
    for i in 0.. {
        let Some((head, row)) = size(v, i) else { break };
        SendMessageW(list, LB_SETITEMHEIGHT, i, (head+row) as isize);
    }
}

/// WM_MEASUREITEM and WM_DRAWITEM.
pub(crate) unsafe fn measure(v: &View, m: &mut MEASUREITEMSTRUCT) {
    if let Some((head, row)) = size(v, m.itemID as usize) { m.itemHeight = (head+row) as u32; }
}

pub(crate) unsafe fn draw(v: &View, d: &DRAWITEMSTRUCT) {
    let (i, l, r, s) = (d.itemID as usize, v.look(), d.rcItem, &v.places);
    let (c, px, compact) = (l.c, |x: i32| l.px(x), s.compact.get());
    let Some((head, _)) = size(v, i) else { return };
    thread_local!(static FRAME: BackBuffer = const { BackBuffer::new() });
    let dc = FRAME.with(|f| f.get(d.hDC, r.right, r.bottom));
    if dc.is_null() { return; }
    let rows = s.rows.borrow();
    let p = &rows[i];
    FillRect(dc, &r, l.bg);
    let row = RECT { left: px(8), top: r.top+head, right: r.right-px(8), bottom: r.bottom };
    if let Some(title) = &p.head {
        if i > 0 { fill(dc, RECT { left: px(16), top: r.top, right: row.right-px(8), bottom: r.top+1 }, c.line, 0); }
        put(dc, l.heading, title, RECT { left: px(18), top: r.top+px(6), right: row.right-px(8), bottom: row.top }, c.dim, DT_LEFT);
    }
    if p.path == Path::new(THIS_PC) { fill(dc, RECT { left: px(12), top: row.top, right: r.right-px(12), bottom: row.top+1 }, c.line, 0); }

    let (here, hot) = (s.mark.get() == Some(i), s.hot.get() == Some(i));
    let (card, text, dim) = c.row(c.bg, here, hot, GetFocus() == d.hwndItem);
    let accent = if card == c.accent { c.on_accent } else { c.accent }; // a contrast theme has cards in the accent colour
    if d.itemState & ODS_FOCUS != 0 && d.itemState & ODS_NOFOCUSRECT == 0 { focus_card(dc, &l, row, card, px(10)); }
    else if card != c.bg { fill(dc, row, card, px(10)); }
    if here { fill(dc, RECT { left: row.left, top: row.top+px(10), right: row.left+px(3), bottom: row.bottom-px(10) }, accent, px(3)); }

    let line = RECT { bottom: row.top+heights(px, compact, false, false).1, ..row }; // a drive has more below its title
    let x = row.left+px(25);
    if p.icon >= 0 {
        look::icon(dc, &l, p.icon, x-px(8), (line.top+line.bottom)/2);
    } else { put(dc, l.glyph, p.glyph, RECT { left: x-px(15), right: x+px(15), ..line }, if here { accent } else { dim }, DT_CENTER); }
    let (ink, room) = (if here || hot { text } else { dim }, RECT { left: row.left+px(48), right: row.right-px(8), ..line });
    // of a drive's name that is too long the letter stays
    let cut = p.title.rfind(" (").filter(|_| p.title.ends_with(":)") && l.width(l.small, &p.title) > room.right-room.left);
    let (name, letter) = p.title.split_at(cut.unwrap_or(p.title.len()));
    let end = room.right-cut.map_or(0, |_| l.width(l.small, letter));
    put(dc, l.small, name, RECT { right: end, ..room }, ink, DT_LEFT);
    put(dc, l.small, letter, RECT { left: end, ..room }, ink, DT_LEFT);
    if let Some((free, total)) = p.cap {
        let (top, tall, used) = (row.top+px(if compact { 24 } else { 30 }), px(4), 1.0-free as f32/total as f32);
        let bar = RECT { left: row.left+px(48), top, right: row.right-px(14), bottom: top+tall };
        fill(dc, bar, if c.contrast { text } else { mix(c.bg, c.text, 0.12) }, tall);
        if c.contrast { fill(dc, RECT { left: bar.left+1, top: top+1, right: bar.right-1, bottom: bar.bottom-1 }, card, tall-2); }
        let full = ((bar.right-bar.left) as f32*used) as i32;
        fill(dc, RECT { right: bar.left+full.max(tall), ..bar }, if used > 0.9 && !c.contrast { BAD } else { accent }, tall);
        put(dc, l.tiny, &free_text((free, total)), RECT { left: bar.left, top: bar.bottom+px(1), right: row.right-px(8), bottom: row.bottom-px(2) }, dim, DT_LEFT);
    }
    BitBlt(d.hDC, r.left, r.top, r.right-r.left, r.bottom-r.top, dc, r.left, r.top, SRCCOPY);
}

unsafe fn rect(list: HWND, i: usize) -> RECT {
    let mut r = RECT::default();
    SendMessageW(list, LB_GETITEMRECT, i, &mut r as *mut _ as isize);
    r
}

unsafe fn redraw(list: HWND, i: usize) { InvalidateRect(list, &rect(list, i), 0); }

/// The row at the point `at` of a mouse message; None on a heading and below the last row.
unsafe fn hit(v: &View, list: HWND, at: isize) -> Option<usize> {
    let i = SendMessageW(list, LB_ITEMFROMPOINT, 0, at) as usize; // the nearest one; more than 16 bits when the point is outside the list box
    let ((head, _), r, y) = (size(v, i)?, rect(list, i), (at >> 16) as i16 as i32);
    (r.top+head..r.bottom).contains(&y).then_some(i)
}

unsafe fn hover(v: &View, list: HWND, to: Option<usize>) {
    let from = v.places.hot.replace(to);
    if from == to { return; }
    for i in [from, to].into_iter().flatten() { redraw(list, i); }
    if to.is_some() { controls::watch_leave(list); }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    let Some(v) = view(GetParent(h)) else { return controls::below(h, m, wp, lp) };
    let s = &v.places;
    let open = |i: isize| v.act(PLACES, OPENED, i);
    match m {
        WM_ERASEBKGND => { // the rows paint all of theirs
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let n = s.rows.borrow().len();
            if n > 0 { r.top = rect(h, n-1).bottom; }
            if r.top < r.bottom { FillRect(wp as _, &r, v.look().bg); }
            return 1;
        }
        // The click is ours: Windows' own moves the cursor, and scrolls, on the press.
        WM_LBUTTONDOWN => {
            s.press.set(hit(v, h, lp));
            if s.press.get().is_some() { SetFocus(h); SetCapture(h); }
            return 0;
        }
        WM_LBUTTONDBLCLK => return 0, // the first click opened it
        WM_LBUTTONUP => {
            let press = s.press.take();
            if press.is_some() { ReleaseCapture(); }
            if let Some(i) = press.filter(|_| hit(v, h, lp) == press) { open(i as isize); }
            return 0;
        }
        WM_MOUSEMOVE => hover(v, h, hit(v, h, lp)),
        WM_MOUSELEAVE => hover(v, h, None),
        WM_KEYDOWN if wp == VK_SPACE as usize => {
            if lp & 1<<30 == 0 { open(SendMessageW(h, LB_GETCURSEL, 0, 0)); }
            return 0;
        }
        WM_CHAR if wp == ' ' as usize => return 0,
        _ => {}
    }
    let r = controls::below(h, m, wp, lp);
    match m {
        WM_SETFOCUS | WM_KILLFOCUS => {
            if m == WM_KILLFOCUS { cursor_to_mark(v, h); }
            else if s.press.get().is_none() { // by Tab: into view with the cursor
                let i = SendMessageW(h, LB_GETCURSEL, 0, 0).max(0);
                SendMessageW(h, LB_SETCURSEL, i as usize, 0);
            }
            if let Some(i) = s.mark.get() { redraw(h, i); }
        }
        WM_MOUSEWHEEL | WM_VSCROLL => { // other rows are under the pointer now
            let mut at = POINT::default();
            GetCursorPos(&mut at);
            ScreenToClient(h, &mut at);
            hover(v, h, hit(v, h, (at.y as isize) << 16 | at.x as isize & 0xFFFF));
        }
        _ => {}
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deepest_place_holds_the_open_folder() {
        let places = [r"C:\Users\me", r"C:\Users\me\Desktop", THIS_PC, r"C:\", r"D:\", r"\\nas\share\"].map(Path::new);
        let at = |open: &str| deepest(places.into_iter(), Path::new(open));
        assert_eq!(at(r"c:\users\ME\desktop\new"), Some(1));
        assert_eq!(at(r"C:\Users\me\Desktop2"), Some(0), "whole names only");
        assert_eq!(at(r"C:\Windows"), Some(3));
        assert_eq!(at(THIS_PC), Some(2));
        assert_eq!(at(r"\\NAS\share\films"), Some(5));
        assert_eq!(at(r"E:\"), None);
        assert_eq!(at(""), None);
    }

    #[test]
    fn a_row_with_its_heading_fits_into_a_byte_at_any_scale() {
        for dpi in [96, 144, 288, 336, 480] {
            for (compact, drive) in [(false, false), (false, true), (true, true)] {
                let (head, row) = heights(|x| (x*dpi+48)/96, compact, true, drive);
                assert!(row > 0 && head >= 0 && head+row <= 255, "{dpi}: {head} {row}");
            }
        }
        assert_eq!(heights(|x| x, false, true, true), (32, 52));
        assert_eq!(heights(|x| x, true, false, false), (0, 26));
    }
}
