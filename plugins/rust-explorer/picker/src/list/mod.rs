//! The files and folders: Windows' list view, which asks for a row's texts when it needs them, painted like the explorer's.
mod columns;
mod draw;
mod icons;
mod menu;
mod order;
mod rename;

use super::*;
use controls::{below, subclass, watch_leave};
use order::Order;
use winrust_common::file_text::DateFormat;

pub(crate) use columns::fit;
pub(crate) use draw::empty;
pub(crate) use icons::icons_ready;
pub(crate) use menu::menu;
pub(crate) use rename::{editing, rename, renamed};

/// To the list itself: the selection may have changed. Going from one row to another is two notifications, and a refresh selects the
/// same name again, so the window is told once, after comparing.
const CHANGED: u32 = WM_APP+20;

thread_local! { static ORDER: Cell<Order> = const { Cell::new((0, false)) }; } // for the next window, too, like the last folder

#[derive(Default)]
pub(crate) struct List {
    rows: RefCell<Vec<Row>>, // of the open folder, folders first and by name, hidden ones too
    shown: RefCell<Vec<u32>>, // which of them are in the list
    dir: RefCell<PathBuf>,
    drives: Cell<bool>, // This PC
    entered: Cell<bool>, // the rows are of another folder than those on screen
    dates: Cell<DateFormat>,
    kb: Cell<bool>, // sizes in KB, as chosen in the explorer
    hidden: Cell<(bool, bool)>, // shown: hidden files, protected ones among them
    left_out: Cell<bool>, // there are rows, but none for this search
    loading: Cell<bool>,
    compact: Cell<bool>,
    wish: Cell<[i32; 3]>, // widths of the columns after the name, while there is room for them
    widths: Cell<[i32; 4]>, // 0: not shown
    sizing: Cell<bool>, // the columns get their widths
    hot: Cell<i32>, // the row under the pointer, or -1
    changed: Cell<bool>, // CHANGED is on its way
    cues: Cell<bool>, // the keyboard's row has its outline: the keyboard is in use
    revealed: Cell<bool>, // or this is the folder one comes from
    was: RefCell<Option<(String, bool)>>, // the selection the window knows of
    edit: Cell<Option<(HWND, usize, RECT)>>, // the field over a name, its row and its place
    old: RefCell<(PathBuf, String)>, // the folder and the name it is about, whatever is in the list by the time it ends
    renamed: RefCell<Option<(PathBuf, String, String)>>,
    icons: icons::Icons,
}

impl List {
    /// The keyboard's row has its outline while the list has the focus.
    fn marked(&self) -> bool { self.cues.get() || self.revealed.get() }

    fn row<R>(&self, i: usize, f: impl FnOnce(&Row) -> R) -> Option<R> {
        let (rows, shown) = (self.rows.borrow(), self.shown.borrow());
        Some(f(rows.get(*shown.get(i)? as usize)?))
    }
}

/// The order of the rows; choosing folders has fewer columns to sort by.
fn order(v: &View) -> Order { Some(ORDER.get()).filter(|o| o.0 < columns::count(v)).unwrap_or_default() }

fn sort(v: &View, order: Order) {
    ORDER.set(order);
    v.act(LIST, ORDERED, 0);
}

/// Makes the list (id LIST, a child of `h`, WS_TABSTOP). Called with comctl32 6 active.
pub(crate) unsafe fn create(h: HWND, v: &View) -> HWND {
    let list = CreateWindowExW(0, w("SysListView32").as_ptr(), null(), WS_CHILD|WS_VISIBLE|WS_TABSTOP|WS_CLIPSIBLINGS|LVS_REPORT|LVS_OWNERDATA|LVS_SINGLESEL|LVS_SHOWSELALWAYS|LVS_SHAREIMAGELISTS,
        0, 0, 1, 1, h, LIST as usize as _, GetModuleHandleW(null()), null());
    if list.is_null() { return list; }
    let s = &v.list;
    s.hidden.set((option("Hidden", r"rust-explorer\show-hidden"), option("ShowSuperHidden", r"rust-explorer\show-system")));
    s.compact.set(option("UseCompactMode", r"WinRust\folder-compact"));
    s.kb.set(std::env::var_os("APPDATA").and_then(|a| std::fs::read_to_string(Path::new(&a).join(r"rust-explorer\size-format.txt")).ok()).is_some_and(|t| t.trim() == "kb"));
    s.hot.set(-1);
    winrust_common::type_name::clear_type_cache(); // since the last window another program may have given a type its name
    let look = LVS_EX_FULLROWSELECT|LVS_EX_DOUBLEBUFFER|LVS_EX_LABELTIP;
    SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, look as usize, look as isize);
    SendMessageW(list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, winrust_common::drives::small_icons());
    for k in 0..columns::count(v) { SendMessageW(list, LVM_INSERTCOLUMNW, k, &LVCOLUMNW::default() as *const _ as isize); }
    subclass(list, list_proc);
    subclass(SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND, columns::header_proc);
    list
}

