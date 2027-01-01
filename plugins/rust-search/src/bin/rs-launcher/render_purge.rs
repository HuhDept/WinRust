use crate::*;

// ---------------------------------------------------------------- drawing

pub(crate) struct View {
    pub(crate) scale: f32,
    pub(crate) round_with_region: bool,
    pub(crate) fonts: [isize; 5],
    pub(crate) text: Vec<u16>,
    pub(crate) rows: Vec<(String, String, isize, String)>, // title, subtitle, icon, glyph (instant rows)
    pub(crate) total: usize,
    pub(crate) notice: Option<(RECT, String)>,
    pub(crate) sel_f: f32,
    pub(crate) caret: bool,
    pub(crate) cursor: usize,
    pub(crate) range: std::ops::Range<usize>,
    pub(crate) history: Vec<String>,
    pub(crate) offset: i32,
    pub(crate) composing: std::ops::Range<usize>, // the input method's unfinished text
    pub(crate) renaming: bool,
    pub(crate) menu: Option<(i32, i32, usize, usize)>, // left, top, hot item, number of actions
    pub(crate) menu_f: f32, // eased 0..1 menu opening
    pub(crate) menu_items: Vec<usize>, // the actions, as indexes into menu_labels()
    pub(crate) menu_pinned: bool, // the menu's file is already in Start: item 3 reads "Remove from Start"
    pub(crate) menu_search_pinned: bool, // the menu's file is pinned in search: item 4 reads "Unpin from search"
    pub(crate) purge: Option<PView>,
    pub(crate) run: bool,
    pub(crate) recent: bool, // rows are the search history (empty query)
    pub(crate) files: Option<RECT>, // the title of the files opened before
    pub(crate) clear: Option<RECT>, // the button that forgets the history
    pub(crate) folder: bool, // the selected row can be shown in its folder
}

