//! Windows Explorer-style address bar breadcrumbs:
//! - water-filling segment truncation so a single long folder name never hides every ancestor;
//! - clickable `«` overflow button opening a popup menu of all collapsed ancestors;
//! - clickable `>` chevrons opening a popup menu of immediate subfolders at each level;
//! - full-name hover tooltips on truncated segments.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use winrust_common::t;

mod menu;
pub(crate) use menu::{open_chevron_menu, open_overflow_menu};

#[derive(Clone)]
struct VisibleCrumb {
    rect: RECT,
    path: PathBuf,
    full_label: String,
    truncated: bool,
}

#[derive(Clone)]
pub(super) struct CrumbChevron {
    pub(super) rect: RECT,
    pub(super) parent: PathBuf,
    pub(super) active_child: Option<PathBuf>,
}

#[derive(Default)]
struct CrumbBar {
    overflow_rect: RECT,
    hidden: Vec<(String, PathBuf)>,
    crumbs: Vec<VisibleCrumb>,
    chevrons: Vec<CrumbChevron>,
}

thread_local! {
    static BAR: RefCell<CrumbBar> = RefCell::new(CrumbBar::default());
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FittedCrumbs {
    pub(crate) hidden: usize,
    pub(crate) widths: Vec<i32>,
    pub(crate) show_trailing_chev: bool,
}

/// Allocates horizontal widths to `slice` within `budget` using water-filling truncation:
/// short segments keep their natural width, while oversized segments shrink fairly down to `min_mid` / `min_last`.
fn pack_widths(slice: &[i32], budget: i32, min_mid: i32, min_last: i32, allow_crush: bool) -> Option<Vec<i32>> {
    if slice.is_empty() { return Some(vec![]); }
    let sum: i32 = slice.iter().sum();
    if sum <= budget { return Some(slice.to_vec()); }
    let last = slice.len() - 1;
    let floors: Vec<i32> = slice.iter().enumerate()
        .map(|(i, &w)| w.min(if i == last { min_last } else { min_mid }))
        .collect();
    if floors.iter().sum::<i32>() > budget {
        return (allow_crush && slice.len() == 1).then(|| vec![budget.max(0)]);
    }
    let mut lo = min_mid.min(min_last);
    let mut hi = *slice.iter().max().unwrap_or(&0);
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        let used: i32 = slice.iter().zip(&floors).map(|(&w, &fl)| w.min(mid.max(fl))).sum();
        if used <= budget { lo = mid; } else { hi = mid - 1; }
    }
    let mut out: Vec<i32> = slice.iter().zip(&floors).map(|(&w, &fl)| w.min(lo.max(fl))).collect();
    let mut rem = budget - out.iter().sum::<i32>();
    // Distribute any leftover pixels right-to-left (favoring closer/current folders).
    for i in (0..out.len()).rev() {
        if rem <= 0 { break; }
        let room = slice[i] - out[i];
        if room > 0 {
            let add = room.min(rem);
            out[i] += add;
            rem -= add;
        }
    }
    Some(out)
}

/// Fits path segments into `avail` pixels, shrinking oversized names before collapsing leftmost segments into `«`.
pub(crate) fn fit_breadcrumbs(
    natural_ws: &[i32], avail: i32, chev_w: i32, overflow_w: i32, min_mid: i32, min_last: i32, want_trailing_chev: bool,
) -> FittedCrumbs {
    let n = natural_ws.len();
    if n == 0 || avail <= 0 {
        return FittedCrumbs { hidden: 0, widths: vec![], show_trailing_chev: false };
    }
    for hidden in 0..n {
        let slice = &natural_ws[hidden..];
        let ov = if hidden > 0 { overflow_w } else { 0 };
        let inner_chevs = (slice.len().saturating_sub(1) as i32) * chev_w;
        for trailing in [want_trailing_chev, false] {
            if !want_trailing_chev && trailing { continue; }
            let extra_chev = if trailing { chev_w } else { 0 };
            let budget = avail - ov - inner_chevs - extra_chev;
            let allow_crush = hidden + 1 == n && !trailing;
            if budget <= 0 && !allow_crush { continue; }
            if let Some(widths) = pack_widths(slice, budget.max(0), min_mid, min_last, allow_crush) {
                return FittedCrumbs { hidden, widths, show_trailing_chev: trailing };
            }
            if !trailing { break; }
        }
    }
    let ov = if n > 1 { overflow_w } else { 0 };
    FittedCrumbs { hidden: n.saturating_sub(1), widths: vec![(avail - ov).max(0)], show_trailing_chev: false }
}

pub(crate) fn clear_breadcrumbs() {
    BAR.with_borrow_mut(|b| *b = CrumbBar::default());
}

/// Folder of visible breadcrumb `i` in the address pill.
pub fn crumb_path(i: usize) -> Option<PathBuf> {
    BAR.with_borrow(|b| b.crumbs.get(i).map(|c| c.path.clone()))
}

/// True when visible breadcrumb `i` represents the folder already open right now.
pub(crate) fn crumb_is_current(i: usize) -> bool {
    let cur = crate::cur_dir();
    BAR.with_borrow(|b| b.crumbs.get(i).is_some_and(|c| same_path(&c.path, &cur)))
}

