//! What waits unread in WhatsApp and Discord: their icons with a red number behind the logo, only while something waits.
//! The app itself says what is unread: the number in its title, or the badge it puts on its taskbar button. Both stay until
//! the messages are read. Only an app that never said either is counted by its notifications since it was last in front.

use super::*;

const ICON: i32 = 16; // logical px
const PILL_H: i32 = 14;
const FIRST: i32 = SPEED - 1; // the element of APPS[0], the next ones below it

struct App {
    exes: &'static [&'static str],
    brands: &'static [&'static str], // what its title calls it
    ids: &'static [&'static str],    // how its notifications' app id starts, lower case
    open: &'static str,
    web: bool, // its page is in a WebView2, whose own hidden window has the title with the number
}

const APPS: [App; 2] = [
    App { exes: &["whatsapp.root.exe", "whatsapp.exe"], brands: &["WhatsApp", "WhatsApp Business"], ids: &["5319275a.whatsappdesktop"], open: "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", web: true },
    App { exes: &["discord.exe", "discordptb.exe", "discordcanary.exe"], brands: &["Discord", "Discord PTB", "Discord Canary"], ids: &["com.squirrel.discord"], open: "com.squirrel.Discord.Discord", web: false },
];

/// One app with something unread: `n` messages, 0 when its own `badge` says it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Item { pub(super) app: usize, pub(super) n: u32, pub(super) win: HWND, badge: HICON }

thread_local! {
    static ITEMS: RefCell<Vec<Item>> = const { RefCell::new(Vec::new()) };
    static READ: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) }; // notifications that were there while their app was in front
    static SPOKE: Cell<[bool; APPS.len()]> = const { Cell::new([false; APPS.len()]) }; // it said itself what is unread, once
    static WEB: Cell<[HWND; APPS.len()]> = const { Cell::new([null_mut(); APPS.len()]) };
    static ICONS: Cell<[Option<HICON>; APPS.len()]> = const { Cell::new([None; APPS.len()]) };
}

/// Whether the bar shows them at all.
pub(crate) fn wanted() -> bool {
    #[cfg(test)]
    return true;
    #[cfg(not(test))]
    { on() && opt(Opt::NoUnread) == 0 }
}

fn app_of(exe: &str) -> Option<usize> {
    let name = exe.rsplit(['\\', '/']).next()?;
    APPS.iter().position(|a| a.exes.contains(&name))
}

/// The notifications of `app` not read yet; `front`: the app is in use, so all there are now count as read.
fn waiting(app: usize, notes: &[(u32, String)], read: &mut Vec<u32>, front: bool) -> u32 {
    let own = |id: &str| { let id = id.to_lowercase(); APPS[app].ids.iter().any(|p| id.starts_with(p)) };
    let mut n = 0;
    for (id, _) in notes.iter().filter(|(_, aumid)| own(aumid)) {
        if front && !read.contains(id) { read.push(*id); }
        n += u32::from(!read.contains(id));
    }
    n
}

/// The number in a title of `app`; Some(0): its title, without a number. None: not its title.
fn told_in(app: usize, title: &str) -> Option<u32> {
    let title: String = title.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}')).collect();
    discord::count_in(&title, APPS[app].brands).or_else(|| discord::count_in(&format!("(0) {title}"), APPS[app].brands))
}

/// The number in the title of the page `app` shows in its WebView2.
unsafe fn web_told(app: usize) -> u32 {
    let told = |w: HWND| {
        let mut b = [0u16; 256];
        let n = GetWindowTextW(w, b.as_mut_ptr(), 256).max(0) as usize;
        told_in(app, &String::from_utf16_lossy(&b[..n]))
    };
    let mut known = WEB.get();
    if !APPS[app].web { return 0; }
    if !known[app].is_null() && let Some(n) = told(known[app]) { return n; }
    let (class, mut w) = (wide("Chrome_WidgetWin_1"), null_mut());
    known[app] = null_mut();
    for _ in 0..1000 {
        w = FindWindowExW(null_mut(), w, class.as_ptr(), null());
        if w.is_null() { break; }
        // a browser's tab has the same title
        if told(w).is_some() && exe_of(w).ends_with("\\msedgewebview2.exe") { known[app] = w; break; }
    }
    WEB.set(known);
    if known[app].is_null() { 0 } else { told(known[app]).unwrap_or(0) }
}

/// The badge `app` has on its taskbar button, also while its window is hidden in the tray.
unsafe fn badge_of(app: usize) -> HICON {
    OVERLAYS.with_borrow(|v| v.iter().rev().find(|(w, _)| app_of(&exe_of(*w)) == Some(app)).map_or(null_mut(), |&(_, icon)| icon))
}