/// What the purge panel shows, snapshotted for one paint.
pub(crate) struct PView {
    pub(crate) glyph: (&'static str, Rgb),
    pub(crate) title: (String, Rgb),
    pub(crate) path: String,
    pub(crate) lines: Vec<(String, Rgb, bool)>, // text, colour, small
    pub(crate) note: String,
    pub(crate) buttons: Vec<((i32, i32, i32, i32), &'static str, bool, bool)>, // rect, label, danger, hot
}

pub(crate) fn purge_view(s: &St) -> Option<PView> {
    let rects = purge_buttons(s);
    let btn = |labels: &[(&'static str, bool)], hot: usize| rects.iter().zip(labels).enumerate().map(|(i, (r, (l, d)))| (*r, *l, *d, i == hot)).collect::<Vec<_>>();
    Some(match s.purge.as_ref()? {
        Purge::Scanning(path) => PView {
            glyph: ("\u{E721}", c_dim()),
            title: (winrust_common::tr!("rust_search.checking_what_will_be_removed").into(), c_text()),
            path: path.clone(),
            lines: vec![(winrust_common::tr!("rust_search.counting_files_and_searching_the").into(), c_dim(), false)],
            note: String::new(),
            buttons: vec![],
        },
        Purge::Working(path) => PView {
            glyph: ("\u{E74D}", DANGER),
            title: (winrust_common::tr!("rust_search.deleting").into(), c_text()),
            path: path.clone(),
            lines: vec![(purge_working_hint(winrust_common::shortcuts::get(winrust_common::shortcuts::Action::SearchOpen), winrust_common::shortcuts::get(winrust_common::shortcuts::Action::SearchWinS)), c_dim(), false)],
            note: String::new(),
            buttons: vec![],
        },
        Purge::Confirm { path, files, bytes, hits, hot } => {
            let mut lines = vec![(format!("{}  \u{00B7}  {}", files_text(*files as usize), size_text(*bytes)), c_text(), false)];
            if hits.is_empty() {
                lines.push((winrust_common::tr!("rust_search.no_registry_entries_point_to").into(), c_dim(), false));
            } else {
                lines.push((winrust_common::trf!("rust_search.point_to_it_and_will", entries_text(hits.len())), c_dim(), false));
                lines.extend(hits.iter().take(LIST_MAX).map(|h| (h.describe(), c_faint(), true)));
                if hits.len() > LIST_MAX {
                    lines.push((winrust_common::trf!("rust_search.more", hits.len() - LIST_MAX), c_faint(), true));
                }
            }
            PView {
                glyph: ("\u{E74D}", DANGER),
                title: (winrust_common::tr!("rust_search.delete_forever").into(), DANGER),
                path: path.clone(),
                lines,
                note: if hits.is_empty() {
                    winrust_common::tr!("rust_search.files_skip_the_recycle_bin").into()
                } else {
                    winrust_common::tr!("rust_search.files_skip_the_recycle_bin_2").into()
                },
                buttons: btn(&[
                    (winrust_common::tr!("rust_search.cancel"), false),
                    (winrust_common::tr!("rust_search.delete_forever_2"), true),
                ], *hot),
            }
        }
        Purge::Done { path, title, lines, ok, backup, hot } => PView {
            glyph: if *ok { ("\u{E73E}", c_accent()) } else { ("\u{E7BA}", DANGER) },
            title: (title.clone(), if *ok { c_text() } else { DANGER }),
            path: path.clone(),
            lines: lines.iter().enumerate().map(|(i, l)| (l.clone(), if i == 0 { c_text() } else { c_dim() }, false)).collect(),
            note: backup.as_ref().map_or(String::new(), |b| winrust_common::trf!("rust_search.backup_double_click_to_restore", b)),
            buttons: if backup.is_some() {
                btn(&[
                    (winrust_common::tr!("rust_search.close"), false),
                    (winrust_common::tr!("rust_search.show_backup"), false),
                ], *hot)
            } else {
                btn(&[(winrust_common::tr!("rust_search.close"), false)], 0)
            },
        },
    })
}

pub(crate) unsafe fn draw_purge(dc: HDC, w: i32, v: &View, pv: &PView) {
    let s = v.scale;
    let p = |x: i32| (x as f32 * s).round() as i32;
    let top = p(if v.history.is_empty(){0}else{editor::HISTORY_H})+p(INPUT_H + PAD);
    let mut g: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    for ((l, t, r, b), _, danger, hot) in &pv.buttons {
        let (rad, l, t, bw, bh) = (8.0 * s, *l as f32, *t as f32, (*r - *l) as f32, (*b - *t) as f32);
        if *danger {
            // the destructive button stays an outline until it is the chosen one
            round_rect(g, l, t, bw, bh, rad, DANGER);
            if !*hot {
                round_rect(g, l + 1.5 * s, t + 1.5 * s, bw - 3.0 * s, bh - 3.0 * s, rad - 1.5 * s, c_bg());
            }
        } else {
            round_rect(g, l, t, bw, bh, rad, if *hot { c_menu_hot() } else { c_menu_bg() });
        }
    }
    GdipDeleteGraphics(g);
    let left = p(58);
    text(dc, v.fonts[F_ICON], pv.glyph.1, RECT { left: p(22), top: top + p(12), right: p(52), bottom: top + p(40) }, pv.glyph.0, DT_SINGLELINE | DT_VCENTER);
    text(dc, v.fonts[F_NAME], pv.title.1, RECT { left, top: top + p(12), right: w - p(22), bottom: top + p(40) }, &pv.title.0, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    text(dc, v.fonts[F_PATH], c_dim(), RECT { left, top: top + p(40), right: w - p(22), bottom: top + p(60) }, &pv.path, DT_SINGLELINE | DT_PATH_ELLIPSIS);
    let mut y = top + p(74);
    for (line, c, small) in &pv.lines {
        let hgt = p(if *small { 18 } else { 22 });
        let (font, indent) = if *small { (v.fonts[F_HINT], p(12)) } else { (v.fonts[F_PATH], 0) };
        text(dc, font, *c, RECT { left: left + indent, top: y, right: w - p(22), bottom: y + hgt }, line, DT_SINGLELINE | DT_VCENTER | DT_PATH_ELLIPSIS);
        y += hgt;
    }
    let bottom = top + p(PANEL_H);
    if !pv.note.is_empty() {
        text(dc, v.fonts[F_HINT], c_faint(), RECT { left: p(22), top: bottom - p(20 + 36 + 30), right: w - p(22), bottom: bottom - p(20 + 36 + 8) }, &pv.note, DT_SINGLELINE | DT_VCENTER | DT_PATH_ELLIPSIS);
    }
    for ((l, t, r, b), label, danger, hot) in &pv.buttons {
        let c = if *danger && *hot { (20, 20, 24) } else if *danger { DANGER } else { c_text() };
        text(dc, v.fonts[F_PATH], c, RECT { left: *l, top: *t, right: *r, bottom: *b }, label, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    }
}


