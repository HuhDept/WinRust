//! rust-explorer: the sync state of files in OneDrive and other cloud folders, as Explorer shows it: only in the cloud, on this PC,
//! always kept on this PC, on its way, failed. Windows is asked in the background and only for rows on screen; in other
//! folders, and while the program that syncs them is not running, for nothing. The shell says when a state changes (sh/later.rs).
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::{collections::HashMap, sync::{Condvar, Mutex, Once, atomic::AtomicIsize}, time::{Duration, Instant}};
use windows::Win32::{Foundation::PROPERTYKEY, System::Com::{COINIT_MULTITHREADED, CoInitializeEx}, UI::Shell::{IShellItem, IShellItem2, SHCreateItemFromParsingName, SHCreateItemFromRelativeName}};
use windows::core::HSTRING;
use winrust_common::style::rgb;

mod marks;
mod roots;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Sync { Cloud, Here, Kept, Moving, Failed }

/// System.StorageProviderState
const STATE: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xe77e90df_6271_4f5b_834f_2dd1f245dda4), pid: 3 };

impl Sync {
    fn from(n: u32) -> Option<Sync> {
        match n {
            1 => Some(Sync::Cloud),
            2 => Some(Sync::Here),
            3 => Some(Sync::Kept),
            4..=6 | 10 => Some(Sync::Moving), // waits to go up or to come down, is on its way, is being changed
            7 | 8 => Some(Sync::Failed), // error, warning
            _ => None, // not synced
        }
    }

    fn look(self, light: bool) -> (&'static str, u32) {
        let green = if light { rgb(16, 124, 16) } else { rgb(108, 203, 95) };
        let blue = if light { rgb(0, 103, 192) } else { rgb(96, 190, 255) };
        match self {
            Sync::Cloud => ("\u{E753}", blue),
            Sync::Here => ("\u{E930}", green),
            Sync::Kept => ("\u{EC61}", green),
            Sync::Moving => ("\u{E895}", blue),
            Sync::Failed => ("\u{EA39}", if light { rgb(196, 43, 28) } else { rgb(255, 120, 110) }),
        }
    }
}

/// What is known of a file, the listing it was last asked for in (a reload asks again and shows the old state until then), and how
/// often it was asked for: only the answer to the last time counts.
struct Known { state: Option<Sync>, era: u32, asked: u32 }
struct Ask { era: u32, asked: u32, list: isize, path: PathBuf }

/// By path in lower case.
static KNOWN: Mutex<Option<HashMap<String, Known>>> = Mutex::new(None);
/// The list a new state is not drawn in yet; 0 = none.
static NEW: AtomicIsize = AtomicIsize::new(0);
static ASKS: (Mutex<Vec<Ask>>, Condvar) = (Mutex::new(Vec::new()), Condvar::new());
/// The least time between two repaints for new states: a first look at a big folder and a busy sync bring many at once.
const REPAINT: Duration = Duration::from_millis(100);

