//! Window card icon cache, background icon loader, and DWM thumbnail registration.

use super::*;
use super::preview_state::PVWND;

/// A card's icon: the program's own at card size once `EXE_CARDS` has it, until then (or when the shell has none) `own`.
pub(super) struct CardIcon {
    pub(super) exe: String, // "" = a generic host: the window's icon stays
    pub(super) own: HICON,  // a copy, destroyed with the popup's cards
}

type ExeIcon = (String, i32); // exe path, pixels
const RELAUNCH: &str = "relaunch:"; // a key naming an icon resource instead of a shell item

thread_local! {
    // Each popup owns copies of its windows' icons until it is relaid out or closed.
    pub(super) static CARD_ICONS: RefCell<HashMap<usize, Vec<CardIcon>>> = RefCell::new(HashMap::new());
    // Card-size icons by program, kept between popups: asking the shell takes milliseconds per icon, far more on a slow disk.
    pub(super) static EXE_CARDS: RefCell<HashMap<ExeIcon, HICON>> = RefCell::new(HashMap::new());
    static EXE_ASKED: RefCell<HashSet<ExeIcon>> = RefCell::new(HashSet::new()); // with the worker now
}
static EXE_DONE: Mutex<Vec<(ExeIcon, isize)>> = Mutex::new(Vec::new());

/// Loads `key` on the icon thread; `host` then gets CARD_ICON_READY.
unsafe fn ask_exe_icon(host: HWND, key: ExeIcon) {
    static WORK: OnceLock<mpsc::Sender<(isize, ExeIcon)>> = OnceLock::new();
    let tx = WORK.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(isize, ExeIcon)>();
        crate::shared::spawn(move || {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            for (host, key) in rx {
                let icon = match key.0.strip_prefix(RELAUNCH) { Some(res) => relaunch_icon(res, key.1), None => item_icon(&key.0, key.1) };
                EXE_DONE.lock().unwrap().push((key, icon as isize));
                PostMessageW(host as HWND, CARD_ICON_READY, 0, 0);
            }
        });
        tx
    });
    if EXE_ASKED.with_borrow_mut(|a| a.insert(key.clone())) && tx.send((host as isize, key.clone())).is_err() {
        EXE_ASKED.with_borrow_mut(|a| a.remove(&key));
    }
}

/// CARD_ICON_READY: keeps what the worker loaded and repaints the open popups. An icon the shell does not have is not
/// kept, so the next popup asks again.
pub(crate) unsafe fn take_exe_icons() {
    let done = std::mem::take(&mut *EXE_DONE.lock().unwrap());
    if done.is_empty() { return; }
    for (key, icon) in done {
        EXE_ASKED.with_borrow_mut(|a| a.remove(&key));
        if icon != 0 { keep_exe_icon(key, icon as HICON); }
    }
    for host in [SWWND.get(), PVWND.get()] {
        if !host.is_null() && IsWindowVisible(host) != 0 { InvalidateRect(host, null(), 0); }
    }
}

pub(super) unsafe fn keep_exe_icon(key: ExeIcon, icon: HICON) {
    EXE_CARDS.with_borrow_mut(|m| {
        if m.len() >= EXE_CARD_CAP {
            for (_, old) in m.drain() { DestroyIcon(old); }
        }
        if let Some(old) = m.insert(key, icon) { DestroyIcon(old); }
    });
}

/// Drops cached card-size exe icons when style, DPI, or icon size changes so stale GDI handles are freed.
pub(crate) unsafe fn clear_exe_cards() {
    EXE_CARDS.with_borrow_mut(|m| {
        for (_, old) in m.drain() { DestroyIcon(old); }
        m.shrink_to_fit();
    });
    EXE_ASKED.with_borrow_mut(|a| { a.clear(); a.shrink_to_fit(); });
}