/// The number to show, 0: the badge. None: nothing is unread. `spoke`: the app has said it itself before, so its silence counts.
fn verdict(told: u32, badge: bool, waits: u32, spoke: &mut bool) -> Option<u32> {
    *spoke |= told > 0 || badge;
    if told > 0 { Some(told) } else if badge { Some(0) } else { (!*spoke && waits > 0).then_some(waits.min(100)) }
}

/// Once a second: looks again. Whether what is shown changed.
pub(super) unsafe fn read() -> bool {
    if !wanted() { return !ITEMS.take().is_empty(); }
    let mut wins: [Vec<HWND>; APPS.len()] = Default::default();
    BTNS.with_borrow(|b| for &w in b.iter().flat_map(|b| &b.wins) {
        if let Some(a) = app_of(&exe_of(w)) { wins[a].push(w); }
    });
    let notes: Vec<(u32, String)> = match notif::LIST.try_lock() {
        Ok(l) => l.iter().flatten().map(|n| (n.id, n.aumid.clone())).collect(),
        Err(_) => return false, // being read: the next look has it
    };
    let fg = APP_FG.get();
    let front = if fg.is_null() || IsIconic(fg) != 0 || IsWindowVisible(fg) == 0 { None } else { app_of(&exe_of(fg)) };
    let now: Vec<Item> = READ.with_borrow_mut(|read| {
        read.retain(|id| notes.iter().any(|n| n.0 == *id));
        (0..APPS.len()).filter_map(|app| {
            let waits = waiting(app, &notes, read, front == Some(app));
            let told = wins[app].iter().filter_map(|&w| told_in(app, &win_title(w))).max().unwrap_or(0).max(web_told(app));
            let (badge, mut spoke) = (badge_of(app), SPOKE.get());
            let n = verdict(told, !badge.is_null(), waits, &mut spoke[app]);
            SPOKE.set(spoke);
            n.map(|n| Item { app, n, win: wins[app].first().copied().unwrap_or(null_mut()), badge })
        }).collect()
    });
    ITEMS.with_borrow_mut(|i| { let new = *i != now; *i = now; new })
}

/// The width of one in the bar: air, the icon, and the number's pill or the app's badge.
fn cell_w(n: u32) -> i32 { sc(6 + ICON + 3) + pill_w(n) + sc(6) }

fn pill_w(n: u32) -> i32 {
    if n == 0 { sc(PILL_H) } else { sc((7 * discord::label(n).len() as i32 + 6).max(PILL_H)) }
}

/// The cells from `x` on: the element, its left and its right edge.
fn cells() -> Vec<(i32, i32, i32, Item)> {
    let mut x = clock_place::left_end() + sc(4);
    ITEMS.with_borrow(|v| v.iter().map(|&i| {
        let left = x;
        x += cell_w(i.n);
        (FIRST - i.app as i32, left, x, i)
    }).collect())
}

/// How far they push the app's name to the right.
pub(super) fn width() -> i32 { cells().last().map_or(0, |c| c.2 - clock_place::left_end()) }

/// The element `h` is one of these.
pub(super) fn is(h: i32) -> bool { (FIRST - APPS.len() as i32 + 1..=FIRST).contains(&h) }

pub(super) fn hit(x: i32) -> Option<i32> {
    cells().into_iter().find(|c| (c.1..c.2).contains(&x)).map(|c| c.0)
}

unsafe fn icon(i: &Item) -> HICON {
    let mut have = ICONS.get();
    let ic = *have[i.app].get_or_insert_with(|| {
        // its own picture; a button's icon belongs to the button, which may go
        item_icon(&format!(r"shell:AppsFolder\{}", APPS[i.app].open), sc(32).max(32))
    });
    ICONS.set(have);
    if !ic.is_null() || i.win.is_null() { return ic; }
    BTNS.with_borrow(|b| b.iter().find(|b| b.wins.contains(&i.win)).map_or(null_mut(), |b| b.icon))
}