pub fn crumb_at_client(x: i32, y: i32) -> Option<usize> { crumb_at(x, y) }

pub(crate) fn crumb_at(x: i32, y: i32) -> Option<usize> {
    BAR.with_borrow(|b| b.crumbs.iter().position(|c| inside(&c.rect, x, y)))
}

pub(crate) fn crumb_overflow_at(x: i32, y: i32) -> bool {
    BAR.with_borrow(|b| !b.hidden.is_empty() && inside(&b.overflow_rect, x, y))
}

pub(crate) fn crumb_chev_at(x: i32, y: i32) -> Option<usize> {
    BAR.with_borrow(|b| b.chevrons.iter().position(|c| inside(&c.rect, x, y)))
}

pub(crate) fn crumb_hit(x: i32, y: i32) -> i32 {
    if crumb_overflow_at(x, y) { return CRUMB_OVERFLOW; }
    if let Some(i) = crumb_at(x, y) { return CRUMB + i as i32; }
    if let Some(i) = crumb_chev_at(x, y) { return CRUMB_CHEV + i as i32; }
    NONE
}

pub(crate) fn crumb_rect(k: i32) -> Option<RECT> {
    BAR.with_borrow(|b| {
        if k == CRUMB_OVERFLOW && !b.hidden.is_empty() { return Some(b.overflow_rect); }
        if (CRUMB..CRUMB_CHEV).contains(&k) { return b.crumbs.get((k - CRUMB) as usize).map(|c| c.rect); }
        None
    })
}

pub(crate) fn crumb_tip(k: i32) -> Option<String> {
    if k == CRUMB_OVERFLOW {
        return Some(t!(
            "Предыдущие папки", "Parent folders", id: "Folder induk",
            ar: "المجلدات الأصلية", ja: "親フォルダー", pt: "Pastas anteriores",
            zh: "上级文件夹", cs: "Nadřazené složky", es: "Carpetas anteriores",
            de: "Übergeordnete Ordner", fr: "Dossiers parents", tr: "Üst klasörler",
            tw: "上層資料夾", ko: "상위 폴더", uk: "Батьківські теки", pl: "Foldery nadrzędne"
        ).to_owned());
    }
    if (CRUMB..CRUMB_CHEV).contains(&k) {
        return BAR.with_borrow(|b| {
            b.crumbs.get((k - CRUMB) as usize).and_then(|c| c.truncated.then(|| c.full_label.clone()))
        });
    }
    None
}

pub(super) fn overflow_state() -> (RECT, Vec<(String, PathBuf)>) {
    BAR.with_borrow(|b| (b.overflow_rect, b.hidden.clone()))
}

pub(super) fn chevron_at(i: usize) -> Option<CrumbChevron> {
    BAR.with_borrow(|b| b.chevrons.get(i).cloned())
}

pub(super) fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().trim_end_matches(['\\', '/'])
        .eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches(['\\', '/']))
}

fn can_expand_chevron(path: &Path) -> bool {
    if this_pc(path) { return true; }
    if crate::is_home(path) || crate::is_network(path) || crate::is_bin(path) || crate::sh::is_portable(&path.to_path_buf()) {
        return false;
    }
    path.is_absolute()
}