/// Fonts, colours, themes, row height after `v.look` changed.
pub(crate) unsafe fn restyle(v: &View) {
    let (l, list) = (v.look(), v.control(LIST));
    let header = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
    for (h, dark, light) in [(list, "DarkMode_Explorer", "Explorer"), (header, "DarkMode_ItemsView", "ItemsView")] {
        let name = w(if l.c.light { light } else { dark });
        SetWindowTheme(h, if l.c.contrast { null() } else { name.as_ptr() }, null());
    }
    for (m, c) in [(LVM_SETBKCOLOR, l.c.list), (LVM_SETTEXTBKCOLOR, l.c.list), (LVM_SETTEXTCOLOR, l.c.text)] { SendMessageW(list, m, 0, c as isize); }
    SendMessageW(list, WM_SETFONT, l.text as usize, 0);
    // A row is as tall as its tallest image: an empty one. The list reads its height only when the view changes, and forgets where it was.
    let top = SendMessageW(list, LVM_GETTOPINDEX, 0, 0);
    // Its width puts the name where `draw` has it, so that Windows' tip of a name cut short lies over it; 13 is what Windows adds.
    let tall = ImageList_Create(l.px(28)-13, l.px(if v.list.compact.get() { 28 } else { 34 }), ILC_COLOR32, 1, 1);
    ImageList_Destroy(SendMessageW(list, LVM_SETIMAGELIST, LVSIL_STATE as usize, tall));
    for view in [LV_VIEW_ICON, LV_VIEW_DETAILS] { SendMessageW(list, LVM_SETVIEW, view as usize, 0); }
    let last = v.list.shown.borrow().len() as isize-1;
    for i in [last, top] { if last >= 0 { SendMessageW(list, LVM_ENSUREVISIBLE, i as usize, 0); } }
    columns::dress(v);
    fit(v);
}

/// The rows of folder `dir`, or of the same one read again. Nothing is shown before `arrange`.
pub(crate) unsafe fn fill(v: &View, dir: &Path, rows: Vec<Row>) {
    let s = &v.list;
    if s.edit.take().is_some() { SendMessageW(v.control(LIST), LVM_CANCELEDITLABEL, 0, 0); } // of the rows that go
    s.shown.take();
    s.rows.replace(rows);
    s.dates.set(DateFormat::load());
    if s.dir.replace(dir.into()) == dir { return; }
    s.entered.set(true);
    s.icons.enter(dir);
    let drives = dir == Path::new(THIS_PC);
    if s.drives.replace(drives) != drives { columns::dress(v); }
}

/// Filters by the typed `query` and the file `mask` ("" = folders only, as in "*.jpg;*.png"), sorts, and shows the result. The keyboard's row is the one named
/// `reveal`, scrolled into view and selected if `select`; without it the first row, and none is selected. Returns how many rows there are.
pub(crate) unsafe fn arrange(v: &View, query: &str, mask: &str, reveal: Option<&str>, select: bool) -> usize {
    let (s, list) = (&v.list, v.control(LIST));
    let rows = s.rows.borrow();
    let shown = order::arrange(&rows, query, mask, order(v), s.hidden.get());
    let n = shown.len();
    let name = |i: &u32| rows[*i as usize].name.as_str();
    // a path may have been typed in another case than the folder has
    let at = reveal.and_then(|r| shown.iter().position(|i| name(i) == r).or_else(|| shown.iter().position(|i| name(i).eq_ignore_ascii_case(r))));
    s.left_out.set(n == 0 && (!query.trim().is_empty() || !mask.is_empty() && rows.iter().any(|r| !r.dir && !order::concealed(r.attrs, s.hidden.get()))));
    drop(rows);
    SendMessageW(list, WM_SETREDRAW, 0, 0);
    mark(list, usize::MAX, 0);
    s.shown.replace(shown);
    s.hot.set(-1);
    s.revealed.set(at.is_some());
    let entered = s.entered.take();
    SendMessageW(list, LVM_SETITEMCOUNT, n, if entered { 0 } else { LVSICF_NOSCROLL as isize });
    if n > 0 {
        if entered { SendMessageW(list, LVM_ENSUREVISIBLE, 0, 0); }
        mark(list, at.unwrap_or(0), if select && at.is_some() { LVIS_FOCUSED|LVIS_SELECTED } else { LVIS_FOCUSED });
        if let Some(i) = at { SendMessageW(list, LVM_ENSUREVISIBLE, i, 0); }
    }
    SendMessageW(list, WM_SETREDRAW, 1, 0);
    fit(v);
    columns::repaint(list);
    n
}

