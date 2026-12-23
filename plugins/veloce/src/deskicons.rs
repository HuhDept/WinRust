//! Desktop icons under veloce's bar. Explorer's desktop leaves its icons where they were when the work area shrinks,
//! so the first row (the Recycle Bin) sat under the bar. When veloce takes the top of the screen it moves those icons
//! down through the desktop's own view (`IFolderView`), as a drag would; nothing else on the desktop moves, and they
//! stay there when veloce quits. WinRust's desktop lays its icons out from the work area itself.
//!
//! What moves where is pure and tested (`plan`); the shell side is `sys`.

/// New places for icons under the bar: `items` are the icons' top-left corners, `cell` the desktop's grid spacing,
/// icons from `top` to `bottom` are free of the bar and the dock, `left..right` is the bar's monitor (all in the
/// desktop's coordinates). A column with an icon above `top` moves down as a whole by what that icon needs; an icon
/// pushed past `bottom` goes to the first free cell of the columns to its right. Returns (index, new place).
pub fn plan(items: &[(i32, i32)], cell: (i32, i32), (left, top, right, bottom): (i32, i32, i32, i32)) -> Vec<(usize, (i32, i32))> {
    let (cw, ch) = (cell.0.max(1), cell.1.max(1));
    let on_monitor = |&(x, _): &(i32, i32)| x >= left && x < right;
    let mut placed: Vec<(i32, i32)> = items.to_vec();
    let mut moved: Vec<usize> = Vec::new();
    // Columns of the monitor's icons, by x (icons within half a cell are one column).
    let mut columns: Vec<i32> = Vec::new();
    for p in items.iter().filter(|p| on_monitor(p)) {
        if !columns.iter().any(|c| (c - p.0).abs() < cw / 2) {
            columns.push(p.0);
        }
    }
    for col in columns {
        let in_col: Vec<usize> = (0..items.len()).filter(|&i| on_monitor(&items[i]) && (items[i].0 - col).abs() < cw / 2).collect();
        let Some(highest) = in_col.iter().map(|&i| items[i].1).min() else { continue };
        if highest >= top {
            continue;
        }
        let d = top - highest;
        for &i in &in_col {
            placed[i].1 += d;
            moved.push(i);
        }
    }
    // Pushed past the bottom: the first free cell, columns to the right first, then from the monitor's left.
    let free = |placed: &[(i32, i32)], x: i32, y: i32, me: usize| {
        !placed.iter().enumerate().any(|(j, p)| j != me && (p.0 - x).abs() < cw / 2 && (p.1 - y).abs() < ch / 2)
    };
    for &i in &moved {
        if placed[i].1 + ch <= bottom {
            continue;
        }
        let start = placed[i].0;
        let xs = (0..).map(|k| start + k * cw).take_while(|x| x + cw <= right).chain((0..).map(|k| left + k * cw).take_while(|x| *x < start));
        let mut spot = None;
        'search: for x in xs {
            let mut y = top;
            while y + ch <= bottom {
                if free(&placed, x, y, i) {
                    spot = Some((x, y));
                    break 'search;
                }
                y += ch;
            }
        }
        if let Some(s) = spot {
            placed[i] = s;
        }
    }
    moved.into_iter().map(|i| (i, placed[i])).collect()
}

#[cfg(windows)]
pub mod sys {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::System::Com::{
        CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IDispatch, IServiceProvider,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        IFolderView, IShellBrowser, IShellWindows, SID_STopLevelBrowser, SVGIO_ALLVIEW, SVSI_POSITIONITEM, SWC_DESKTOP, SWFO_NEEDDISPATCH,
        ShellWindows,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};
    use windows::core::Interface;

