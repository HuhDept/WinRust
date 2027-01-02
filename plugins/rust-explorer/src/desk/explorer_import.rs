//! First run: the icons keep the places they had on Windows Explorer's desktop. Asked from the running Explorer, which
//! rs-shell ends only once our desktop is up, through `IFolderView`. The registry has the places too (`IconLayouts`), but
//! in an undocumented format with one layout per grid size, and only Explorer knows which of them is in use.
use super::{Grid, list_offset, names, place};
use crate::*;
use std::{collections::{HashMap, HashSet}, sync::mpsc, thread, time::{Duration, Instant}};
use winrust_common::deskicons;

/// At sign-in Explorer may still be building its desktop; ours is not on screen until this is over.
const WAIT: Duration = Duration::from_secs(5);

/// Explorer's desktop: its cell and icon sizes, and each icon's parsing name and the middle of its cell, in screen px.
struct Theirs { cell: (i32, i32), icon: i32, icons: Vec<(String, (i32, i32))> }

/// The layout to save for our icons. None: Explorer is not running or did not answer, the icons get a fresh grid.
pub(crate) fn first_run(list: HWND) -> Option<String> {
    if winrust_common::proc::shell_explorers().is_empty() { return None; }
    // on a thread of its own: a hung Explorer must not hang our desktop
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let end = Instant::now() + WAIT;
        while Instant::now() < end {
            if let Some(v) = read().filter(|v| !v.icons.is_empty()) { let _ = tx.send(v); return; }
            thread::sleep(Duration::from_millis(200));
        }
    });
    let mut theirs = rx.recv_timeout(WAIT).ok()?;
    adopt_icon_size(theirs.icon); // before the grid: the places below are mapped onto the adopted size's cells
    let g = Grid::of(list);
    let ((vx, vy, ..), off) = (virt(), list_offset());
    for (_, p) in &mut theirs.icons { *p = (p.0 - vx - g.o.0 - off.0, p.1 - vy - g.o.1 - off.1); }
    layout(&g, &names(), sh::desktop_dirs().first()?, desk_sys::home_row().as_deref(), &theirs)
}

/// A first run with no desktop size of its own keeps Explorer's, instead of jumping to Medium: someone who had
/// Small icons there should not find them half again as big here. A size chosen before (the file, or the old
/// `small-icons` marker) is never overwritten. Explorer's number is taken for screen px, as the places are.
fn adopt_icon_size(icon: i32) {
    if desktop_scale_file().exists() || small_marker().exists() { return; }
    if let Some(preset) = desk_metrics::explorer_icon_preset(icon as f32 / ui::scale()) { set_desktop_scale(preset); }
}

/// What Explorer calls the row `name`: files by their full path, the user folder by its CLSID.
fn key(name: &str, dir: &Path, home: Option<&str>) -> String {
    if home == Some(name) { return format!("::{}", deskicons::USERS_FILES).to_lowercase(); }
    if name.starts_with("::") { return name.to_lowercase(); }
    dir.join(name).to_string_lossy().to_lowercase() // a public desktop row is a full path already
}

/// The saved form of Explorer's layout on our grid: the same column and row of the same monitor. An icon whose column or
/// row we do not have (our cells can be larger) or whose cell is taken gets the nearest free one, after all the others.
fn layout(g: &Grid, names: &[String], dir: &Path, home: Option<&str>, theirs: &Theirs) -> Option<String> {
    if theirs.cell.0 <= 0 || theirs.cell.1 <= 0 { return None; }
    let at: HashMap<String, (i32, i32)> = theirs.icons.iter().map(|(n, p)| (n.to_lowercase(), *p)).collect();
    let (mut taken, mut placed, mut later) = (HashSet::new(), vec![], vec![]);
    for name in names {
        let Some(&p) = at.get(&key(name, dir, home)) else { continue }; // not on Explorer's desktop: placed as a new icon
        let Some((cell, fits)) = g.nth_cell(p, theirs.cell) else { continue };
        if fits && taken.insert(cell) { placed.push((cell, name.as_str())); } else { later.push((cell, name.as_str())); }
    }
    let mut overflow = g.overflow_cells();
    let mut full = false;
    for (want, name) in later {
        let cell = if full {
            overflow.find(|c| !taken.contains(c)).unwrap_or_else(|| g.overflow(&taken))
        } else {
            g.fallback(&taken, Some(want))
        };
        if g.loose_cell(cell).is_none() { full = true; }
        taken.insert(cell);
        placed.push((cell, name));
    }
    let text = place::layout_text(g, &placed, |_, _| false);
    (!text.is_empty()).then_some(text)
}

