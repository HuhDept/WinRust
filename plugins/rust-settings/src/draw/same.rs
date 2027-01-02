//! Whether a refresh would draw the page that is on screen again: the 4 s timer then leaves the window alone.

use super::paint::settled;
use super::values::shown_values_hold;
use super::*;
use winrust_common::{Lang, style::{Style, style, ui_face}};

/// What a whole frame takes from outside the page: colours, style, font, language, whether the sidebar lists the taskbar.
type Look = (Theme, Style, &'static str, Lang, bool);

thread_local! {
    /// Of the last whole frame; None once something may have changed since: `VALUES` are then no longer those it shows.
    static LOOK: std::cell::Cell<Option<Look>> = const { std::cell::Cell::new(None) };
}

fn look(t: Theme) -> Look { (t, style(), ui_face(), lang!(), topbar_installed()) }

/// Keeps the look of a frame that is about to be painted. A scroll frame leaves the sidebar and the header in the old one.
pub(super) fn painting(t: Theme, whole: bool) -> Theme {
    if whole { LOOK.set(Some(look(t))); }
    t
}

pub(super) fn forget_look() { LOOK.set(None); }

/// The style files are read again by themselves: a window that missed the broadcast (one running as administrator) follows too.
fn look_holds() -> bool {
    LOOK.get().is_some_and(|l| l == look(theme()))
}

/// The page on screen, read again as `rows` (None: rows that are built once) and `layout`, looks as it was last painted.
/// Unsure counts as no: a repaint too many costs less than an old value.
pub(crate) fn page_unchanged(rows: Option<&[Row]>, layout: Option<&[display::Mon]>) -> bool {
    if !settled() || !look_holds() {
        return false; // another look, no finished frame, or a message, a prompt, a list or a drag is on it
    }
    let (page, searching) = APP.with_borrow(|a| (a.page, !a.nav_query.is_empty()));
    if searching {
        return false; // the sidebar lists rows of every page
    }
    if page == SECURITY_PAGE && security::is_home() {
        return security::cards_hold() && settled();
    }
    let rows_hold = APP.with_borrow(|a| {
        let Some(old) = a.pages.get(page).map(|p| p.rows.as_slice()) else { return false };
        let new = rows.unwrap_or(old);
        layout.is_none_or(|l| l == a.layout) && old.len() == new.len() && old.iter().zip(new).all(|(o, n)| same_look(o, n))
    });
    // the values last: a COM call in them can run the window procedure, which may drop the frame
    rows_hold && !(page == TOPBAR_PAGE && topbar_opts::is_home()) && shown_values_hold(rows) && settled()
}

/// The two rows are drawn the same, their live values aside. Rows that read something else while painting (pictures,
/// previews, menu entries) never are.
fn same_look(a: &Row, b: &Row) -> bool {
    use std::mem::discriminant as kind;
    match (a, b) {
        (Row::Header(x), Row::Header(y)) => x == y,
        (Row::Info(l, v), Row::Info(m, w)) => (l, v) == (m, w),
        (Row::Progress(l, v), Row::Progress(m, w)) => (l, v) == (m, w),
        (Row::State(l, v, s), Row::State(m, w, t)) => (l, v, kind(s)) == (m, w, kind(t)),
        (Row::Toggle { label: l, key: k, name: n, .. }, Row::Toggle { label: m, key: j, name: o, .. }) => (l, k, n) == (m, j, o),
        (Row::Cycle(l, _, x), Row::Cycle(m, _, y)) | (Row::Switch(l, _, x), Row::Switch(m, _, y)) => l == m && kind(x) == kind(y),
        (Row::Slider(l, d, i), Row::Slider(m, e, j)) => (l, d, i) == (m, e, j),
        (Row::Optional(_, l, on), Row::Optional(_, m, now)) => (l, on) == (m, now),
        (Row::Item(l, v, x), Row::Item(m, w, y)) => (l, v) == (m, w) && same_cmd(x, y),
        (Row::Adapter(x, open), Row::Adapter(y, now)) => {
            (x.up, x.internet, x.wifi, open, &x.name) == (y.up, y.internet, y.wifi, now, &y.name) && x.summary() == y.summary() && x.status() == y.status()
        }
        (Row::Wifi(x, note), Row::Wifi(y, now)) => {
            (&x.ssid, bars(x.quality), x.connected, x.sec, x.profile.is_some(), note) == (&y.ssid, bars(y.quality), y.connected, y.sec, y.profile.is_some(), now)
        }
        (Row::WifiAuto(x), Row::WifiAuto(y)) => {
            (&x.ssid, &x.profile, x.auto_connect) == (&y.ssid, &y.profile, y.auto_connect)
                && match (&x.profile_iface, &y.profile_iface) {
                    (Some(a), Some(b)) => wifi::same_iface(a, b),
                    (None, None) => true,
                    _ => false,
                }
        }
        (Row::Arrange(k), Row::Arrange(j)) => k == j, // its displays are `App::layout`
        (Row::CtxMenuItem(i, s, f, l, c), Row::CtxMenuItem(j, t, g, m, d)) => (i, s, f, l, c) == (j, t, g, m, d),
        (Row::CtxMenuMore, Row::CtxMenuMore) => true,
        (Row::Hint(x, h), Row::Hint(y, i)) => h == i && same_look(x, y),
        (Row::Reveal(k, s, x), Row::Reveal(j, t, y)) => k == j && s == t && same_look(x, y),
        _ => false,
    }
}

/// What `paint_item` takes from the command: its kind and its state.
fn same_cmd(a: &Cmd, b: &Cmd) -> bool {
    match (a, b) {
        (Cmd::Vpn(x), Cmd::Vpn(y)) => x.on == y.on,
        (Cmd::BtDevice(x), Cmd::BtDevice(y)) => x == y,
        (Cmd::DefaultApps(_, x), Cmd::DefaultApps(_, y)) => x == y,
        (Cmd::Uninstall(..), _) => false, // has a picture
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text() -> String { String::new() }
    fn off() -> Option<bool> { Some(false) }

    #[test]
    fn rows_look_the_same_only_when_everything_drawn_is_equal() {
        let info = |v: &str| Row::Info("label".into(), v.into());
        let hint = |h: &str| Row::Hint(Box::new(info("a")), h.into());
        let vpn = |on| Row::Item("vpn".into(), String::new(), Cmd::Vpn(ext::Vpn { name: "vpn".into(), pbk: None, on }));
        assert!(same_look(&info("a"), &info("a")) && !same_look(&info("a"), &info("b")));
        assert!(same_look(&hint("a"), &hint("a")) && !same_look(&hint("a"), &hint("b")));
        assert!(same_look(&vpn(true), &vpn(true)) && !same_look(&vpn(true), &vpn(false)));
        assert!(same_look(&Row::Cycle("a".into(), text, Op::Res), &Row::Cycle("a".into(), text, Op::Res)));
        assert!(!same_look(&Row::Cycle("a".into(), text, Op::Res), &Row::Cycle("a".into(), text, Op::Nop)));
        assert!(!same_look(&Row::Cycle("a".into(), text, Op::Mute), &Row::Switch("a".into(), off, Op::Mute)));
        assert!(!same_look(&Row::Progress("a".into(), 1), &Row::Progress("a".into(), 2)));
    }

    #[test]
    fn rows_that_read_while_painting_are_always_painted_again() {
        for row in [Row::Styles(0), Row::Preview(0), Row::BarPreview(0, 0), Row::PowerOrder, Row::Walls(vec![], 0)] {
            assert!(!same_look(&row, &row));
        }
    }

    #[test]
    fn another_look_is_noticed_without_a_message() {
        let other = Theme { accent: theme().accent ^ 1, ..theme() };
        painting(theme(), true);
        assert!(look_holds());
        painting(other, true);
        assert!(!look_holds());
        painting(theme(), false);
        assert!(!look_holds(), "a scroll leaves the sidebar in the other look");
    }

    #[test]
    fn a_page_without_a_finished_frame_is_painted() {
        stale();
        assert!(!page_unchanged(None, None));
    }
}
