//! rust-explorer: the details columns right next to the names, as in Explorer, instead of at the right edge of the list (View menu,
//! off by default). Name is as wide as the longest name shown, what is left stays empty right of the last column.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::sync::OnceLock;

const FILE: &str = "fitted-columns";
/// Automatic fitting stays within these logical widths: short names do not make columns jump from folder to folder,
/// and one very long name does not push them away from all the others.
const NAME: [i32; 2] = [320, 600];

static ON: AtomicBool = AtomicBool::new(false);
static INIT: OnceLock<()> = OnceLock::new();

thread_local! {
    static WIDTH: Cell<(i32, bool)> = const { Cell::new((0, false)) }; // of Name, and whether the user dragged it there
}

fn dir() -> PathBuf { PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join("rust-explorer") }

fn load_in(dir: &Path) -> bool { dir.join(FILE).exists() }

fn set_in(dir: &Path, on: bool) {
    let p = dir.join(FILE);
    if on {
        let _ = fs::create_dir_all(dir);
        let _ = fs::write(p, "1");
    } else {
        let _ = fs::remove_file(p);
    }
}

/// The option is on.
pub(crate) fn on() -> bool {
    INIT.get_or_init(|| ON.store(load_in(&dir()), Relaxed));
    ON.load(Relaxed)
}

/// `list` shows details with fitted columns: the other views take their own width from the Name column and keep it.
pub(crate) unsafe fn of(list: HWND) -> bool { on() && custom_rows(list) }

pub(crate) fn toggle() {
    let next = !on();
    ON.store(next, Relaxed);
    set_in(&dir(), next);
    let main = ST.with_borrow(|st| st.main_list);
    unsafe { if custom_rows(main) { measure_columns(main, true); } } // the other views measure when they give way to the details
}

pub(crate) fn label() -> &'static str {
    tr!("rust_explorer.size_columns_to_fit")
}

/// Name's width when `fits` px fit its names; `keep` leaves a width the user dragged alone.
fn wanted(old: (i32, bool), fits: i32, keep: bool) -> (i32, bool) { if keep && old.1 { old } else { (fits, false) } }

/// Width of the widest of `names`, from `least` to `most`. Automatic fitting uses `em` to skip likely narrow names;
/// explicit fitting measures them without assuming a glyph width. Neither needs more names once one reaches `most`.
fn longest(mut names: impl Iterator<Item = String>, [least, most]: [i32; 2], em: Option<i32>, mut width: impl FnMut(&str) -> i32) -> i32 {
    let mut found = least;
    while found < most {
        let Some(name) = names.next() else { break; };
        if em.is_none_or(|em| name.encode_utf16().count() as i32 * em > found) { found = found.max(width(&name)); }
    }
    found.min(most)
}

fn titles(rows: &[Row], drives: bool) -> impl Iterator<Item = String> + '_ {
    rows.iter().filter(|r| !r.hdr).map(move |r| row_title(&r.name, drives, r.dir))
}

unsafe fn icon_right(list: HWND) -> i32 {
    let himl = SendMessageW(list, LVM_GETIMAGELIST, LVSIL_SMALL as usize, 0);
    let (mut iw, mut ih) = (0, 0);
    ImageList_GetIconSize(himl as _, &mut iw, &mut ih);
    icon_x() + iw
}

/// Measures the names shown (the caller has the names' font selected in `dc`).
pub(crate) unsafe fn measure(list: HWND, dc: HDC, drives: bool, keep: bool) {
    let around = icon_right(list) + sc(24);
    let names = ST.with_borrow(|st| {
        longest(titles(&st.rows, drives).take(2000), NAME.map(|w| sc(w) - around), Some(sc(16)), |s| label_width(dc, s))
    });
    WIDTH.set(wanted(WIDTH.get(), around + names, keep));
}

/// Fits Name in a folder's Details view to the full row titles, up to the `avail` px left for Name.
pub(crate) unsafe fn name_to_fit(list: HWND, avail: i32) -> i32 {
    let avail = avail.max(0);
    let least = sc(200).min(avail);
    if least == avail { return avail; }
    // Keep the same breathing room as automatic fitting: the 12 + 8 DIP text insets alone
    // leave no margin for DrawText's ellipsis or rounding a neighbour to whole DIP on save.
    let around = icon_right(list) + sc(24);
    if around >= avail { return avail; }
    let dc = GetDC(list);
    if dc.is_null() { return least; }
    let old = SelectObject(dc, list_fonts().0 as HGDIOBJ);
    let names = ST.with_borrow(|st| {
        longest(titles(&st.rows, false), [least - around, avail - around], None, |s| label_width(dc, s))
    });
    SelectObject(dc, old);
    ReleaseDC(list, dc);
    around + names
}