fn read() -> Option<Theirs> {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let v = ask_explorer().ok();
        CoUninitialize();
        v
    }
}

unsafe fn ask_explorer() -> windows::core::Result<Theirs> {
    use windows::{core::Interface, Win32::{Foundation::POINT, System::{Com::*, Variant::VARIANT}, UI::Shell::{Common::ITEMIDLIST, *}}};
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let (desktop, root, mut hwnd) = (VARIANT::from(0i32), VARIANT::default(), 0); // 0 = CSIDL_DESKTOP
        let found = windows.FindWindowSW(&desktop, &root, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = found.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let shell_view = browser.QueryActiveShellView()?;
        let view: IFolderView2 = shell_view.cast()?;
        // the positions are in the list's own coordinates
        let list = FindWindowExW(shell_view.GetWindow()?.0 as HWND, ptr::null_mut(), w("SysListView32").as_ptr(), ptr::null());
        let mut o = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
        if list.is_null() || windows_sys::Win32::Graphics::Gdi::ClientToScreen(list, &mut o) == 0 {
            return Err(windows::Win32::Foundation::E_FAIL.into());
        }
        let (mut cell, mut mode, mut icon) = (POINT::default(), FOLDERVIEWMODE::default(), 0);
        view.GetSpacing(&mut cell)?;
        view.GetViewModeAndIconSize(&mut mode, &mut icon)?;
        let mut icons = vec![];
        for i in 0..view.ItemCount(SVGIO_ALLVIEW)? {
            let Ok(id) = view.Item(i) else { continue };
            if let (Ok(p), Ok(name)) = (view.GetItemPosition(id), SHGetNameFromIDList(id, SIGDN_DESKTOPABSOLUTEPARSING)) {
                if let Ok(name) = name.to_string() { icons.push((name, (o.x + p.x + icon / 2, o.y + p.y + cell.y / 2))); }
                CoTaskMemFree(Some(name.0 as *const _));
            }
            CoTaskMemFree(Some(id as *const ITEMIDLIST as *const _));
        }
        Ok(Theirs { cell: (cell.x, cell.y), icon, icons })
    }
}

#[cfg(test)]
mod tests {
    use super::{super::Area, *};

    const DIR: &str = r"C:\Users\u\Desktop";

    fn grid(cell: (i32, i32), areas: &[(i32, i32, i32, i32)]) -> Grid {
        Grid::new((0, 0), 48, areas.iter().map(|&a| Area::new(a, cell, 1.0, 0)).collect())
    }
    /// The middle of Explorer's cell in a column and row, with 75x97 cells.
    fn mid(col: i32, row: i32) -> (i32, i32) { (col * 75 + 37, row * 97 + 50) }
    fn run(g: &Grid, icons: &[(&str, (i32, i32))]) -> HashMap<String, (i32, i32)> {
        let theirs = Theirs { cell: (75, 97), icon: 48, icons: icons.iter().map(|(n, p)| (Path::new(DIR).join(n).to_string_lossy().into_owned(), *p)).collect() };
        let names: Vec<String> = icons.iter().map(|(n, _)| n.to_string()).collect();
        let text = layout(g, &names, Path::new(DIR), Some(r"C:\Users\u"), &theirs).unwrap();
        assert!(layouts::is_valid(&text));
        text.lines().map(|l| {
            let mut f = l.splitn(3, '\t');
            let p = (f.next().unwrap().parse().unwrap(), f.next().unwrap().parse().unwrap());
            (f.next().unwrap().to_string(), p)
        }).collect()
    }

    #[test]
    fn icons_keep_their_column_and_row_in_cells_of_another_size() {
        let g = grid((100, 90), &[(0, 0, 1000, 900)]);
        let v = run(&g, &[("a.lnk", mid(0, 0)), ("gap.lnk", mid(0, 5)), ("far.lnk", mid(7, 3))]);
        assert_eq!((v["a.lnk"], v["gap.lnk"], v["far.lnk"]), ((0, 0), (0, 450), (700, 270)));
    }

