//! The right part: the picked device, class or the whole computer. How it is, what to try, buttons for what fits, facts.
use super::{
    CLASSES, DEVS, Dev, HIDDEN, ctl_h, driver,
    guard::{Guard, PROTECTED, removal},
    icons, rows, selected_class, selected_dev, split, text,
};
use crate::{draw, gui::*, theme};
use std::cell::{Cell, RefCell};
use std::ptr::null;
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus},
};
use winrust_common::style::{self, pal};

/// The control ids of the buttons, from this one on. Which command each has changes with what is picked.
pub(super) const FIRST: usize = 40;
const BUTTONS: usize = 6;
const FACTS: usize = 4;

struct Button {
    cmd: usize,
    on: bool,
    main: bool, // the one to try first
}

struct View {
    glyph: &'static str,
    title: String,
    sub: String,
    dot: u32,
    head: String,
    more: String,
    buttons: Vec<Button>,
    facts: Vec<(&'static str, String)>,
}

/// Where the painted parts and the controls below them go, in the window's coordinates.
struct Places {
    left: i32,
    right: i32,
    title: RECT,
    card: RECT,
    buttons: i32,
    facts: i32,
}

thread_local! {
    static MAIN: Cell<isize> = const { Cell::new(0) };
    static CTLS: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) }; // the buttons, then the values of the facts
    static CMDS: Cell<[usize; BUTTONS]> = const { Cell::new([0; BUTTONS]) };
    static VIEW: RefCell<Option<View>> = const { RefCell::new(None) };
}

pub(super) fn create(h: HWND) {
    MAIN.set(h as isize);
    let mut v: Vec<isize> = (0..BUTTONS).map(|i| ctl(h, "BUTTON", "", WS_TABSTOP, 0, FIRST + i) as isize).collect();
    // read-only fields: the text can be selected, and a screen reader finds it
    v.extend((0..FACTS).map(|i| ctl(h, "EDIT", "", WS_TABSTOP | (ES_READONLY | ES_AUTOHSCROLL) as u32, 0, FIRST + BUTTONS + i) as isize));
    CTLS.set(v);
}

pub(super) fn pressed(h: HWND, id: usize) {
    if let Some(&cmd) = CMDS.get().get(id - FIRST) {
        super::command(h, cmd);
    }
}

/// The colour that tells how a device is; none for one that is not there.
pub(super) fn colour(d: &Dev) -> Option<u32> {
    match (d.absent, d.problem) {
        (true, _) => None,
        (_, 0) => Some(style::GOOD),
        (_, 22) => Some(pal().dim),
        _ => Some(style::WARN),
    }
}

/// The buttons of a device. The first one is what helps with its problem, when a command here does.
fn buttons(class: &str, absent: bool, problem: u32, admin: bool) -> Vec<Button> {
    use text::Advice;
    let advice = text::advice(absent, problem);
    let free = !PROTECTED.contains(&class.to_lowercase().as_str());
    let removable = removal(class, absent) != Guard::Refuse;
    let (update, back) = (Button { cmd: 6, on: admin, main: matches!(advice, Some(Advice::Driver | Advice::Untrusted)) }, Button { cmd: 7, on: admin, main: false });
    let remove = Button { cmd: 8, on: admin && removable, main: absent };
    let rest = [Button { cmd: 10, on: true, main: advice == Some(Advice::Look) }, Button { cmd: 11, on: true, main: false }];
    let mut v = match (absent, problem) {
        (true, _) => vec![remove],
        (_, 22) => vec![Button { cmd: 1, on: admin, main: true }, update, back, remove],
        _ => vec![update, back, Button { cmd: 2, on: admin && free, main: false }, remove],
    };
    v.extend(rest);
    v
}

fn device(d: &Dev) -> View {
    let admin = winrust_common::launch::elevated();
    let more = match text::advice(d.absent, d.problem) {
        Some(a) => text::advice_text(a),
        None if PROTECTED.contains(&d.class.to_lowercase().as_str()) => text::needed(),
        None => "",
    };
    let mut facts = vec![(text::maker(), d.maker.clone()), (text::driver(), driver::line(&d.data)), (text::class(), d.class.clone()), ("ID", d.hwid.clone())];
    facts.retain(|f| !f.1.is_empty());
    View { glyph: icons::glyph(&d.class), title: d.name.clone(), sub: d.group.clone(), dot: colour(d).unwrap_or(pal().dim), head: text::state(d), more: more.into(), buttons: buttons(&d.class, d.absent, d.problem, admin), facts }
}

