//! Acha a barra, a bandeja, janelas em tela cheia e o espaco livre entre os icones.
use std::{cell::RefCell, time::{Duration, Instant}};
use windows::{Win32::{Foundation::*, Graphics::Gdi::*, System::Threading::*, UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*}}, core::*};

/// Barra em uso. usable = visivel, ao menos em parte na tela e sem programa em tela cheia no monitor dela.
/// whole = also all of it on the screen, not sliding out or in.
/// exact = `tray` and `icons_end` came directly from `topbar`'s window properties (no Shell_TrayWnd guess or BitBlt).
#[derive(Clone, Copy)]
pub struct Bar { pub index: usize, pub hwnd: HWND, pub rect: RECT, pub mon: RECT, pub tray: i32, pub icons_end: Option<i32>, pub exact: bool, pub scale: f64, pub top: bool, pub usable: bool, pub whole: bool }

const PROP_TRAY_X: PCWSTR = w!("WinRust.BarTrayX");
const PROP_ICONS_END: PCWSTR = w!("WinRust.BarIconsEnd");

/// Registered message posted by `topbar` when a bar's published tray/icon bounds change.
pub fn layout_msg() -> u32 {
    static MSG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let m = MSG.load(std::sync::atomic::Ordering::Relaxed);
    if m != 0 { return m }
    let m = unsafe { RegisterWindowMessageW(w!("WinRust.BarLayout")) };
    if m != 0 { MSG.store(m, std::sync::atomic::Ordering::Relaxed); }
    m
}

fn prop_x(hwnd: HWND, name: PCWSTR, left: i32) -> Option<i32> {
    let raw = unsafe { GetPropW(hwnd, name) }.0 as isize;
    (raw > 0).then(|| left + raw as i32 - 1)
}

/// Finds the `Shell_TrayWnd` owned by the same process as `bar` so a hidden Explorer taskbar cannot hijack the anchor.
fn find_shell_for(bar: HWND) -> Option<HWND> {
    let mut target = 0u32;
    unsafe { GetWindowThreadProcessId(bar, Some(&mut target)); }
    if target == 0 { return None }
    let mut last = None;
    while let Ok(h) = unsafe { FindWindowExW(None, last, w!("Shell_TrayWnd"), None) } {
        if h.is_invalid() { break }
        let mut p = 0u32;
        unsafe { GetWindowThreadProcessId(h, Some(&mut p)); }
        if p == target { return Some(h) }
        last = Some(h);
    }
    None
}

fn find(class: PCWSTR) -> Option<HWND> { unsafe { FindWindowW(class, None).ok() } }
fn rect(h: HWND) -> Option<RECT> { let mut r = RECT::default(); unsafe { GetWindowRect(h, &mut r).ok()? }; Some(r) }

/// Falso quando a barra na tela e a do Windows.
pub fn winrust() -> bool { find(w!("topbar")).is_some() }

/// True when the bar is the Oxid dock: a short, floating bar that does not span the monitor.
pub fn oxid(bar: &Bar) -> bool {
    winrust() && (bar.rect.right - bar.rect.left) < (bar.mon.right - bar.mon.left) * 9 / 10
}

/// Barras dos outros monitores, da esquerda para a direita.
pub fn others() -> Vec<HWND> {
    let class = if winrust() { w!("topbar_second") } else { w!("Shell_SecondaryTrayWnd") };
    let (mut all, mut last) = (vec![], None);
    while let Ok(h) = unsafe { FindWindowExW(None, last, class, None) } {
        if h.is_invalid() { break }
        if let Some(r) = rect(h) { all.push((r.left, r.top, h)) }
        last = Some(h);
    }
    all.sort_by_key(|b| (b.0, b.1));
    all.into_iter().map(|b| b.2).collect()
}

fn area(m: HMONITOR) -> Option<RECT> {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(m, &mut mi) }.as_bool().then_some(mi.rcMonitor)
}