/// `widths` as they fill the list, with Name no wider than it needs to be while the option is on.
pub(crate) unsafe fn fit(list: HWND, mut widths: [i32; 5]) -> [i32; 5] {
    if of(list) && WIDTH.get().0 > 0 { widths[0] = widths[0].min(WIDTH.get().0); }
    widths
}

/// The user dragged Name to `width` px.
pub(crate) fn dragged(width: i32) { WIDTH.set((width, true)); }

/// Right end of the rows: that of the last column.
pub(crate) unsafe fn rows_right(list: HWND, client_width: i32) -> i32 {
    let full = columns_right(client_width);
    if of(list) { full.min(widths_now(list).iter().sum()) } else { full }
}

/// Column widths after a drag of the divider right of column `k` to `target` px, in a list with room for `avail`: the other columns
/// keep their widths. Before that a minimum that grew is met, Name gives the room when there is none left.
pub(crate) fn resized(mut cur: [i32; 5], mins: [i32; 5], k: usize, target: i32, avail: i32) -> [i32; 5] {
    for j in 1..5 { cur[j] = cur[j].max(mins[j]); }
    cur[0] = cur[0].min(avail - cur[1..].iter().sum::<i32>());
    let others = cur.iter().sum::<i32>() - cur[k];
    cur[k] = target.min(avail - others).max(mins[k]);
    cur
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINS: [i32; 5] = [200, 100, 60, 50, 40];

    #[test]
    fn a_drag_moves_one_column_only() {
        let cur = [400, 120, 80, 60, 80];
        assert_eq!(resized(cur, MINS, 0, 450, 1000), [450, 120, 80, 60, 80]);
        assert_eq!(resized(cur, MINS, 0, 90, 1000), [200, 120, 80, 60, 80], "not below the minimum");
        assert_eq!(resized(cur, MINS, 4, 90, 1000), [400, 120, 80, 60, 90], "the last column has a divider too");
        assert_eq!(resized(cur, MINS, 1, 900, 780), [400, 160, 80, 60, 80], "the columns never leave the list");
        assert_eq!(resized(cur, MINS, 2, 80, 740), cur, "a full list");
    }

    #[test]
    fn a_minimum_that_grew_is_met() {
        assert_eq!(resized([400, 120, 80, 40, 80], MINS, 0, 400, 1000), [400, 120, 80, 50, 80]);
        assert_eq!(resized([400, 120, 80, 40, 80], MINS, 2, 80, 720), [390, 120, 80, 50, 80], "no room left: Name gives it");
    }

    #[test]
    fn name_fits_the_longest_name_until_it_is_dragged() {
        assert_eq!(wanted((320, false), 450, true), (450, false), "a longer name came in");
        assert_eq!(wanted((250, true), 450, true), (250, true), "sorted or read again: the user's width stays");
        assert_eq!(wanted((250, true), 450, false), (450, false), "another folder");
    }

    #[test]
    fn only_names_that_can_be_the_longest_are_measured() {
        let run = |lens: &[usize]| {
            let mut measured = vec![];
            let w = longest(lens.iter().map(|&n| "a".repeat(n)), [100, 300], Some(16), |s| { measured.push(s.len()); s.len() as i32 * 8 });
            (w, measured)
        };
        assert_eq!(run(&[]), (100, vec![]));
        assert_eq!(run(&[3, 6]), (100, vec![]), "too short to be wider than the least width");
        assert_eq!(run(&[20, 10, 30, 12]), (240, vec![20, 30]));
        assert_eq!(run(&[90, 100]), (300, vec![90]), "at the most width there is nothing left to find");
    }

    #[test]
    fn explicit_fit_finds_a_wide_name_after_the_automatic_sample() {
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
            let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(), WS_POPUP | LVS_REPORT | LVS_OWNERDATA,
                0, 0, sc(1600), sc(250), ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null());
            assert!(!list.is_null());
            let mut rows = vec![crate::row("notes.txt".into(), None); 2000];
            rows.push(crate::row(format!("Worldwide-{}-Quarterly-Reconciliation.xlsx", "MILESTONE-".repeat(19)), None));
            let prev = ST.with_borrow_mut(|st| std::mem::replace(&mut st.rows, rows));
            let wide = name_to_fit(list, sc(1600));
            let capped = name_to_fit(list, sc(720));
            ST.with_borrow_mut(|st| st.rows = prev);
            DestroyWindow(list);
            assert!(wide > sc(720), "wide Name should fit the late row, got {wide}px");
            assert_eq!(capped, sc(720));
        }
    }

    #[test]
    fn the_choice_is_kept() {
        let tmp = std::env::temp_dir().join(format!("winrust-fitted-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        assert!(!load_in(&tmp), "off when missing");
        set_in(&tmp, true);
        assert!(load_in(&tmp));
        set_in(&tmp, false);
        assert!(!load_in(&tmp));
        let _ = fs::remove_dir_all(&tmp);
    }
}