/// The computer, or one class of its devices.
fn overview(class: Option<String>) -> View {
    let (mut works, mut bad, mut off, mut gone) = (0, 0, 0, 0);
    DEVS.with_borrow(|v| {
        for d in v.iter().filter(|d| class.as_ref().is_none_or(|c| *c == d.group)) {
            *match (d.absent, d.problem) {
                (true, _) => &mut gone,
                (_, 0) => &mut works,
                (_, 22) => &mut off,
                _ => &mut bad,
            } += 1;
        }
    });
    let glyph = class.as_ref().and_then(|c| CLASSES.with_borrow(|v| v.iter().find(|x| x.name == *c).map(|x| x.glyph))).unwrap_or(icons::COMPUTER);
    let mut facts = vec![(text::working(), works.to_string()), (text::problems(), bad.to_string()), (text::disabled(), off.to_string())];
    if HIDDEN.get() {
        facts.push((text::absent(), gone.to_string()));
    }
    let mut buttons = vec![Button { cmd: 3, on: true, main: false }];
    if !winrust_common::launch::elevated() {
        buttons.push(Button { cmd: 5, on: true, main: false });
    }
    View {
        glyph,
        title: class.unwrap_or_else(|| std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows".into())),
        sub: String::new(),
        dot: if bad > 0 { style::WARN } else { style::GOOD },
        head: if bad > 0 { text::some_bad() } else { text::all_well() }.into(),
        more: text::pick().into(),
        buttons,
        facts,
    }
}

fn view() -> View {
    if let Some(d) = selected_dev() {
        let mut v = device(&d);
        if !winrust_common::launch::elevated() {
            v.more = [v.more.as_str(), text::need_admin()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
            v.buttons.push(Button { cmd: 5, on: true, main: false });
            v.buttons.retain(|b| b.cmd != 7 || b.on); // the way to the rights takes the place of a button that cannot work
        }
        return v;
    }
    let empty = CLASSES.with_borrow(|c| c.is_empty());
    let mut v = overview(selected_class());
    if empty {
        // no device has a problem: that is good news, not a search without a find
        (v.head, v.dot) = if text(ctl_h(1)).trim().is_empty() { (text::all_well().into(), style::GOOD) } else { (text::nothing().into(), pal().dim) };
        v.more.clear();
    }
    v
}

fn fonts() -> (draw::Font, draw::Font, draw::Font) {
    let face = theme::ui_face();
    (draw::Font::new(face, 14, 600), draw::Font::new(face, 10, 600), draw::Font::new(face, 9, 400))
}

const PAD: i32 = 14; // inside the card
const LINE: i32 = 30; // a fact
const PUSH: i32 = 40; // a row of buttons

fn places(h: HWND, v: &View) -> Places {
    let (cx, _) = client(h);
    let left = split(cx) + px(24);
    let right = (cx - px(20)).min(left + px(640));
    let (big, bold, small) = fonts();
    let dc = unsafe { GetDC(h) };
    let title = RECT { left: left + px(60), top: px(12), right, bottom: 0 };
    // two lines at most
    let one = draw::height(dc, "X", 0, &big, DT_SINGLELINE);
    let high = draw::height(dc, &v.title, title.right - title.left, &big, DT_WORDBREAK).min(one * 2);
    let title = RECT { bottom: title.top + high, ..title };
    let top = (title.bottom + if v.sub.is_empty() { 0 } else { px(20) }).max(px(12 + 48)) + px(14);
    let wide = right - left - px(PAD * 2 + 18);
    let head = draw::height(dc, &v.head, wide, &bold, DT_WORDBREAK);
    let more = if v.more.is_empty() { 0 } else { px(4) + draw::height(dc, &v.more, wide, &small, DT_WORDBREAK) };
    unsafe { ReleaseDC(h, dc) };
    let card = RECT { left, top, right, bottom: top + head + more + px(PAD * 2) };
    let buttons = card.bottom + px(14);
    let facts = buttons + v.buttons.len().div_ceil(2) as i32 * px(PUSH) + px(10);
    Places { left, right, title, card, buttons, facts }
}

/// The width of the names of the facts.
const NAMES: i32 = 116;

/// Shows what is picked now, or puts it in the window's new size.
pub(super) fn update() {
    let h = MAIN.get() as HWND;
    let ctls = CTLS.with_borrow(|c| c.clone());
    if ctls.is_empty() {
        return;
    }
    let v = view();
    let at = places(h, &v);
    let mut cmds = [0; BUTTONS];
    let half = (at.right - at.left - px(8)) / 2;
    let focus = unsafe { GetFocus() };
    let mut lost = false;
    for (i, &c) in ctls[..BUTTONS].iter().enumerate() {
        let c = c as HWND;
        let b = v.buttons.get(i);
        if let Some(b) = b {
            cmds[i] = b.cmd;
            if text(c) != text::label(b.cmd) {
                set_text(c, text::label(b.cmd));
            }
            set_kind(c, if b.main && b.on { KIND_ACCENT } else { 0 });
            let (col, line) = ((i % 2) as i32, (i / 2) as i32);
            place(c, at.left + col * (half + px(8)), at.buttons + line * px(PUSH), half, px(PUSH - 8));
        }
        lost |= focus == c && b.is_none_or(|b| !b.on);
        unsafe {
            EnableWindow(c, b.is_some_and(|b| b.on) as i32);
            ShowWindow(c, if b.is_some() { SW_SHOWNA } else { SW_HIDE });
            InvalidateRect(c, null(), 0);
        }
    }
    CMDS.set(cmds);
    for (i, &c) in ctls[BUTTONS..].iter().enumerate() {
        let c = c as HWND;
        let fact = v.facts.get(i);
        if let Some((_, value)) = fact {
            if text(c) != *value {
                set_text(c, value);
            }
            place(c, at.left + px(NAMES), at.facts + i as i32 * px(LINE) + px(7), at.right - at.left - px(NAMES), px(20));
        }
        lost |= focus == c && fact.is_none();
        unsafe { ShowWindow(c, if fact.is_some() { SW_SHOWNA } else { SW_HIDE }) };
    }
    VIEW.set(Some(v));
    unsafe {
        if lost {
            SetFocus(ctl_h(0)); // the keyboard must not stay in a control that is gone
        }
        InvalidateRect(h, null(), 0);
    }
}

pub(super) fn paint(h: HWND) {
    draw::paint(h, |dc, all| {
        let p = pal();
        draw::fill(dc, &all, p.bg);
        VIEW.with_borrow(|v| {
            let Some(v) = v else { return };
            let at = places(h, v);
            let (big, bold, small) = fonts();
            let round = |n: i32| if style::style().square() { 0 } else { px(n) };
            let line = split(all.right) + px(11);
            draw::fill(dc, &RECT { left: line, right: line + 1, top: px(12), bottom: all.bottom - px(12) }, p.line);
            let tile = RECT { left: at.left, top: px(12), right: at.left + px(46), bottom: px(12 + 46) };
            draw::round(dc, &tile, round(16), draw::card(), Some(p.line));
            draw::glyph(dc, v.glyph, tile, p.accent, 16);
            draw::text(dc, &v.title, at.title, p.text, &big, DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS);
            draw::text(dc, &v.sub, RECT { top: at.title.bottom + px(2), bottom: at.title.bottom + px(20), ..at.title }, p.dim, &small, DT_SINGLELINE | DT_END_ELLIPSIS);

            draw::round(dc, &at.card, round(16), draw::card(), Some(p.line));
            let x = at.card.left + px(PAD);
            rows::dot(dc, x, at.card.top + px(PAD) + px(8), v.dot);
            let r = RECT { left: x + px(18), top: at.card.top + px(PAD), right: at.card.right - px(PAD), bottom: at.card.bottom };
            draw::text(dc, &v.head, r, p.text, &bold, DT_WORDBREAK);
            let top = r.top + draw::height(dc, &v.head, r.right - r.left, &bold, DT_WORDBREAK) + px(4);
            draw::text(dc, &v.more, RECT { top, ..r }, crate::anim::mix(p.dim, p.text, 0.35), &small, DT_WORDBREAK);

            for (i, (name, _)) in v.facts.iter().enumerate() {
                let top = at.facts + i as i32 * px(LINE);
                draw::text(dc, name, RECT { left: at.left, right: at.left + px(NAMES - 8), top, bottom: top + px(LINE) }, p.dim, &small, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
                if i > 0 {
                    draw::fill(dc, &RECT { left: at.left, right: at.right, top, bottom: top + 1 }, p.line);
                }
            }
        });
    });
}

/// The details as text, to paste into a search or a message.
pub(super) fn copy(h: HWND) {
    let Some(d) = selected_dev() else { return };
    let mut s = format!("{}\r\n{}: {}\r\n", d.name, text::status(), text::state(&d));
    for (name, value) in device(&d).facts {
        s += &format!("{name}: {value}\r\n");
    }
    copy_text(h, &s);
}

#[cfg(test)]
mod tests {
    use super::buttons;

    fn on(class: &str, absent: bool, problem: u32, admin: bool) -> Vec<usize> {
        buttons(class, absent, problem, admin).iter().filter(|b| b.on).map(|b| b.cmd).collect()
    }

    fn main(class: &str, absent: bool, problem: u32) -> Vec<usize> {
        buttons(class, absent, problem, true).iter().filter(|b| b.main).map(|b| b.cmd).collect()
    }

    #[test]
    fn only_what_can_work_is_on() {
        assert_eq!(on("Bluetooth", false, 0, true), [6, 7, 2, 8, 10, 11]);
        assert_eq!(on("Keyboard", false, 0, true), [6, 7, 10, 11]); // no way to undo it without a keyboard
        assert_eq!(on("Bluetooth", false, 22, true), [1, 6, 7, 8, 10, 11]);
        assert_eq!(on("Keyboard", true, 0, true), [8, 10, 11]);
        assert_eq!(on("Bluetooth", false, 0, false), [10, 11]);
    }

    #[test]
    fn the_button_that_helps_stands_out() {
        assert!(main("Net", false, 0).is_empty());
        assert_eq!(main("Net", false, 22), [1]);
        assert_eq!(main("Net", false, 28), [6]);
        assert_eq!(main("Net", true, 0), [8]);
    }
}
