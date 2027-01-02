//! The bar can receive more clicks before an app has a matching window.
//! Reserve only ordinary app launches, never explicit new instances.
use super::*;
use std::cell::RefCell;
use std::time::{Duration, Instant};

const RETRY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Shared,
    Monitor(isize),
}

struct Pending {
    link: Vec<u16>,
    scope: Scope,
    until: Instant,
}

thread_local! {
    static PENDING: RefCell<Vec<Pending>> = const { RefCell::new(Vec::new()) };
}

fn reserve(pending: &mut Vec<Pending>, link: &[u16], scope: Scope, now: Instant) -> bool {
    pending.retain(|p| now < p.until);
    if pending.iter().any(|p| p.scope == scope && p.link == link) {
        return false;
    }
    pending.push(Pending { link: link.to_vec(), scope, until: now + RETRY });
    true
}

pub(crate) fn eligible(pin: &Pin) -> bool {
    !pin.file_manager && pin.lnk.first().is_some_and(|&c| c != 0)
        && (pin.target.ends_with(".exe") || pin.aumid.contains('!'))
        && !pin.target.rsplit('\\').next().is_some_and(|s| s == "explorer.exe")
        && pinmatch::pin_document(&pin.target, &pin.args).is_none()
}

// An idle pin on a secondary bar can borrow the primary button. Use the bar
// that received the click, not the button's monitor. Unknown geometry fails open.
unsafe fn scope(bar: Option<HWND>) -> Option<Scope> {
    if opt(Opt::OwnMonitor) == 0 || !second::enabled() {
        return Some(Scope::Shared);
    }
    let id = mon_id(match bar {
        Some(hwnd) => second::monitor_of(hwnd)?,
        None => crate::barmon::hmon(),
    });
    (id != 0).then_some(Scope::Monitor(id))
}

pub(crate) unsafe fn request(link: &[u16], guard: bool, bar: Option<HWND>) {
    if guard && let Some(key) = scope(bar)
        && !PENDING.with_borrow_mut(|p| reserve(p, link, key, Instant::now()))
    {
        return;
    }
    // open can re-enter the UI thread. No borrow may survive this point.
    open(link);
}

pub(crate) unsafe fn by_index(index: Option<usize>, bar: Option<HWND>) {
    if let Some(i) = index
        && let Some((link, guard)) = PINS.with_borrow(|pins| pins.get(i).map(|p| (p.lnk.clone(), eligible(p))))
    {
        request(&link, guard, bar);
    }
}

fn reconcile(pending: &mut Vec<Pending>, now: Instant, matched: impl Fn(&[u16], Scope) -> bool) {
    pending.retain(|p| now < p.until && !matched(&p.link, p.scope));
}

pub(crate) fn refreshed(buttons: &[Btn], primary: Option<isize>, anchors: &[(DragButton, DragButton)]) {
    PENDING.with_borrow_mut(|pending| {
        if pending.is_empty() { return; }
        PINS.with_borrow(|pins| reconcile(pending, Instant::now(), |link, scope| {
            buttons.iter().any(|b| {
                if b.wins.is_empty() { return false; }
                let actual = primary.map_or(Scope::Shared, |main| Scope::Monitor(if b.mon == 0 { main } else { b.mon }));
                if actual != scope { return false; }
                if let Some(i) = b.pin {
                    return pins.get(i).is_some_and(|p| p.lnk == link);
                }
                // Uncombined extra windows carry their pin in the drag anchors.
                anchors.iter().any(|(key, pin)| matches!((key, pin),
                    (DragButton::Window(w), DragButton::Pin(l)) if *w == b.wins[0] as isize && l == link))
            })
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use Scope::{Monitor, Shared};

    #[test]
    fn burst_does_not_extend_the_first_deadline() {
        let mut pending = Vec::new();
        let start = Instant::now();
        let mut sent = Vec::new();
        for ms in [0, 10, 30, 50, 100, 300, 500, 800, 1700, 1999, 2000, 2001, 4000] {
            if reserve(&mut pending, &[1], Shared, start + Duration::from_millis(ms)) {
                sent.push(ms);
            }
        }
        assert_eq!(sent, [0, 2000, 4000]);
        reconcile(&mut pending, start + Duration::from_secs(6), |_, _| false);
        assert!(pending.is_empty());
    }

    #[test]
    fn matching_releases_only_that_shortcut_and_scope() {
        let now = Instant::now();
        let mut p = Vec::new();
        for scope in [Monitor(1), Monitor(2)] {
            for link in [[65, 0], [97, 0]] {
                assert!(reserve(&mut p, &link, scope, now));
            }
        }
        reconcile(&mut p, now, |link, scope| link == [65, 0] && scope == Monitor(1));
        assert!(reserve(&mut p, &[65, 0], Monitor(1), now));
        assert!(!reserve(&mut p, &[65, 0], Monitor(2), now));
        assert!(!reserve(&mut p, &[97, 0], Monitor(1), now));
    }

    fn app() -> Pin {
        Pin { lnk: vec![65, 0], target: r"c:\apps\editor.exe".into(), args: String::new(),
            aumid: String::new(), icon: std::ptr::null_mut(), file_manager: false }
    }

    #[test]
    fn ordinary_app_profiles_are_guarded_but_document_and_manager_pins_bypass() {
        assert!(eligible(&app()));
        assert!(eligible(&Pin { args: "--profile-directory=Default".into(), ..app() }));
        assert!(eligible(&Pin { target: String::new(), aumid: "family!app".into(), ..app() }));
        assert!(!eligible(&Pin { file_manager: true, ..app() }));
        assert!(!eligible(&Pin { target: r"c:\windows\explorer.exe".into(), ..app() }));
        assert!(!eligible(&Pin { target: "report.xlsx".into(), ..app() }));
        assert!(!eligible(&Pin { args: r#""D:\my files\report.xlsx""#.into(), ..app() }));
        assert!(!eligible(&Pin { target: "https://example.org".into(), ..app() }));
    }

    #[test]
    fn snapshot_handles_reordering_and_uncombined_windows_on_another_bar() {
        let now = Instant::now();
        let mut pending = Vec::new();
        for scope in [Monitor(1), Monitor(2)] {
            assert!(reserve(&mut pending, &[65, 0], scope, now));
        }
        PENDING.set(pending);
        PINS.set(vec![Pin { lnk: vec![66, 0], ..app() }, app()]);
        let mut btn = Btn { pin: Some(0), wins: vec![1 as HWND], icon: std::ptr::null_mut(), mon: 0, title: String::new() };
        refreshed(std::slice::from_ref(&btn), Some(1), &[]);
        assert_eq!(PENDING.with_borrow(Vec::len), 2);
        btn.pin = None;
        btn.mon = 2;
        refreshed(std::slice::from_ref(&btn), Some(1), &[(DragButton::Window(1), DragButton::Pin(vec![65, 0]))]);
        PENDING.with_borrow(|p| assert!(p.len() == 1 && p[0].scope == Monitor(1)));
        btn.pin = Some(1);
        btn.mon = 0;
        refreshed(&[btn], Some(1), &[]);
        assert!(PENDING.with_borrow(Vec::is_empty));
        PINS.set(Vec::new());
    }
}