/// Makes `state` the state of row `i`, or of all (usize::MAX).
unsafe fn mark(list: HWND, i: usize, state: u32) {
    let it = LVITEMW { state, stateMask: LVIS_FOCUSED|LVIS_SELECTED, ..Default::default() };
    SendMessageW(list, LVM_SETITEMSTATE, i, &it as *const _ as isize);
}

unsafe fn next(v: &View, flag: u32) -> Option<usize> { usize::try_from(SendMessageW(v.control(LIST), LVM_GETNEXTITEM, usize::MAX, flag as isize)).ok() }

fn named(v: &View, i: usize) -> Option<(String, bool)> { v.list.row(i, |r| (r.name.clone(), r.dir)) }

/// The selected row: its name and whether it is a folder.
pub(crate) unsafe fn selected(v: &View) -> Option<(String, bool)> { named(v, next(v, LVNI_SELECTED)?) }

/// The row the keyboard is on, if that is to be seen.
pub(crate) unsafe fn focused(v: &View) -> Option<(String, bool)> { if v.list.marked() { named(v, next(v, LVNI_FOCUSED)?) } else { None } }

/// Selects the keyboard's row if none is. False: there are no rows.
pub(crate) unsafe fn first(v: &View) -> bool {
    let Some(i) = next(v, LVNI_SELECTED).or_else(|| next(v, LVNI_FOCUSED)) else { return false };
    choose(v, i);
    true
}

unsafe fn choose(v: &View, i: usize) {
    mark(v.control(LIST), i, LVIS_FOCUSED|LVIS_SELECTED);
    SendMessageW(v.control(LIST), LVM_ENSUREVISIBLE, i, 0);
}

/// `setup` for `setup.exe`: the only file shown that is called so but for its ending, unless a row has just that name.
pub(crate) fn complete(v: &View, name: &str) -> Option<String> {
    let (rows, shown) = (v.list.rows.borrow(), v.list.shown.borrow());
    let (name, all) = (name.to_lowercase(), || shown.iter().map(|&i| &rows[i as usize]));
    if name.is_empty() || all().any(|r| r.name.to_lowercase() == name) { return None; }
    let mut same = all().filter(|r| !r.dir && r.name.rsplit_once('.').is_some_and(|(stem, _)| stem.to_lowercase() == name));
    same.next().filter(|_| same.next().is_none()).map(|r| r.name.clone())
}

/// "Name ↑"
pub(crate) fn order_text(v: &View) -> String {
    let (column, down) = order(v);
    format!("{} {}", columns::label(v, column), if down { "↓" } else { "↑" })
}

/// "Loading…" in place of "This folder is empty".
pub(crate) unsafe fn loading(v: &View, on: bool) {
    if v.list.loading.replace(on) != on { InvalidateRect(v.control(LIST), null(), 0); }
}

/// For this window: the explorer's own switch stays as it is.
pub(crate) unsafe fn toggle_hidden(v: &View) {
    let (hidden, system) = v.list.hidden.get();
    v.list.hidden.set((!hidden, system));
}

/// WM_NOTIFY of the list; None for what is not its.
pub(crate) unsafe fn notify(v: &View, n: *const NMHDR) -> Option<isize> {
    let (s, list) = (&v.list, v.control(LIST));
    if (*n).hwndFrom != list { return None; }
    match (*n).code {
        NM_CUSTOMDRAW => return Some(draw::list(v, &*(n as *const NMLVCUSTOMDRAW))),
        LVN_GETDISPINFOW => tell(v, &mut (*(n as *mut NMLVDISPINFOW)).item),
        LVN_ODFINDITEMW => return Some(find(v, &*(n as *const NMLVFINDITEMW))),
        LVN_ITEMCHANGED => {
            let c = &*(n as *const NMLISTVIEW);
            if (c.uOldState ^ c.uNewState) & LVIS_SELECTED != 0 && !s.changed.replace(true) { PostMessageW(list, CHANGED, 0, 0); }
        }
        LVN_COLUMNCLICK => {
            let k = (*(n as *const NMLISTVIEW)).iSubItem as usize;
            sort(v, (k, order(v) == (k, false)));
        }
        NM_DBLCLK if (*(n as *const NMITEMACTIVATE)).iItem >= 0 => v.act(LIST, OPENED, 0),
        LVN_BEGINLABELEDITW => return Some(rename::begin(v, list, &(*(n as *const NMLVDISPINFOW)).item)),
        LVN_ENDLABELEDITW => rename::end(v, list, &(*(n as *const NMLVDISPINFOW)).item),
        _ => {}
    }
    Some(0)
}

