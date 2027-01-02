use crate::*;

pub(crate) const TAB_H: i32 = 34;
const TAB_W: i32 = 112;
const TAB_GAP: i32 = 6;
const TAB_LEFT: i32 = PAD + 6;
const TAB_PAD_Y: i32 = 5;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Filter {
    #[default]
    All,
    Folders,
    Files,
    Apps,
}

impl Filter {
    pub(crate) const ALL: [Filter; 4] = [Filter::All, Filter::Folders, Filter::Files, Filter::Apps];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Filter::All => winrust_common::tr!("rust_search.all"),
            Filter::Folders => winrust_common::tr!("rust_search.filter_folders"),
            Filter::Files => winrust_common::tr!("rust_search.filter_files"),
            Filter::Apps => winrust_common::tr!("rust_search.filter_apps"),
        }
    }
}

pub(crate) fn visible(s: &St) -> bool {
    !s.run && s.rename.is_none() && s.purge.is_none()
}

pub(crate) fn bar_h(s: &St) -> i32 {
    if visible(s) { TAB_H } else { 0 }
}

pub(crate) fn cycle(cur: Filter, reverse: bool) -> Filter {
    let i = Filter::ALL.iter().position(|&f| f == cur).unwrap_or(0);
    let next = if reverse {
        (i + Filter::ALL.len() - 1) % Filter::ALL.len()
    } else {
        (i + 1) % Filter::ALL.len()
    };
    Filter::ALL[next]
}

pub(crate) fn tab_rect(bar_top: i32, i: usize, scale: f32) -> RECT {
    let p = |v: i32| (v as f32 * scale).round() as i32;
    let left = p(TAB_LEFT) + i as i32 * p(TAB_W + TAB_GAP);
    RECT {
        left,
        top: bar_top + p(TAB_PAD_Y),
        right: left + p(TAB_W),
        bottom: bar_top + p(TAB_H - TAB_PAD_Y),
    }
}

pub(crate) fn hit(s: &St, x: i32, y: i32) -> Option<Filter> {
    if !visible(s) {
        return None;
    }
    let p = |v: i32| (v as f32 * s.scale).round() as i32;
    let bar_top = p(history_h(s)) + p(INPUT_H);
    for (i, &f) in Filter::ALL.iter().enumerate() {
        let rc = tab_rect(bar_top, i, s.scale);
        if x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom {
            return Some(f);
        }
    }
    None
}

pub(crate) unsafe fn draw_pills(g: *mut GpGraphics, bar_top: i32, scale: f32, active: Filter, hot: Option<Filter>) {
    let active_bg = cr(mixc(pal().bg, pal().accent, 0.24));
    for (i, &f) in Filter::ALL.iter().enumerate() {
        let rc = tab_rect(bar_top, i, scale);
        let (x, y, w, h) = (rc.left as f32, rc.top as f32, (rc.right - rc.left) as f32, (rc.bottom - rc.top) as f32);
        if f == active {
            round_rect(g, x, y, w, h, 7.0 * scale, active_bg);
            let bar_w = (22.0 * scale).min(w - 8.0 * scale).max(4.0 * scale);
            round_rect(g, x + (w - bar_w) / 2.0, y + h - 2.5 * scale, bar_w, 2.0 * scale, 1.0 * scale, c_accent());
        } else if hot == Some(f) {
            round_rect(g, x, y, w, h, 7.0 * scale, c_sel());
        }
    }
}