fn monitor(h: HWND) -> (HMONITOR, RECT) {
    let m = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
    (m, area(m).unwrap_or_default())
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Reach { On, Edge, Away }

/// Where the bar `r` is, seen from the monitor `m`: at least partly on it, just past its upper or lower edge, or elsewhere.
fn reach(r: RECT, m: RECT) -> Reach {
    let x = (r.left + r.right) / 2;
    if x < m.left || x >= m.right || r.top > m.bottom + 2 || r.bottom < m.top - 2 { Reach::Away }
    else if r.top < m.bottom && r.bottom > m.top { Reach::On } else { Reach::Edge }
}

/// The monitor a bar belongs to. One that slides out goes over the monitor above or below, and Windows then names that one.
fn home(h: HWND, r: RECT) -> (HMONITOR, RECT) {
    thread_local!(static HOMES: RefCell<Vec<(HWND, HMONITOR, Option<Instant>)>> = const { RefCell::new(vec![]) }); // bar, monitor, past its edge since
    HOMES.with_borrow_mut(|all| {
        let seen = unsafe { IsWindowVisible(h) }.as_bool();
        if let Some(i) = all.iter().position(|b| b.0 == h) {
            let (_, mon, past) = &mut all[i];
            if let Some(m) = area(*mon) {
                // a slide is past the edge for a moment only: a bar that stays there has moved to the other monitor
                let keep = match reach(r, m) {
                    _ if !seen => { *past = None; true }
                    Reach::On => { *past = None; true }
                    Reach::Edge => past.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(1),
                    Reach::Away => false,
                };
                if keep { return (*mon, m) }
            }
            all.remove(i);
        }
        let now = monitor(h);
        if seen { all.push((h, now.0, None)) }
        now
    })
}

/// 0 = barra principal; 1, 2... = as dos outros monitores.
pub fn get(index: usize) -> Option<Bar> {
    let topbar = find(w!("topbar"));
    let shell = find(w!("Shell_TrayWnd"));
    let hwnd = if index > 0 { *others().get(index - 1)? } else { topbar.or(shell)? };
    let r = rect(hwnd)?;
    let scale = unsafe { GetDpiForWindow(hwnd) }.max(96) as f64 / 96.0;
    let (mut tray, mut icons_end, mut exact) = (r.right - (330.0 * scale) as i32, None, false);
    if let Some(t) = prop_x(hwnd, PROP_TRAY_X, r.left) {
        tray = t;
        icons_end = prop_x(hwnd, PROP_ICONS_END, r.left);
        exact = true;
    } else if index == 0 {
        let host = if topbar.is_some() { find_shell_for(hwnd).or(shell) } else { shell };
        if let Some(t) = host.and_then(|s| unsafe { FindWindowExW(Some(s), None, w!("TrayNotifyWnd"), None).ok() }).and_then(rect)
            && t.left > r.left && t.left < r.right { tray = t.left }
    }
    let (mon, m) = home(hwnd, r);
    let usable = unsafe { IsWindowVisible(hwnd).as_bool() } && on_screen(r, m, scale) && r.right - r.left > r.bottom - r.top && !fullscreen(mon, m);
    Some(Bar { index, hwnd, rect: r, mon: m, tray, icons_end, exact, scale, top: r.top + r.bottom < m.top + m.bottom, usable, whole: usable && r.top >= m.top - 2 && r.bottom <= m.bottom + 2 })
}

/// Some of the bar `r` can be seen on the monitor `m`: a sliding one, not the thin line that Windows' hidden bar leaves.
fn on_screen(r: RECT, m: RECT, scale: f64) -> bool { r.bottom.min(m.bottom) - r.top.max(m.top) > (4.0 * scale) as i32 }

fn fullscreen(mon: HMONITOR, m: RECT) -> bool {
    unsafe {
        let f = GetForegroundWindow();
        if f.is_invalid() || monitor(f).0 != mon { return false }
        let Some(r) = rect(f) else { return false };
        if r.left > m.left || r.top > m.top || r.right < m.right || r.bottom < m.bottom { return false }
        let mut c = [0u16; 128];
        let n = GetClassNameW(f, &mut c) as usize;
        let shell = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "topbar", "topbar_second"].contains(&String::from_utf16_lossy(&c[..n]).as_str());
        !shell && fullscreen_style(WINDOW_STYLE(GetWindowLongW(f, GWL_STYLE) as u32))
    }
}

/// With auto-hide, a maximized app can fill the monitor. Fullscreen video can
/// stay maximized too, but drops both the caption and the sizing border.
fn fullscreen_style(style: WINDOW_STYLE) -> bool {
    !style.contains(WS_CAPTION) && !style.contains(WS_MAXIMIZE | WS_THICKFRAME)
}