/// The texts of a row: Windows' for a tip, screen readers for every column.
unsafe fn tell(v: &View, it: &mut LVITEMW) {
    let i = it.iItem as usize;
    if it.mask & LVIF_IMAGE != 0 { it.iImage = v.list.row(i, |r| icons::of(v, r, false)).unwrap_or(-1); }
    if it.mask & LVIF_TEXT == 0 || it.pszText.is_null() || it.cchTextMax <= 0 { return; }
    let text = v.list.row(i, |r| columns::cell(&v.list, r, it.iSubItem as usize)).unwrap_or_default();
    let mut text: Vec<u16> = text.encode_utf16().take(it.cchTextMax as usize-1).collect();
    text.pop_if(|c| matches!(c, 0xD800..0xDC00)); // half a character
    text.push(0);
    std::ptr::copy_nonoverlapping(text.as_ptr(), it.pszText, text.len());
}

/// A row by the first letters of its name; a drive by its letter, too.
unsafe fn find(v: &View, f: &NMLVFINDITEMW) -> isize {
    if f.lvfi.flags & (LVFI_STRING|LVFI_PARTIAL) == 0 || f.lvfi.psz.is_null() { return -1; }
    let len = (0..).take_while(|&i| *f.lvfi.psz.add(i) != 0).count();
    let typed = String::from_utf16_lossy(std::slice::from_raw_parts(f.lvfi.psz, len));
    let (rows, shown) = (v.list.rows.borrow(), v.list.shown.borrow());
    order::find(shown.len(), f.iStart.max(0) as usize, &typed, |i| {
        let r = &rows[shown[i] as usize];
        [Some(&*r.name), r.drive.as_ref().map(|d| &*d.title)].into_iter().flatten()
    }).map_or(-1, |i| i as isize)
}

unsafe fn redraw(list: HWND, i: i32) {
    if let Some(r) = usize::try_from(i).ok().and_then(|i| draw::bounds(list, i)) { InvalidateRect(list, &RECT { left: 0, right: i32::MAX, ..r }, 0); }
}

/// The pointer is at `at` in the list, or gone.
unsafe fn hover(v: &View, h: HWND, at: Option<POINT>) {
    let i = at.map_or(-1, |pt| SendMessageW(h, LVM_HITTEST, 0, &mut LVHITTESTINFO { pt, ..Default::default() } as *mut _ as isize) as i32);
    let old = v.list.hot.replace(i);
    if old == i { return; }
    if i >= 0 { watch_leave(h); }
    redraw(h, old);
    redraw(h, i);
}

unsafe extern "system" fn list_proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    let Some(v) = view(GetParent(h)) else { return below(h, m, wp, lp) };
    let point = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
    match m {
        WM_ERASEBKGND => return 1, // `draw` leaves nothing out, and it goes through a picture
        WM_WINDOWPOSCHANGED if (*(lp as *const WINDOWPOS)).cx < v.list.widths.get().iter().sum() => fit(v), // before the list finds that it has to scroll sideways
        WM_NOTIFY if lp != 0 && (*(lp as *const NMHDR)).hwndFrom == SendMessageW(h, LVM_GETHEADER, 0, 0) as HWND => {
            if let Some(r) = columns::header(v, h, lp as *const NMHDR) { return r; }
        }
        WM_CTLCOLOREDIT => {
            let l = v.look();
            SetTextColor(wp as _, l.c.text);
            SetBkColor(wp as _, l.c.pill);
            return l.pill as isize;
        }
        WM_TIMER if wp == 42 => { KillTimer(h, wp); return 0; } // a second click on a row: when it is due the list would select the row again, also after a click beside it
        WM_DESTROY => { ImageList_Destroy(SendMessageW(h, LVM_SETIMAGELIST, LVSIL_STATE as usize, 0)); }
        CHANGED => {
            v.list.changed.set(false);
            let now = selected(v);
            if v.list.was.replace(now.clone()) != now { v.act(LIST, SELECTED, 0); }
            return 0;
        }
        _ => {}
    }
    let r = below(h, m, wp, lp);
    match m {
        WM_WINDOWPOSCHANGED => fit(v),
        WM_MOUSEMOVE => hover(v, h, Some(point)),
        WM_MOUSELEAVE => hover(v, h, None),
        WM_MOUSEWHEEL => { // other rows are under the pointer
            let mut at = point;
            ScreenToClient(h, &mut at);
            hover(v, h, Some(at));
        }
        WM_SETFOCUS | WM_KILLFOCUS | WM_UPDATEUISTATE => { // the selection has the accent colour only with the focus
            v.list.cues.set(SendMessageW(h, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS == 0);
            InvalidateRect(h, null(), 0);
        }
        _ => {}
    }
    r
}
