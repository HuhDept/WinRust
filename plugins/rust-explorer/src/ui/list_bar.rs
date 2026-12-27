#![allow(unsafe_op_in_unsafe_fn)]
//! The scrollbars of a file list in the style's colours. Windows draws its own ones from a fixed theme, black or white, and
//! again by itself while they are dragged, so a cover with our thumb lies over each. The pointer goes through the cover: the
//! real bar underneath does all the work, and the cover repeats its thumb. Off by default (#3606).
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent};
use winrust_common::backbuf::BackBuffer;

const DOWN: usize = 3; // subclass ids on the list, one per bar; the subclass data is the cover
const ACROSS: usize = 4;

thread_local! {
    static THUMBS_AT: RefCell<HashMap<isize, (i32, i32, bool)>> = RefCell::new(HashMap::new()); // cover: thumb's start, end, pointed at
    static HELD: Cell<usize> = const { Cell::new(0) }; // the bar whose button is down
}

fn marker() -> PathBuf { crate::compact_marker().with_file_name("styled-scrollbars") }

pub(crate) fn on() -> bool { marker().exists() }

pub(crate) fn label() -> &'static str { t!("Полосы прокрутки в цветах стиля", "Scrollbars in the style's colors", ar: "أشرطة التمرير بألوان النمط", ja: "スクロール バーをスタイルの色にする", pt: "Barras de rolagem nas cores do estilo", zh: "滚动条使用样式颜色", cs: "Posuvníky v barvách stylu", es: "Barras de desplazamiento con los colores del estilo", de: "Bildlaufleisten in den Farben des Stils", fr: "Barres de défilement aux couleurs du style", tr: "Kaydırma çubukları stilin renklerinde", tw: "捲軸使用樣式色彩", ko: "스타일 색상의 스크롤 막대", uk: "Смуги прокручування в кольорах стилю", pl: "Paski przewijania w kolorach stylu") }

/// Remembers the choice for the next windows and shows it in this one.
pub(crate) fn toggle() {
    crate::flip_marker(&marker());
    let (main, grouped) = ST.with_borrow(|st| (st.main_list, st.glist));
    for list in [main, grouped].into_iter().filter(|l| !l.is_null()) {
        unsafe {
            if on() { attach(list) } else { detach(list) }
            RedrawWindow(list, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_FRAME);
        }
    }
}

/// Takes the covers away: Windows' own bars are seen again.
unsafe fn detach(list: HWND) {
    for id in [DOWN, ACROSS] {
        let mut cover = 0usize;
        if GetWindowSubclass(list, Some(list_side), id, &mut cover) == 0 { continue; }
        RemoveWindowSubclass(list, Some(list_side), id);
        DestroyWindow(cover as HWND);
    }
}

/// Covers the bars of `list`; again after a restyle does nothing.
pub(crate) unsafe fn attach(list: HWND) {
    let parent = GetParent(list);
    if parent.is_null() { return; }
    for id in [DOWN, ACROSS] {
        let mut old = 0usize;
        if GetWindowSubclass(list, Some(list_side), id, &mut old) != 0 { continue; }
        // a static control lets the pointer through by itself
        let cover = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), WS_CHILD | WS_CLIPSIBLINGS, 0, 0, 0, 0, parent, ptr::null_mut(), ptr::null_mut(), ptr::null());
        if cover.is_null() { continue; }
        SetWindowSubclass(cover, Some(cover_side), id, 0);
        SetWindowSubclass(list, Some(list_side), id, cover as usize);
    }
    SetWindowLongPtrW(list, GWL_STYLE, GetWindowLongPtrW(list, GWL_STYLE) | WS_CLIPSIBLINGS as isize);
}

/// Puts the cover over the bar as it is now.
unsafe fn sync(list: HWND, id: usize, cover: HWND) {
    if GetWindowLongPtrW(list, GWL_STYLE) as u32 & WS_VISIBLE == 0 { return; } // also while WM_SETREDRAW is off: the paint after it comes here
    let has = GetWindowLongPtrW(list, GWL_STYLE) as u32 & if id == DOWN { WS_VSCROLL } else { WS_HSCROLL } != 0;
    let mut info: SCROLLBARINFO = std::mem::zeroed();
    info.cbSize = size_of::<SCROLLBARINFO>() as u32;
    if !has || GetScrollBarInfo(list, if id == DOWN { OBJID_VSCROLL } else { OBJID_HSCROLL }, &mut info) == 0 {
        ShowWindow(cover, SW_HIDE);
        return;
    }
    let (r, mut at, mut p) = (info.rcScrollBar, std::mem::zeroed::<RECT>(), std::mem::zeroed::<POINT>());
    GetWindowRect(cover, &mut at);
    GetCursorPos(&mut p);
    let hot = HELD.get() == id || (HELD.get() == 0 && PtInRect(&r, p) != 0 && WindowFromPoint(p) == list);
    let look = (info.xyThumbTop, info.xyThumbBottom, hot);
    if THUMBS_AT.with_borrow_mut(|m| m.insert(cover as isize, look)) != Some(look) { InvalidateRect(cover, ptr::null(), 0); }
    let same = (at.left, at.top, at.right, at.bottom) == (r.left, r.top, r.right, r.bottom);
    if !same || GetWindowLongPtrW(cover, GWL_STYLE) as u32 & WS_VISIBLE == 0 {
        let mut o = POINT { x: r.left, y: r.top };
        ScreenToClient(GetParent(list), &mut o);
        SetWindowPos(cover, HWND_TOP, o.x, o.y, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOCOPYBITS);
    }
    UpdateWindow(cover); // with the rows, not after them
}