/// A card icon the shell renders the same way for every window that names `key`: from `EXE_CARDS` when an earlier
/// popup loaded it. The card holds a copy too, so a cache flush while the popup is open still leaves it an icon.
pub(super) unsafe fn shared_card_icon(key: &ExeIcon) -> Option<CardIcon> {
    EXE_CARDS.with_borrow(|m| m.get(key).copied()).map(|ic| CardIcon { exe: key.0.clone(), own: CopyIcon(ic) })
}

/// The icon the bar already has for `w`, null if none. Not the caller's to destroy.
unsafe fn bar_icon(w: HWND) -> HICON {
    let pid = pid_of(w);
    META.with_borrow(|m| m.get(&(w as usize)).filter(|e| e.0 == pid).map_or(null_mut(), |e| e.3))
}

fn copy(icon: HICON) -> HICON { if icon.is_null() { null_mut() } else { unsafe { CopyIcon(icon) } } }

pub(super) unsafe fn load_card_icon(host: HWND, w: HWND) -> CardIcon {
    // A window that names its own icon (the tools of wintools share one exe) keeps it, as the bar button does.
    let res = win_relaunch_icon(w);
    let exe = exe_of(w);
    let named = if !res.is_empty() {
        Some(format!("{RELAUNCH}{res}"))
    } else if is_app_frame(&exe) {
        // keyed by the shell item the worker renders for it
        store_frame_aumid(w, &win_aumid(w)).map(|app| format!(r"shell:AppsFolder\{app}"))
    } else { None };
    // Rendering these on the bar's thread held up the previews behind them (#4676): the worker does it.
    if let Some(name) = named {
        let key = (name, sc(48));
        if let Some(c) = shared_card_icon(&key) { return c; }
        ask_exe_icon(host, key.clone());
        let bar = bar_icon(w);
        return CardIcon { exe: key.0, own: copy(if bar.is_null() { icon_of(w) } else { bar }) };
    }
    // Generic hosts represent many unrelated applications; preserve the window's icon.
    let exe = if is_host(&exe) { String::new() } else { exe };
    if !exe.is_empty() {
        let key = (exe.clone(), sc(48));
        if EXE_CARDS.with_borrow(|m| m.contains_key(&key)) { return CardIcon { exe, own: null_mut() }; }
        ask_exe_icon(host, key);
    }
    // the bar's icon of this window is at hand; asking the window itself can wait 40 ms twice for a busy one
    let bar = bar_icon(w);
    let icon = if !bar.is_null() {
        bar
    } else if !exe.is_empty() {
        // the program's own icon is on its way: the class icon costs no message to a busy window
        let c = GetClassLongPtrW(w, GCLP_HICON);
        (if c != 0 { c } else { GetClassLongPtrW(w, GCLP_HICONSM) }) as HICON
    } else {
        icon_of(w)
    };
    CardIcon { exe, own: copy(icon) }
}

/// The icon to draw for card `k` of `host` now, null if there is none. Not the caller's to destroy.
pub(super) fn card_icon(host: HWND, k: usize) -> HICON {
    CARD_ICONS.with_borrow(|all| {
        let Some(c) = all.get(&(host as usize)).and_then(|icons| icons.get(k)) else { return null_mut() };
        resolve_icon(c)
    })
}

pub(super) fn resolve_icon(c: &CardIcon) -> HICON {
    EXE_CARDS.with_borrow(|m| m.get(&(c.exe.clone(), sc(48))).copied()).unwrap_or(c.own)
}

pub(crate) struct Thumbnail {
    pub(super) id: isize,
    pub(super) destination: RECT,
}

pub(super) fn fit_thumbnail(area: RECT, src: SIZE) -> Option<RECT> {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    if w <= 0 || h <= 0 || src.cx <= 0 || src.cy <= 0 { return None; }
    let k = (w as f32 / src.cx as f32).min(h as f32 / src.cy as f32).min(1.0);
    let (dw, dh) = (((src.cx as f32 * k) as i32).max(1), ((src.cy as f32 * k) as i32).max(1));
    let (x, y) = (area.left + (w - dw) / 2, area.top + (h - dh) / 2);
    Some(RECT { left: x, top: y, right: x + dw, bottom: y + dh })
}