/// Paints the clickable breadcrumbs (`«`, segments, and `>` chevrons) inside `[x0, x1]`.
pub(crate) unsafe fn paint_breadcrumbs(
    dc: HDC, dir: &Path, x0: i32, x1: i32, t: i32, b: i32, hot: i32, f_txt: HFONT, f_small: HFONT,
) {
    let parts = crumbs_of(dir);
    let measure = |s: &str| {
        let mut r = rc(0, 0, 0, 0);
        DrawTextW(dc, w(s).as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        r.right + sc(14)
    };
    SelectObject(dc, f_txt);
    let natural_ws: Vec<i32> = parts.iter().map(|p| measure(&p.0)).collect();
    let chev_w = sc(18);
    let overflow_w = sc(24);
    let overflow_gap = sc(2);
    let has_child_dirs = parts.last().is_some_and(|(_, p)| {
        can_expand_chevron(p) && ST.with(|c| c.try_borrow().is_ok_and(|s| s.rows.iter().any(|r| r.dir && !r.hdr)))
    });
    let fitted = fit_breadcrumbs(&natural_ws, (x1 - x0).max(0), chev_w, overflow_w + overflow_gap, sc(76), sc(96), has_child_dirs);

    let mut bar = CrumbBar::default();
    let mut x = x0;
    if fitted.hidden > 0 {
        let mut hidden = Vec::with_capacity(fitted.hidden + 1);
        if parts.first().is_some_and(|(_, p)| p.is_absolute() && !this_pc(p) && !crate::sh::is_portable(p)) {
            hidden.push((crate::pc_label().to_owned(), PathBuf::from(THIS_PC)));
        }
        hidden.extend(parts[..fitted.hidden].iter().cloned());
        let r = rc(x, t, (x + overflow_w).min(x1), b);
        glow(dc, CRUMB_OVERFLOW, r, pill(), pal().hover, sc(6), hot == CRUMB_OVERFLOW);
        SelectObject(dc, f_txt);
        text(dc, "\u{00AB}", r, if hot == CRUMB_OVERFLOW { pal().text } else { mix(pal().dim, pal().text, 0.45) }, DT_CENTER);
        bar.overflow_rect = r;
        bar.hidden = hidden;
        x = r.right + sc(2);
    }

    let visible = &parts[fitted.hidden..];
    let last = visible.len().saturating_sub(1);
    let drop_target = super::paint::drop_crumb();
    for (i, ((label, path), &wd)) in visible.iter().zip(&fitted.widths).enumerate() {
        let r = rc(x, t, (x + wd).min(x1), b);
        let natural = natural_ws[fitted.hidden + i];
        let truncated = (r.right - r.left) < natural;
        let is_drop = drop_target == Some(i);
        if is_drop {
            fill(dc, r, pal().accent, sc(8));
            fill(dc, rc(r.left + 1, r.top + 1, (r.right - 1).max(r.left), (r.bottom - 1).max(r.top)), mix(pill(), pal().accent, 0.22), sc(7));
        } else {
            glow(dc, CRUMB + i as i32, r, pill(), pal().hover, sc(8), hot == CRUMB + i as i32);
        }
        SelectObject(dc, f_txt);
        let color = if i == last || is_drop { pal().text } else { mix(pal().dim, pal().text, if hot == CRUMB + i as i32 { 1.0 } else { 0.35 }) };
        if truncated {
            let pad = sc(6).min((r.right - r.left) / 4);
            text(dc, label, rc(r.left + pad, r.top, (r.right - pad).max(r.left), r.bottom), color, DT_LEFT);
        } else {
            text(dc, label, r, color, DT_CENTER);
        }
        bar.crumbs.push(VisibleCrumb { rect: r, path: path.clone(), full_label: label.clone(), truncated });
        x = r.right;
        let draw_chev = i < last || fitted.show_trailing_chev;
        if draw_chev && x + chev_w <= x1 {
            let cr = rc(x, t, x + chev_w, b);
            let interactive = can_expand_chevron(path);
            let chev_key = interactive.then(|| CRUMB_CHEV + bar.chevrons.len() as i32);
            if let Some(ck) = chev_key {
                glow(dc, ck, cr, pill(), pal().hover, sc(6), hot == ck);
                bar.chevrons.push(CrumbChevron { rect: cr, parent: path.clone(), active_child: visible.get(i + 1).map(|(_, p)| p.clone()) });
            }
            SelectObject(dc, f_small);
            let is_hot = chev_key.is_some_and(|ck| hot == ck);
            text(dc, "\u{E76C}", cr, if is_hot { pal().text } else { mix(pal().dim, pill(), 0.3) }, DT_CENTER);
            x = cr.right;
        }
    }
    BAR.set(bar);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_very_long_folder_is_truncated_instead_of_hiding_every_ancestor() {
        let natural = [30, 50, 172, 560, 54];
        let fit = fit_breadcrumbs(&natural, 440, 18, 24, 76, 96, false);
        assert_eq!(fit.hidden, 0, "all 5 ancestors stay visible when oversized segments shrink fairly");
        assert_eq!(fit.widths.len(), 5);
        assert_eq!((fit.widths[0], fit.widths[1], fit.widths[4]), (30, 50, 54));
        assert!(fit.widths[2] >= 76 && fit.widths[3] >= 76);
        assert_eq!(fit.widths.iter().sum::<i32>() + 4 * 18, 440);
    }

    #[test]
    fn narrow_pill_collapses_leftmost_segments_while_keeping_parent_and_current_visible() {
        let natural = [30, 50, 172, 560, 54];
        let fit = fit_breadcrumbs(&natural, 220, 18, 24, 76, 96, false);
        assert!(fit.hidden > 0 && fit.hidden <= 3, "parent + current stay visible: hidden={}", fit.hidden);
        let shown = natural.len() - fit.hidden;
        assert!(shown >= 2, "at least parent and current folder remain visible");
        let total = 24 + fit.widths.iter().sum::<i32>() + (shown as i32 - 1) * 18;
        assert!(total <= 220);
    }

    #[test]
    fn short_path_keeps_every_segment_untruncated_and_allows_trailing_chevron() {
        let natural = [30, 60, 70];
        let fit = fit_breadcrumbs(&natural, 400, 18, 24, 76, 96, true);
        assert_eq!(fit.hidden, 0);
        assert_eq!(fit.widths, vec![30, 60, 70]);
        assert!(fit.show_trailing_chev);
    }

    #[test]
    fn extremely_narrow_pill_still_shows_current_segment_without_panic() {
        let natural = [30, 50, 200];
        let fit = fit_breadcrumbs(&natural, 40, 18, 24, 76, 96, true);
        assert_eq!(fit.hidden, 2);
        assert_eq!(fit.widths, vec![16]);
        assert!(!fit.show_trailing_chev);
    }
}