pub(crate) unsafe fn draw_labels(dc: HDC, bar_top: i32, scale: f32, font: isize, active: Filter, hot: Option<Filter>) {
    let pad_x = (6.0 * scale).round() as i32;
    for (i, &f) in Filter::ALL.iter().enumerate() {
        let mut rc = tab_rect(bar_top, i, scale);
        rc.left += pad_x;
        rc.right -= pad_x;
        let color = if f == active || hot == Some(f) { c_text() } else { c_dim() };
        text(dc, font, color, rc, f.label(), DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    }
}

pub(crate) fn is_app_row(path: &str) -> bool {
    winrust_common::apps::id_of(path).is_some() || is_app(path)
}

pub(crate) fn apply_filter(
    filter: Filter,
    pinned: Vec<String>,
    apps: Vec<String>,
    extras: Vec<String>,
    files: Vec<String>,
    mut is_dir: impl FnMut(&str) -> bool,
    mut is_file: impl FnMut(&str) -> bool,
) -> Vec<String> {
    let mut res = Vec::new();
    match filter {
        Filter::All => {
            res.extend(pinned);
            res.extend(apps);
            res.extend(extras);
            res.extend(files);
        }
        Filter::Apps => {
            res.extend(pinned.into_iter().filter(|p| is_app_row(p)));
            res.extend(apps);
        }
        Filter::Folders => {
            res.extend(pinned.into_iter().filter(|p| !is_app_row(p) && is_dir(p)));
            res.extend(files.into_iter().filter(|p| !is_app_row(p) && is_dir(p)));
        }
        Filter::Files => {
            res.extend(pinned.into_iter().filter(|p| !is_app_row(p) && is_file(p)));
            res.extend(files.into_iter().filter(|p| !is_app_row(p) && is_file(p)));
        }
    }
    res
}

pub(crate) fn filter_recent(
    filter: Filter,
    paths: Vec<String>,
    mut is_dir: impl FnMut(&str) -> bool,
    mut is_file: impl FnMut(&str) -> bool,
) -> Vec<String> {
    match filter {
        Filter::All => paths,
        Filter::Apps => paths.into_iter().filter(|p| is_app_row(p)).collect(),
        Filter::Folders => paths.into_iter().filter(|p| !is_app_row(p) && is_dir(p)).collect(),
        Filter::Files => paths.into_iter().filter(|p| !is_app_row(p) && is_file(p)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_fit_within_card_and_hit_test_across_dpi() {
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let mut s = St { scale, ..St::default() };
            let bar_top = (INPUT_H as f32 * scale).round() as i32;
            let card_right = ((W - PAD - 6) as f32 * scale).round() as i32;
            for (i, &f) in Filter::ALL.iter().enumerate() {
                let rc = tab_rect(bar_top, i, scale);
                assert!(rc.right <= card_right, "tab {f:?} overflowed at scale {scale}");
                assert_eq!(hit(&s, rc.left, rc.top), Some(f));
                assert_eq!(hit(&s, rc.right - 1, rc.bottom - 1), Some(f));
                assert_eq!(hit(&s, rc.right, rc.top), None);
            }
            assert_eq!(hit(&s, 0, bar_top - 1), None);
            s.run = true;
            assert_eq!(bar_h(&s), 0);
            assert_eq!(hit(&s, tab_rect(bar_top, 0, scale).left, bar_top + (TAB_PAD_Y as f32 * scale).round() as i32), None);
        }
    }

    #[test]
    fn cycle_wraps_in_both_directions() {
        assert_eq!(cycle(Filter::All, false), Filter::Folders);
        assert_eq!(cycle(Filter::Apps, false), Filter::All);
        assert_eq!(cycle(Filter::All, true), Filter::Apps);
        assert_eq!(cycle(Filter::Files, true), Filter::Folders);
    }

    #[test]
    fn apply_filter_keeps_only_matching_categories() {
        let dir = r"C:\Projects\WinRust".to_string();
        let file = r"C:\Projects\readme.md".to_string();
        let lnk = r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Notepad.lnk".to_string();
        let store = r"shell:AppsFolder\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".to_string();
        let extra = quick::row("4", "2 + 2", "\u{E8EF}", "copy:4");
        let is_dir = |p: &str| p == dir;
        let is_file = |p: &str| p == file;

        assert_eq!(
            apply_filter(Filter::All, vec![dir.clone()], vec![store.clone()], vec![extra.clone()], vec![file.clone()], is_dir, is_file),
            vec![dir.clone(), store.clone(), extra.clone(), file.clone()],
        );
        assert_eq!(
            apply_filter(Filter::Folders, vec![dir.clone(), lnk.clone()], vec![store.clone()], vec![extra.clone()], vec![file.clone()], is_dir, is_file),
            vec![dir.clone()],
        );
        assert_eq!(
            apply_filter(Filter::Files, vec![dir.clone(), lnk.clone()], vec![store.clone()], vec![extra.clone()], vec![file.clone()], is_dir, is_file),
            vec![file.clone()],
        );
        assert_eq!(
            apply_filter(Filter::Apps, vec![dir.clone(), lnk.clone()], vec![store.clone()], vec![extra.clone()], vec![file.clone()], is_dir, is_file),
            vec![lnk.clone(), store.clone()],
        );
    }

    #[test]
    fn filter_recent_handles_all_modes() {
        let items = vec![
            r"C:\Work".to_string(),
            r"C:\Work\notes.txt".to_string(),
            r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Code.lnk".to_string(),
        ];
        let is_dir = |p: &str| p == r"C:\Work";
        let is_file = |p: &str| p == r"C:\Work\notes.txt";
        assert_eq!(filter_recent(Filter::All, items.clone(), is_dir, is_file).len(), 3);
        assert_eq!(filter_recent(Filter::Folders, items.clone(), is_dir, is_file), vec![r"C:\Work"]);
        assert_eq!(filter_recent(Filter::Files, items.clone(), is_dir, is_file), vec![r"C:\Work\notes.txt"]);
        assert_eq!(filter_recent(Filter::Apps, items, is_dir, is_file), vec![r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Code.lnk"]);
    }
}