/// DWM may draw a live or retained frame over a card. A successful registration alone does not mean a frame exists.
pub(crate) unsafe fn register_card(host: HWND, w: HWND, r: &RECT) -> Option<Thumbnail> {
    let mut affinity = WDA_NONE;
    if GetWindowDisplayAffinity(w, &mut affinity) != 0 && affinity != WDA_NONE { return None; }
    let mut id = 0isize;
    if DwmRegisterThumbnail(host, w, &mut id) != 0 { return None; }
    let mut src = SIZE { cx: 0, cy: 0 };
    let destination = (DwmQueryThumbnailSourceSize(id, &mut src) >= 0).then(|| fit_thumbnail(preview_area_with(r, false), src)).flatten();
    let Some(destination) = destination else {
        DwmUnregisterThumbnail(id);
        return None;
    };
    let p = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY,
        rcDestination: destination,
        rcSource: zeroed(),
        opacity: 255,
        fVisible: 1,
        fSourceClientAreaOnly: 0,
    };
    if DwmUpdateThumbnailProperties(id, &p) < 0 {
        DwmUnregisterThumbnail(id);
        return None;
    }
    Some(Thumbnail { id, destination })
}

/// Fits a preview to its window's size again; true when it moved.
pub(crate) unsafe fn refit_card(t: &mut Thumbnail, r: &RECT) -> bool {
    let mut src = SIZE { cx: 0, cy: 0 };
    if DwmQueryThumbnailSourceSize(t.id, &mut src) < 0 { return false; }
    let Some(d) = fit_thumbnail(preview_area_with(r, false), src) else { return false };
    let o = t.destination;
    if (d.left, d.top, d.right, d.bottom) == (o.left, o.top, o.right, o.bottom) { return false; }
    let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION, rcDestination: d, rcSource: zeroed(), opacity: 255, fVisible: 1, fSourceClientAreaOnly: 0 };
    if DwmUpdateThumbnailProperties(t.id, &p) < 0 { return false; }
    t.destination = d;
    true
}

/// The cards of `host` start with the icons the bar has at hand.
pub(crate) unsafe fn seed_cards(host: HWND, wins: &[HWND]) {
    let icons = wins.iter().map(|&w| CardIcon { exe: String::new(), own: copy(bar_icon(w)) }).collect();
    if let Some(old) = CARD_ICONS.with_borrow_mut(|all| all.insert(host as usize, icons)) {
        for c in old { if !c.own.is_null() { DestroyIcon(c.own); } }
    }
}

/// Loads the icon of card `k`. False when the popup is no longer `current` once the icon is there: asking a window for
/// it lets other messages in.
pub(crate) unsafe fn fill_card(host: HWND, k: usize, w: HWND, current: impl Fn() -> bool) -> bool {
    let icon = load_card_icon(host, w);
    if !current() {
        if !icon.own.is_null() { DestroyIcon(icon.own); }
        return false;
    }
    let old = CARD_ICONS.with_borrow_mut(|all| match all.get_mut(&(host as usize)).and_then(|v| v.get_mut(k)) {
        Some(slot) => std::mem::replace(slot, icon),
        None => icon,
    });
    if !old.own.is_null() { DestroyIcon(old.own); }
    true
}

pub(crate) unsafe fn unregister(host: HWND, ids: &mut Vec<Option<Thumbnail>>) {
    if let Some(icons) = CARD_ICONS.with_borrow_mut(|all| all.remove(&(host as usize))) {
        for c in icons { if !c.own.is_null() { DestroyIcon(c.own); } }
    }
    ids.drain(..).flatten().for_each(|thumb| {
        DwmUnregisterThumbnail(thumb.id);
    });
}