/// So sobe a janela quando a barra passou para a frente dela, para nao cobrir menus.
pub fn keep_above(h: HWND, bar: HWND) {
    unsafe {
        let mut w = GetWindow(h, GW_HWNDPREV);
        while let Ok(x) = w {
            if x.is_invalid() { return }
            if x == bar { let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); return }
            w = GetWindow(x, GW_HWNDPREV);
        }
    }
}

/// Traz para a frente a janela de um programa aberto.
pub fn focus(process: &str) {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let (pids, found) = &mut *(l.0 as *mut (Vec<u32>, Option<HWND>));
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if !pids.contains(&pid) || !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) { return true.into() }
            *found = Some(h);
            false.into()
        }
    }
    let mut data = (crate::volume::pids(process), None);
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut data as *mut _ as isize));
        if let Some(h) = data.1 {
            if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); }
            let _ = SetForegroundWindow(h);
        }
    }
}

/// Colunas ocupadas da barra; as do proprio widget (de skip.0 a skip.1, em pixels da tela) contam como livres.
/// So a faixa da barra e lida, e nada e guardado.
fn columns(r: RECT, skip: (i32, i32)) -> Option<Vec<bool>> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let mut out = None;
        if let Ok(bmp) = CreateDIBSection(Some(mem), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(mem, bmp.into());
            if BitBlt(mem, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY).is_ok() {
                let _ = GdiFlush();
                out = Some(used(std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize), w as usize, h as usize, skip.0 - r.left, skip.1 - r.left));
            }
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
        }
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        out
    }
}

/// O fundo de cada linha e o tom do meio dela: so conta a coluna com varios pixels longe dele.
fn used(px: &[u8], w: usize, h: usize, skip_l: i32, skip_r: i32) -> Vec<bool> {
    let inset = h / 6;
    let tone = |x: usize, y: usize| { let i = (y * w + x) * 4; ((px[i] as i32 * 29 + px[i + 1] as i32 * 150 + px[i + 2] as i32 * 77) >> 8) as usize };
    let mut back = vec![0i32; h];
    for y in inset..h - inset {
        let mut count = [0usize; 256];
        for x in 0..w { count[tone(x, y)] += 1 }
        let (mut sum, mut b) = (count[0], 0);
        while sum <= w / 2 { b += 1; sum += count[b] }
        back[y] = b as i32;
    }
    let mut used: Vec<bool> = (0..w).map(|x| {
        if (x as i32) >= skip_l && (x as i32) < skip_r { return false }
        let (mut min, mut max, mut far) = (255, 0, 0);
        for y in inset..h - inset {
            let v = tone(x, y) as i32;
            (min, max) = (min.min(v), max.max(v));
            if (v - back[y]).abs() > 30 { far += 1 }
        }
        max - min > 30 && far > h / 12
    }).collect();
    // poucas colunas e nada por perto: risco solto do fundo
    let mut x = 0;
    while x < w {
        if used[x] {
            let (mut last, mut n, mut i) = (x, 0, x);
            while i < w && i - last <= 10 { if used[i] { last = i; n += 1 } i += 1 }
            if n < h / 8 { used[x..=last].fill(false) }
            x = last;
        }
        x += 1;
    }
    used
}

/// Onde comeca o grupo da direita (relogio e bandeja) e onde terminam os icones a esquerda de anchor(grupo).
pub fn scan(bar: &Bar, skip: (i32, i32), anchor: impl Fn(i32) -> i32) -> Option<(i32, i32)> {
    let r = bar.rect;
    let mut used = columns(r, skip)?;
    // Rusty lyrics stands right beside the widget and makes room when it grows: its text is no icon to shrink for
    let mut text = None; // one on each bar
    while let Ok(h) = unsafe { FindWindowExW(None, text, w!("rusty-lyrics"), w!("Rusty lyrics")) } {
        text = Some(h);
        if let Some(l) = rect(h).filter(|l| unsafe { IsWindowVisible(h) }.as_bool() && l.top < r.bottom && l.bottom > r.top) {
            for x in l.left.max(r.left)..l.right.min(r.right) { used[(x - r.left) as usize] = false }
        }
    }
    let mut group = bar.tray;
    if bar.index > 0 {
        // as outras barras nao publicam a bandeja: vai da direita ate o primeiro vao grande
        let (mut gap, limit) = (0, (40.0 * bar.scale) as i32);
        group = r.right;
        for x in (0..used.len()).rev() {
            if gap > limit { break }
            if used[x] { group = r.left + x as i32; gap = 0 } else { gap += 1 }
        }
        if group < r.right { group -= (6.0 * bar.scale) as i32 }
    }
    let from = anchor(group).min(if skip.0 < skip.1 { skip.0 } else { i32::MAX }) - r.left - 1;
    let end = (0..=from.min(used.len() as i32 - 1)).rev().find(|x| used[*x as usize]).map_or(r.left, |x| r.left + x + 1);
    Some((group, end))
}