pub(super) unsafe fn paint(dc: HDC, cr: RECT, air: i32) {
    for (h, left, right, i) in cells() {
        let lit = hv(h, HOT.get() == h) * 0.1 + press_t(h) * 0.07;
        mac::wash(dc, RECT { left, right, top: air, bottom: cr.bottom - air }, lit, sc(8));
        let (x, s) = (left + sc(6), sc(ICON));
        let ic = icon(&i);
        if !ic.is_null() { mac::draw_icon(dc, ic, x as f32, ((cr.bottom - s) / 2) as f32, s as f32, 0.0); }
        let (px, pw, ph) = (x + s + sc(3), pill_w(i.n), sc(PILL_H));
        let top = (cr.bottom - ph) / 2;
        let pill = RECT { left: px, top, right: px + pw, bottom: top + ph };
        if i.n == 0 {
            let badge = badge_of(i.app); // asked again: the one of the last look may be gone
            if !badge.is_null() { mac::draw_icon(dc, badge, px as f32, top as f32, ph as f32, 0.0); }
        } else {
            fill(dc, pill, BAD, ph);
            let font = CreateFontW(-sc(10), 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
            let was = SelectObject(dc, font as HGDIOBJ);
            text(dc, &discord::label(i.n), pill, 0xFF_FF_FF, DT_CENTER);
            SelectObject(dc, was);
            DeleteObject(font as HGDIOBJ);
        }
    }
}

/// A click on the element `h`: the app's window comes up, or the app is opened. False: it is none of these.
pub(super) unsafe fn click(h: i32) -> bool {
    let Some(i) = ITEMS.with_borrow(|v| v.iter().copied().find(|i| FIRST - i.app as i32 == h)) else { return false };
    if !i.win.is_null() && IsWindow(i.win) != 0 { bring(i.win) } else { open(&wide(&format!(r"shell:AppsFolder\{}", APPS[i.app].open))) }
    true
}

/// For the preview and the tests: what to show.
pub(super) fn sample(v: &[(usize, u32)]) {
    ITEMS.set(v.iter().map(|&(app, n)| Item { app, n, win: null_mut(), badge: null_mut() }).collect());
}

#[test]
fn notifications_count_until_their_app_is_used() {
    let notes = [(1, "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App".to_string()), (2, "Mail!App".into()), (3, "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App".into()), (4, "com.squirrel.Discord.Discord".into())];
    let mut read = Vec::new();
    assert_eq!((waiting(0, &notes, &mut read, false), waiting(1, &notes, &mut read, false)), (2, 1));
    assert_eq!(waiting(0, &notes, &mut read, true), 0); // its window is in front
    assert_eq!(waiting(0, &notes, &mut read, false), 0); // and they stay read after it
    let more = [notes.to_vec(), vec![(9, notes[0].1.clone())]].concat();
    assert_eq!((waiting(0, &more, &mut read, false), waiting(1, &more, &mut read, false)), (1, 1));
}

#[test]
fn what_the_app_says_stays_until_it_is_read() {
    let mut spoke = false;
    assert_eq!(verdict(0, false, 2, &mut spoke), Some(2)); // it has said nothing yet: its notifications
    assert_eq!(verdict(0, true, 0, &mut spoke), Some(0)); // opened, but its badge is still there
    assert_eq!(verdict(3, true, 0, &mut spoke), Some(3));
    assert_eq!(verdict(0, false, 2, &mut spoke), None); // read: old notifications do not bring it back
}

#[test]
fn whatsapps_own_title_has_the_number() {
    for (title, n) in [("(3) WhatsApp Business", Some(3)), ("WhatsApp Business", Some(0)), ("\u{200e}(12) WhatsApp", Some(12)), ("(3) WhatsApp - Google Chrome", None), ("Mail", None), ("", None)] {
        assert_eq!(told_in(0, title), n, "{title}");
    }
}

/// With WhatsApp open: its page is found. Prints no title.
#[test]
#[ignore]
fn whatsapps_page_is_found() {
    let n = unsafe { web_told(0) };
    println!("found: {}, unread: {n}", !WEB.get()[0].is_null());
}

#[test]
fn only_the_apps_themselves() {
    assert_eq!(app_of(r"c:\program files\windowsapps\5319275a\whatsapp.root.exe"), Some(0));
    assert_eq!(app_of(r"c:\x\discord.exe"), Some(1));
    assert_eq!((app_of(r"c:\x\notdiscord.exe"), app_of("")), (None, None));
}

#[test]
fn the_name_moves_only_while_something_waits() {
    sample(&[]);
    assert_eq!((width(), hit(left::logo().1 + sc(10))), (0, None));
    sample(&[(0, 3), (1, 100)]);
    let c = cells();
    assert_eq!((c[0].2, c[1].0), (c[1].1, FIRST - 1)); // side by side
    assert_eq!((hit(c[0].1), hit(c[1].2 - 1), hit(c[1].2)), (Some(FIRST), Some(FIRST - 1), None));
    assert!(width() > 0 && c[0].1 >= left::logo().1);
    sample(&[]);
}

/// A setting is read from the row its number says: a row in another place hands its value to a neighbour.
#[test]
fn every_setting_has_its_own_row() {
    for (i, (o, file)) in OPTS.iter().enumerate() { assert_eq!(*o as usize, i, "{file}"); }
}