    #[test]
    fn an_icon_past_our_last_column_moves_and_the_others_stay() {
        let g = grid((100, 90), &[(0, 0, 300, 270)]);
        let v = run(&g, &[("out.lnk", mid(3, 1)), ("edge.lnk", mid(2, 1)), ("in.lnk", mid(1, 1))]);
        assert_eq!((v["edge.lnk"], v["in.lnk"]), ((200, 90), (100, 90)));
        assert_eq!(v["out.lnk"].0, 200, "the nearest free cell is in the last column");
        assert_eq!(v.len(), 3);
    }

    #[test]
    fn icons_stay_on_their_monitor() {
        let g = grid((100, 90), &[(0, 0, 600, 540), (600, 0, 1200, 540)]);
        let v = run(&g, &[("one.lnk", mid(1, 0)), ("two.lnk", (600 + mid(1, 2).0, mid(1, 2).1))]);
        assert_eq!((v["one.lnk"], v["two.lnk"]), ((100, 0), (700, 180)));
    }

    #[test]
    fn rows_are_found_under_explorers_names() {
        let (dir, home) = (Path::new(DIR), Some(r"C:\Users\u"));
        assert_eq!(key("Game.lnk", dir, home), r"c:\users\u\desktop\game.lnk");
        assert_eq!(key(r"C:\Users\Public\Desktop\App.lnk", dir, home), r"c:\users\public\desktop\app.lnk");
        assert_eq!(key(BIN, dir, home), BIN.to_lowercase());
        assert_eq!(key(r"C:\Users\u", dir, home), "::{59031a47-3f72-44a7-89c5-5595fe6b30ee}");
    }

    #[test]
    fn excess_explorer_icons_omit_offscreen_overflow_from_imported_layout() {
        let g = grid((100, 90), &[(0, 0, 200, 180)]); // 4 cells
        let v = run(&g, &[
            ("a.lnk", mid(0, 0)), ("b.lnk", mid(0, 1)), ("c.lnk", mid(1, 0)),
            ("d.lnk", mid(1, 1)), ("e.lnk", mid(2, 0)), ("f.lnk", mid(2, 1)),
        ]);
        assert_eq!(v.len(), 4);
        assert!(v.values().all(|&p| g.loose_cell(p).is_some()));
    }

    #[test]
    fn nothing_known_leaves_the_icons_to_a_fresh_grid() {
        let g = grid((100, 90), &[(0, 0, 300, 270)]);
        let theirs = Theirs { cell: (75, 97), icon: 48, icons: vec![(r"C:\other\x.lnk".into(), (10, 10))] };
        assert!(layout(&g, &["a.lnk".into()], Path::new(DIR), None, &theirs).is_none());
        assert!(layout(&g, &["a.lnk".into()], Path::new(DIR), None, &Theirs { cell: (0, 0), icon: 0, icons: vec![] }).is_none());
    }

    /// Reads the real desktop and changes nothing: `cargo test -p rust-explorer real_desktop -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs Explorer's desktop"]
    fn real_desktop() {
        let theirs = read().expect("Explorer's desktop");
        let dirs = sh::desktop_dirs();
        let mut names: Vec<String> = dirs.iter().enumerate().flat_map(|(n, d)| fs::read_dir(d).unwrap().flatten().map(move |e| {
            if n == 0 { e.file_name().to_string_lossy().into_owned() } else { e.path().to_string_lossy().into_owned() }
        })).filter(|n| !n.to_lowercase().ends_with("desktop.ini")).collect();
        names.push(BIN.into());
        let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let g = grid((78, 98), &[(0, 0, sw, sh - 60)]);
        let text = layout(&g, &names, &dirs[0], None, &theirs).unwrap();
        assert!(layouts::is_valid(&text));
        let at: HashMap<_, _> = theirs.icons.iter().map(|(n, p)| (n.to_lowercase(), *p)).collect();
        let unknown = names.iter().filter(|n| !at.contains_key(&key(n, &dirs[0], None))).count();
        let same = text.lines().filter(|l| {
            let f: Vec<&str> = l.splitn(3, '\t').collect();
            let p = at[&key(f[2], &dirs[0], None)];
            (f[0].parse::<i32>().unwrap() / 78, f[1].parse::<i32>().unwrap() / 98) == (p.0 / theirs.cell.0, p.1 / theirs.cell.1)
        }).count();
        println!("Explorer {} icons, icon {}, cell {:?}; ours {} rows, {} placed, {same} in the same column and row, {unknown} not matched",
            theirs.icons.len(), theirs.icon, theirs.cell, names.len(), text.lines().count());
    }
}