    /// Moves Explorer's desktop icons out from under the bar, on a thread of its own (Explorer may be slow to answer).
    /// `area` is the work area left between the bar and the dock, `monitor` the bar's monitor, both in screen pixels.
    pub fn clear(area: (i32, i32, i32, i32), monitor: (i32, i32, i32, i32)) {
        let _ = std::thread::Builder::new().name("desktop icons".into()).spawn(move || {
            // SAFETY: this thread's own apartment, closed again below.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            match move_icons(area, monitor) {
                Ok((0, seen, highest, top)) => {
                    if cfg!(debug_assertions) {
                        eprintln!("veloce: desktop icons: none under the bar ({seen} icons, highest at y {highest}, bar ends at {top})");
                    }
                }
                Ok((n, ..)) => eprintln!("veloce: moved {n} desktop icon(s) out from under the bar"),
                Err(e) => {
                    if cfg!(debug_assertions) {
                        eprintln!("veloce: desktop icons: {e}");
                    }
                }
            }
            // SAFETY: pairs the CoInitializeEx above.
            unsafe { CoUninitialize() };
        });
    }

    /// Moves the icons; returns how many moved, how many there are, the highest one's top and the bar's bottom (in the
    /// desktop's coordinates), for the console.
    fn move_icons(area: (i32, i32, i32, i32), monitor: (i32, i32, i32, i32)) -> windows::core::Result<(usize, usize, i32, i32)> {
        // SAFETY: COM calls on this thread's apartment; every item id list the view hands out is freed below.
        unsafe {
            let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
            let (loc, root) = (VARIANT::from(0i32), VARIANT::default()); // CSIDL_DESKTOP
            let mut hwnd = 0i32;
            let desktop: IDispatch = windows.FindWindowSW(&loc, &root, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
            let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
            let view: IFolderView = browser.QueryActiveShellView()?.cast()?;
            let mut spacing = POINT::default();
            view.GetSpacing(&mut spacing)?;
            let n = view.ItemCount(SVGIO_ALLVIEW)?;
            let mut ids: Vec<*mut ITEMIDLIST> = Vec::new();
            let mut places: Vec<(i32, i32)> = Vec::new();
            for i in 0..n {
                let Ok(id) = view.Item(i) else { continue };
                let p = view.GetItemPosition(id).unwrap_or_default();
                ids.push(id);
                places.push((p.x, p.y));
            }
            // The desktop's coordinates start at the top-left of the whole virtual screen.
            let (vx, vy) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
            let bounds = (monitor.0 - vx, area.1 - vy, monitor.2 - vx, area.3 - vy);
            let moves = super::plan(&places, (spacing.x, spacing.y), bounds);
            let ids_moved: Vec<*const ITEMIDLIST> = moves.iter().map(|&(i, _)| ids[i] as *const _).collect();
            let points: Vec<POINT> = moves.iter().map(|&(_, (x, y))| POINT { x, y }).collect();
            let result = if moves.is_empty() {
                Ok(())
            } else {
                view.SelectAndPositionItems(ids_moved.len() as u32, ids_moved.as_ptr(), Some(points.as_ptr()), SVSI_POSITIONITEM.0 as u32)
            };
            for id in ids {
                CoTaskMemFree(Some(id as *const _));
            }
            let highest = places.iter().map(|p| p.1).min().unwrap_or(0);
            result.map(|()| (moves.len(), places.len(), highest, bounds.1))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: (i32, i32) = (100, 120);
    const SCREEN: (i32, i32, i32, i32) = (0, 100, 1000, 700); // bar down to 100, dock from 700

    #[test]
    fn a_column_under_the_bar_moves_down_as_a_whole() {
        let items = [(10, 0), (10, 120), (10, 240), (510, 300)];
        assert_eq!(plan(&items, CELL, SCREEN), [(0, (10, 100)), (1, (10, 220)), (2, (10, 340))]);
    }

    #[test]
    fn nothing_moves_when_nothing_is_under_the_bar() {
        assert_eq!(plan(&[(10, 100), (10, 220)], CELL, SCREEN), []);
        // icons on another monitor stay
        assert_eq!(plan(&[(1200, 0)], CELL, SCREEN), []);
    }

    #[test]
    fn an_icon_pushed_past_the_dock_goes_to_a_free_cell_to_the_right() {
        // five icons fill the column from 0 to 600; moved down by 100 the last ends below the dock at 650
        let items = [(10, 0), (10, 120), (10, 240), (10, 360), (10, 480), (110, 100)];
        let moves = plan(&items, CELL, (0, 100, 1000, 650));
        assert_eq!(moves.len(), 5);
        assert_eq!(moves[4], (4, (110, 220))); // (110, 100) is taken by the sixth icon
        assert_eq!(moves[0], (0, (10, 100)));
    }
}