/// true quando este e o unico widget aberto. Espera um anterior terminar de sair ("off" e logo "on").
pub fn single(name: PCWSTR) -> bool {
    unsafe {
        let Ok(m) = CreateMutexW(None, true, name) else { return false };
        GetLastError() != ERROR_ALREADY_EXISTS || matches!(WaitForSingleObject(m, 5000), WAIT_OBJECT_0 | WAIT_ABANDONED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    mod fullscreen;

    #[test]
    fn a_sliding_bar_is_on_screen_until_only_its_edge_is_left() {
        let (m, bar) = (RECT { left: 0, top: 0, right: 1920, bottom: 1080 }, |top| RECT { left: 0, top, right: 1920, bottom: top + 48 });
        for top in [0, -30, 1032, 1060] { assert!(on_screen(bar(top), m, 1.0), "{top}") }
        for top in [-46, -48, 1078, 1080] { assert!(!on_screen(bar(top), m, 1.0), "{top}") }
    }

    #[test]
    fn a_bar_that_slides_over_the_next_monitor_still_reaches_its_own() {
        let (upper, lower) = (RECT { left: 0, top: 0, right: 1920, bottom: 1080 }, RECT { left: -300, top: 1080, right: 2260, bottom: 2520 });
        let bar = |top| RECT { left: 0, top, right: 1920, bottom: top + 48 };
        for top in [1032, 1050, 1070] { assert_eq!(reach(bar(top), upper), Reach::On, "{top}") }
        assert_eq!(reach(bar(1080), upper), Reach::Edge); // slid out, or at the top of the lower one
        assert_eq!(reach(bar(1032), lower), Reach::Edge);
        assert_eq!(reach(bar(2472), upper), Reach::Away);
        assert_eq!(reach(RECT { left: 1920, right: 3840, ..bar(1032) }, upper), Reach::Away); // beside it
    }

    #[test]
    fn finds_icons_and_ignores_gradient() {
        let (w, h) = (300usize, 36usize);
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h { for x in 0..w { for c in 0..3 { px[(y * w + x) * 4 + c] = (y * 3) as u8 } } }
        assert!(used(&px, w, h, 0, 0).iter().all(|u| !u));
        for y in 10..26 { for x in 100..120 { for c in 0..3 { px[(y * w + x) * 4 + c] = 255 } } }
        let u = used(&px, w, h, 0, 0);
        assert!(u[100] && u[119] && !u[99] && !u[120]);
        assert!(used(&px, w, h, 90, 130).iter().all(|u| !u));
    }

    #[test]
    fn reads_published_bar_layout_properties() {
        unsafe {
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WINDOW_STYLE(0), 0, 0, 10, 10, Some(HWND_MESSAGE), None, None, None).unwrap();
            assert_eq!(prop_x(h, PROP_TRAY_X, 100), None);
            let _ = SetPropW(h, PROP_TRAY_X, Some(HANDLE((1520 + 1) as _)));
            let _ = SetPropW(h, PROP_ICONS_END, Some(HANDLE((980 + 1) as _)));
            assert_eq!(prop_x(h, PROP_TRAY_X, 100), Some(1620));
            assert_eq!(prop_x(h, PROP_ICONS_END, -1920), Some(-940));
            let _ = RemovePropW(h, PROP_TRAY_X);
            let _ = RemovePropW(h, PROP_ICONS_END);
            let _ = DestroyWindow(h);
        }
    }
}
