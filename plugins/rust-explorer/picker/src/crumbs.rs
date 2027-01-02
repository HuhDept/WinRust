//! The parts of the path in the address field: a window for the mouse over the text field that keyboard and screen readers use.
use super::*;
use look::put;
use std::path::Component;
use windows_sys::core::w;
use winrust_common::{backbuf::BackBuffer, paint::crumb_hover_color, style::mix};

#[derive(Default)]
pub(crate) struct Crumbs {
    parts: RefCell<Vec<(String, PathBuf)>>,
    drawn: RefCell<Vec<(usize, i32, i32)>>, // those on screen: which, left and right edge
    hot: Cell<Option<usize>>,
    press: Cell<Option<usize>>,
}

/// What each part of `path` is called and where it leads.
fn parts(path: &Path) -> Vec<(String, PathBuf)> {
    if path == Path::new(THIS_PC) { return vec![(strings::this_pc().into(), path.into())]; }
    let mut at = PathBuf::new();
    path.components().filter_map(|c| {
        at.push(c);
        let name = c.as_os_str().to_string_lossy();
        match c {
            Component::RootDir => None, // the drive's own part leads there
            Component::Prefix(_) => {
                at.push(r"\");
                let name = name.strip_prefix(r"\\?\UNC\").map(|n| format!(r"\\{n}")).unwrap_or_else(|| name.trim_start_matches(r"\\?\").into());
                Some((name, at.clone()))
            }
            _ => Some((name.into(), at.clone())),
        }
    }).collect()
}

/// The first part shown in `room` pixels: those before it make way for "…" (`dots` wide). The last one always stays.
fn fit(widths: &[i32], chevron: i32, dots: i32, room: i32) -> usize {
    let need = |first: usize| widths[first..].iter().map(|w| w+chevron).sum::<i32>()-chevron+if first > 0 { dots+chevron } else { 0 };
    (0..widths.len()).find(|&i| need(i) <= room).unwrap_or(widths.len().saturating_sub(1))
}

/// Makes the window (id CRUMBS, a child of `h`, no WS_TABSTOP).
pub(crate) unsafe fn create(h: HWND, _v: &View) -> HWND {
    let (class, instance) = (w!("WinRust.PickerCrumbs"), GetModuleHandleW(null()));
    let wc = WNDCLASSW { style: CS_HREDRAW, lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class, hCursor: LoadCursorW(null_mut(), IDC_ARROW), ..Default::default() };
    RegisterClassW(&wc); // it stays from the last time
    CreateWindowExW(0, class, super::w(strings::address()).as_ptr(), WS_CHILD|WS_VISIBLE|WS_CLIPSIBLINGS, 0, 0, 1, 1, h, CRUMBS as usize as _, instance, null())
}

pub(crate) unsafe fn restyle(v: &View) { InvalidateRect(v.control(CRUMBS), null(), 0); }

pub(crate) unsafe fn set(v: &View, path: &Path) {
    v.crumbs.parts.replace(parts(path));
    v.crumbs.hot.set(None);
    restyle(v);
}

/// Off while the text field has the focus.
pub(crate) unsafe fn show(v: &View, on: bool) {
    v.crumbs.hot.set(None);
    ShowWindow(v.control(CRUMBS), if on { SW_SHOWNA } else { SW_HIDE });
}

/// Where part `i` leads.
pub(crate) fn path(v: &View, i: usize) -> Option<PathBuf> { v.crumbs.parts.borrow().get(i).map(|p| p.1.clone()) }

/// The part at `x`, if it leads somewhere else: not the last one.
fn hit(v: &View, x: i32) -> Option<usize> {
    let last = v.crumbs.parts.borrow().len().saturating_sub(1);
    v.crumbs.drawn.borrow().iter().find(|&&(i, left, right)| i < last && (left..right).contains(&x)).map(|p| p.0)
}

unsafe fn paint(h: HWND, v: &View) {
    let mut ps = PAINTSTRUCT::default();
    let wdc = BeginPaint(h, &mut ps);
    let (l, mut r) = (v.look(), RECT::default());
    GetClientRect(h, &mut r);
    thread_local!(static FRAME: BackBuffer = const { BackBuffer::new() });
    let dc = FRAME.with(|f| f.get(wdc, r.right, r.bottom));
    if !dc.is_null() {
        let (c, px, all) = (l.c, |x: i32| l.px(x), v.crumbs.parts.borrow());
        let mut drawn = v.crumbs.drawn.borrow_mut();
        drawn.clear();
        FillRect(dc, &r, l.pill);
        let wide = |s: &str| l.width(l.small, s)+px(16);
        let widths: Vec<i32> = all.iter().map(|p| wide(&p.0)).collect();
        let (mut x, end, chevron, dots) = (px(2), r.right-px(3), px(18), wide("…"));
        let first = fit(&widths, chevron, dots, end-x);
        for i in first.saturating_sub(1)..all.len() {
            let (name, wide) = if i < first { ("…", dots) } else { (all[i].0.as_str(), widths[i]) };
            let part = RECT { left: x, top: px(2), right: (x+wide).min(end), bottom: r.bottom-px(2) };
            let (hot, last) = (v.crumbs.hot.get() == Some(i), i+1 == all.len());
            if hot { fill(dc, part, if c.contrast { c.hover } else { crumb_hover_color(c.pill, c.light, c.accent, c.text) }, px(8)); }
            let ink = if hot && c.contrast { c.on_accent } else if hot || last { c.text } else { mix(c.dim, c.text, 0.35) };
            put(dc, l.small, name, part, ink, DT_CENTER);
            drawn.push((i, part.left, part.right));
            x = part.right+chevron;
            if !last { put(dc, l.chevron, "\u{E76C}", RECT { left: part.right, right: x, ..part }, if c.contrast { c.text } else { mix(c.dim, c.pill, 0.3) }, DT_CENTER); }
        }
        FRAME.with(|f| f.show(wdc, &r));
    }
    EndPaint(h, &ps);
}

unsafe fn hover(v: &View, h: HWND, to: Option<usize>) {
    if v.crumbs.hot.replace(to) == to { return; }
    InvalidateRect(h, null(), 0);
    if to.is_some() { controls::watch_leave(h); }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    let Some(v) = view(GetParent(h)) else { return DefWindowProcW(h, m, wp, lp) };
    let x = lp as i16 as i32;
    match m {
        WM_PAINT => paint(h, v),
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE => hover(v, h, hit(v, x)),
        WM_MOUSELEAVE => hover(v, h, None),
        WM_LBUTTONDOWN => {
            v.crumbs.press.set(hit(v, x));
            if v.crumbs.press.get().is_none() { // the field below takes over, and this window goes
                let field = v.control(LOCATION);
                SetFocus(field);
                SendMessageW(field, EM_SETSEL, 0, -1);
            }
        }
        WM_LBUTTONUP => if let Some(i) = v.crumbs.press.take().filter(|&i| hit(v, x) == Some(i)) { v.act(CRUMBS, OPENED, i as isize); },
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_leads_to_its_folder() {
        let of = |p: &str| parts(Path::new(p)).into_iter().map(|(n, p)| (n, p.to_string_lossy().into_owned())).collect::<Vec<_>>();
        let is = |a: &[(&str, &str)]| a.iter().map(|&(n, p)| (n.to_owned(), p.to_owned())).collect::<Vec<_>>();
        assert_eq!(of(r"C:\Users\me"), is(&[("C:", r"C:\"), ("Users", r"C:\Users"), ("me", r"C:\Users\me")]));
        assert_eq!(of(r"C:\"), is(&[("C:", r"C:\")]));
        assert_eq!(of(r"\\nas\films\old"), is(&[(r"\\nas\films", r"\\nas\films\"), ("old", r"\\nas\films\old")]));
        assert_eq!(of(r"\\?\C:\x"), is(&[("C:", r"\\?\C:\"), ("x", r"\\?\C:\x")]));
        assert_eq!(of(r"\\?\UNC\nas\films\x"), is(&[(r"\\nas\films", r"\\?\UNC\nas\films\"), ("x", r"\\?\UNC\nas\films\x")]));
        assert_eq!(of(THIS_PC), is(&[(strings::this_pc(), THIS_PC)]));
        assert!(of("").is_empty());
    }

    #[test]
    fn the_first_parts_make_way() {
        assert_eq!(fit(&[10, 20, 30], 5, 8, 70), 0, "all of it: 10+5+20+5+30");
        assert_eq!(fit(&[10, 20, 30], 5, 8, 69), 1, "8+5+20+5+30");
        assert_eq!(fit(&[10, 20, 30], 5, 8, 67), 2);
        assert_eq!(fit(&[10, 20, 30], 5, 8, 1), 2, "the open folder stays");
        assert_eq!(fit(&[], 5, 8, 100), 0);
    }
}