fn with_known<R>(f: impl FnOnce(&mut HashMap<String, Known>) -> R) -> R {
    f(KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

fn key(path: &Path) -> String { path.to_string_lossy().to_lowercase() }

thread_local!(static HERE: Cell<Option<(u32, bool)>> = const { Cell::new(None) });

/// Whether the folder on screen is synced. Looked up once for every listing and when the window comes to the front.
fn synced_here() -> bool {
    let era = wm::LISTING.current();
    if let Some((of, here)) = HERE.get() && of == era { return here; }
    let Some((list, dir)) = ST.with(|c| c.try_borrow().ok().map(|st| (st.list, st.dir.clone()))) else { return false };
    let here = !desk() && !in_zip() && roots::synced(&dir);
    HERE.set(Some((era, here)));
    follow(list, here.then_some(dir));
    here
}

/// The window comes to the front: the program that syncs the folder may have been started or closed since.
pub(crate) unsafe fn look_again() {
    let Some((main, list)) = ST.with(|c| c.try_borrow().ok().map(|st| (st.main_list, st.list))) else { return };
    let Some((_, before)) = HERE.take() else { return };
    if synced_here() == before { return; }
    ask_again();
    if marquee::custom_rows(main) { measure_columns(main, true); }
    InvalidateRect(list, ptr::null(), 0);
}

/// Every state is asked for again when its row is drawn.
fn ask_again() {
    let era = wm::LISTING.current().wrapping_sub(1);
    with_known(|known| known.values_mut().for_each(|k| k.era = era));
}

/// Has the shell report changes in `dir` and no more in the folder before it.
fn follow(list: HWND, dir: Option<PathBuf>) {
    thread_local!(static HEARD: RefCell<Option<(PathBuf, u32)>> = const { RefCell::new(None) });
    HEARD.with_borrow_mut(|heard| {
        if heard.as_ref().map(|h| &h.0) == dir.as_ref() { return; }
        if let Some((_, id)) = heard.take() { crate::sh::stop_hearing(id); }
        *heard = dir.map(|d| (d.clone(), crate::sh::hear_states(unsafe { GetAncestor(list, GA_ROOT) } as isize, &d)));
    });
}

/// The state of row `i` as far as it is known; asks for it when it was not asked for in this listing.
fn state(list: HWND, i: usize) -> Option<Sync> {
    if !synced_here() { return None; }
    let path = ST.with(|c| c.try_borrow().ok().and_then(|st| st.rows.get(i).filter(|r| !r.hdr).map(|r| st.dir.join(&r.name))))?;
    let era = wm::LISTING.current();
    let (state, ask) = with_known(|known| {
        if known.len() > 5000 { known.clear(); }
        let k = known.entry(key(&path)).or_insert(Known { state: None, era: era.wrapping_sub(1), asked: 0 });
        (k.state, (k.era != era).then(|| k.ask(era)))
    });
    if let Some(asked) = ask { push(list, asked, path); }
    state
}

impl Known {
    fn ask(&mut self, era: u32) -> u32 {
        (self.era, self.asked) = (era, self.asked.wrapping_add(1));
        self.asked
    }
}

fn push(list: HWND, asked: u32, path: PathBuf) {
    static START: Once = Once::new();
    START.call_once(|| (0..2).for_each(|_| { std::thread::spawn(read); }));
    let ask = Ask { era: wm::LISTING.current(), asked, list: list as isize, path };
    ASKS.0.lock().unwrap_or_else(|e| e.into_inner()).push(ask);
    ASKS.1.notify_one();
}

/// A worker: the row drawn last goes first, those of older listings and those asked for again since are dropped.
fn read() {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let mut folder = None;
    loop {
        let ask = {
            let mut asks = ASKS.0.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                match asks.pop() { Some(a) if wm::LISTING.is_live(a.era) => break a, Some(_) => {} None => asks = ASKS.1.wait(asks).unwrap_or_else(|e| e.into_inner()) }
            }
        };
        let key = key(&ask.path);
        if with_known(|known| known.get(&key).is_some_and(|k| k.asked == ask.asked)) {
            let now = unsafe { ask_shell(&mut folder, ask.era, &ask.path) };
            let new = with_known(|known| known.get_mut(&key).is_some_and(|k| k.asked == ask.asked && std::mem::replace(&mut k.state, now) != now));
            if new { NEW.store(ask.list, Relaxed); }
        }
        show();
    }
}

/// Draws the list again for the states that are new, at once or after a wait. While files wait to be read only when it is time.
fn show() {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    if NEW.load(Relaxed) == 0 { return; }
    let wait = LAST.lock().unwrap_or_else(|e| e.into_inner()).map_or(Duration::ZERO, |at| REPAINT.saturating_sub(at.elapsed()));
    if !wait.is_zero() {
        if ASKS.0.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|a| wm::LISTING.is_live(a.era)) { return; } // whoever reads the next one looks again
        std::thread::sleep(wait);
    }
    let list = NEW.swap(0, Relaxed);
    if list != 0 {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        unsafe { InvalidateRect(list as HWND, ptr::null(), 0) };
    }
}

/// The folder of the last file, opened: finding a file in it takes the shell a hundredth of the time a whole path does.
type Folder = Option<(u32, PathBuf, IShellItem)>;

unsafe fn ask_shell(folder: &mut Folder, era: u32, path: &Path) -> Option<Sync> {
    let path = crate::exact::row_path(path.parent()?, &path.file_name()?.to_string_lossy());
    let (dir, name) = (path.parent()?, path.file_name()?);
    if folder.as_ref().is_none_or(|f| f.0 != era || f.1 != dir) {
        *folder = Some((era, dir.to_path_buf(), SHCreateItemFromParsingName(&HSTRING::from(dir.as_os_str()), None).ok()?));
    }
    let item: IShellItem2 = SHCreateItemFromRelativeName(&folder.as_ref()?.2, &HSTRING::from(name), None).ok()?;
    Sync::from(item.GetUInt32(&STATE).ok()?)
}