unsafe extern "system" fn list_side(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, data: usize) -> LRESULT {
    let cover = data as HWND;
    let press = m == WM_NCLBUTTONDOWN && wp == if id == DOWN { HTVSCROLL } else { HTHSCROLL } as usize;
    if press { HELD.set(id); sync(h, id, cover); }
    let res = DefSubclassProc(h, m, wp, lp); // a press returns when the button is up again
    if press { HELD.set(0); }
    match m {
        WM_WINDOWPOSCHANGED if (*(lp as *const WINDOWPOS)).flags & SWP_HIDEWINDOW != 0 => { ShowWindow(cover, SW_HIDE); }
        WM_NCMOUSEMOVE => {
            sync(h, id, cover);
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
        }
        WM_PAINT | WM_NCPAINT | WM_WINDOWPOSCHANGED | WM_NCMOUSELEAVE | WM_VSCROLL | WM_HSCROLL | WM_NCLBUTTONDOWN => sync(h, id, cover),
        _ => {}
    }
    res
}

unsafe extern "system" fn cover_side(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, _data: usize) -> LRESULT {
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            thread_local!(static FRAME: BackBuffer = const { BackBuffer::new() });
            let (mut ps, mut cr): (PAINTSTRUCT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
            let wdc = BeginPaint(h, &mut ps);
            GetClientRect(h, &mut cr);
            let dc = FRAME.with(|f| f.get(wdc, cr.right, cr.bottom));
            if !dc.is_null() {
                paint(dc, cr, id, THUMBS_AT.with_borrow(|m| m.get(&(h as isize)).copied().unwrap_or_default()));
                BitBlt(wdc, 0, 0, cr.right, cr.bottom, dc, 0, 0, SRCCOPY);
            }
            EndPaint(h, &ps);
            return 0;
        }
        WM_NCDESTROY => { THUMBS_AT.with_borrow_mut(|m| m.remove(&(h as isize))); }
        _ => {}
    }
    DefSubclassProc(h, m, wp, lp)
}

/// The same thumb as the left pane's: thin at rest, wider while it is pointed at or held.
unsafe fn paint(dc: HDC, cr: RECT, id: usize, (from, to, hot): (i32, i32, bool)) {
    fill(dc, cr, listbg(), 0);
    if to <= from { return; }
    let size = sc(if hot { 8 } else { 4 });
    let c = mix(listbg(), pal().text, if HELD.get() == id { 0.55 } else if hot { 0.42 } else { 0.28 });
    let r = if id == DOWN {
        let x = (cr.right - size) / 2;
        rc(x, from, x + size, to)
    } else {
        let y = (cr.bottom - size) / 2;
        rc(from, y, to, y + size)
    };
    fill(dc, r, c, size);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list with too many rows gets its cover exactly over the bar, at the bar's thumb; one that fits has none.
    #[test]
    fn the_cover_follows_the_real_bar() {
        unsafe {
            let inst = GetModuleHandleW(ptr::null());
            let host = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 300, 220, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | LVS_REPORT | LVS_OWNERDATA, 0, 0, 280, 200, host, ptr::null_mut(), inst, ptr::null());
            let mut c: LVCOLUMNW = std::mem::zeroed();
            c.mask = LVCF_WIDTH;
            c.cx = 100;
            SendMessageW(list, LVM_INSERTCOLUMNW, 0, &c as *const _ as isize);
            attach(list);
            attach(list);
            let mut data = 0usize;
            assert_ne!(GetWindowSubclass(list, Some(list_side), DOWN, &mut data), 0);
            let cover = data as HWND;
            let shown = || GetWindowLongPtrW(cover, GWL_STYLE) as u32 & WS_VISIBLE != 0;
            let look = || THUMBS_AT.with_borrow(|m| m[&(cover as isize)]);

            SendMessageW(list, LVM_SETITEMCOUNT, 500, 0);
            sync(list, DOWN, cover);
            let mut info: SCROLLBARINFO = std::mem::zeroed();
            info.cbSize = size_of::<SCROLLBARINFO>() as u32;
            assert_ne!(GetScrollBarInfo(list, OBJID_VSCROLL, &mut info), 0);
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(cover, &mut r);
            let b = info.rcScrollBar;
            assert!(shown());
            assert_eq!((r.left, r.top, r.right, r.bottom), (b.left, b.top, b.right, b.bottom));
            let first = look();

            SendMessageW(list, LVM_ENSUREVISIBLE, 499, 0);
            sync(list, DOWN, cover);
            assert!(look().0 > first.0, "the thumb went down with the rows");

            SendMessageW(list, LVM_SETITEMCOUNT, 2, 0);
            sync(list, DOWN, cover);
            assert!(!shown(), "everything fits: no bar, no cover");

            detach(list);
            assert_eq!((IsWindow(cover), GetWindowSubclass(list, Some(list_side), DOWN, &mut data)), (0, 0), "switched off: nothing is left");
            DestroyWindow(host);
        }
    }
}