/// WM_SYNC: a file changed, and with it maybe its state, or so many that only the folder is named. Then those on screen are asked for
/// again as they are drawn.
pub(crate) unsafe fn told(wp: WPARAM, lp: LPARAM) {
    let Some(path) = crate::sh::picture_path(wp, lp) else { return };
    if !synced_here() { return; }
    let (list, all) = ST.with_borrow(|st| (st.list, crate::pins::same_path(&st.dir, &path)));
    let era = wm::LISTING.current();
    if all {
        ask_again();
        InvalidateRect(list, ptr::null(), 0);
    } else if let Some(asked) = with_known(|known| known.get_mut(&key(&path)).map(|k| k.ask(era))) {
        push(list, asked, path);
    }
}

/// The Status column of the details: the list's fifth, shown as the second. The other four keep their numbers, by which they are
/// sorted and remembered. Outside synced folders it has no width.
pub(crate) const COLUMN: usize = 4;

thread_local!(static WANTED: Cell<i32> = const { Cell::new(0) }); // width in the folder on screen

pub(crate) fn title() -> &'static str {
    t!("Состояние", "Status", ar: "الحالة", ja: "状態", pt: "Status", zh: "状态", cs: "Stav", es: "Estado", de: "Status", fr: "Statut", tr: "Durum", tw: "狀態", ko: "상태", uk: "Стан", pl: "Stan")
}

pub(crate) unsafe fn add_column(list: HWND) {
    let mut text = w(title());
    let c = LVCOLUMNW { mask: LVCF_TEXT | LVCF_WIDTH, pszText: text.as_mut_ptr(), ..Default::default() };
    SendMessageW(list, LVM_INSERTCOLUMNW, COLUMN, &c as *const _ as isize);
    SendMessageW(list, LVM_SETCOLUMNORDERARRAY, 5, &[0i32, COLUMN as i32, 1, 2, 3] as *const _ as isize);
}

/// Another folder is on screen: whether it needs the column (`dc` has the header's font).
pub(crate) unsafe fn measure(dc: HDC) {
    WANTED.set(if synced_here() { label_width(dc, title()) + sc(CELL_LEFT) + sc(HEADER_RIGHT) } else { 0 });
}

/// The width the column is to have where the others leave `room` px: it goes first when there is no room for all.
pub(crate) unsafe fn wanted(list: HWND, room: i32) -> i32 { if details(list) && room >= WANTED.get() { WANTED.get() } else { 0 } }

/// The List view has one width for all columns, which is not this one's.
unsafe fn details(list: HWND) -> bool { SendMessageW(list, LVM_GETVIEW, 0, 0) == LV_VIEW_DETAILS as isize }

/// Its width now.
pub(crate) unsafe fn width(list: HWND) -> i32 { if details(list) { SendMessageW(list, LVM_GETCOLUMNWIDTH, COLUMN, 0) as i32 } else { 0 } }

pub(crate) unsafe fn set_width(list: HWND, width: i32) {
    if width != self::width(list) { SendMessageW(list, LVM_SETCOLUMNWIDTH, COLUMN, width as isize); }
}

/// The state of details row `i`, in `r`.
pub(crate) unsafe fn draw_row(list: HWND, dc: HDC, i: usize, r: RECT) {
    if let Some(s) = state(list, i) { glyph(dc, r, s, 14, DT_LEFT); }
}

unsafe fn glyph(dc: HDC, r: RECT, s: Sync, px: i32, align: u32) {
    let (icon, colour) = s.look(winrust_common::style::style().light());
    let old = SelectObject(dc, kept_font(px, 400, winrust_common::style::icon_face()) as HFONT);
    SetBkMode(dc, TRANSPARENT as i32);
    text(dc, icon, r, colour, align);
    SelectObject(dc, old);
}

/// The icon views: the state goes over the picture of an item once it is drawn. They count all items as on screen, and going
/// through them for every repaint freezes a big folder.
pub(crate) unsafe fn on_item(cd: &NMLVCUSTOMDRAW) -> LRESULT {
    match cd.nmcd.dwDrawStage {
        CDDS_ITEMPREPAINT if cd.dwItemType == overlays::LVCDI_ITEM && synced_here() => return CDRF_NOTIFYPOSTPAINT as isize,
        CDDS_ITEMPOSTPAINT => marks::draw(cd.nmcd.hdr.hwndFrom, cd.nmcd.hdc, cd.nmcd.dwItemSpec),
        _ => {}
    }
    CDRF_DODEFAULT as isize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_follow_windows_numbers() {
        assert_eq!([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map(Sync::from), [None, Some(Sync::Cloud), Some(Sync::Here), Some(Sync::Kept), Some(Sync::Moving), Some(Sync::Moving), Some(Sync::Moving), Some(Sync::Failed), Some(Sync::Failed), None, Some(Sync::Moving)]);
    }
}
