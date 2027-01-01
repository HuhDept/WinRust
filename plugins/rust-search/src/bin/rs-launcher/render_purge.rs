use crate::*;

// ---------------------------------------------------------------- drawing

/// One visible entry of the result list: a section heading or a result row (already in device px relative to the card).
pub(crate) struct EntryV {
    pub(crate) y: i32,
    pub(crate) h: i32,
    pub(crate) kind: EntryKind,
}

pub(crate) enum EntryKind {
    Header(String),
    Row { title: String, sub: String, icon: isize, glyph: String },
}

pub(crate) struct View {
    pub(crate) scale: f32,
    pub(crate) fonts: [isize; 8],
    pub(crate) text: Vec<u16>,
    pub(crate) query: String, // the typed text as a string, for match highlighting
    pub(crate) content_h: i32,       // logical height of the list + details area (CONTENT_H, or less on a short screen)
    pub(crate) entries: Vec<EntryV>, // headings and rows in display order
    pub(crate) selected: Option<(i32, i32)>, // device y and height of the selected row
    pub(crate) scroll: Option<(f32, f32)>,   // scrollbar thumb position and length (fractions)
    pub(crate) detail: Option<detail::Details>, // details pane content for the selected result
    pub(crate) detail_icon: isize,
    pub(crate) detail_glyph: String,
    pub(crate) total: usize,
    pub(crate) notice: Option<(RECT, String)>,
    pub(crate) caret: bool,
    pub(crate) cursor: usize,
    pub(crate) range: std::ops::Range<usize>,
    pub(crate) history: Vec<String>,
    pub(crate) offset: i32,
    pub(crate) composing: std::ops::Range<usize>, // the input method's unfinished text
    pub(crate) renaming: bool,
    pub(crate) menu: Option<(i32, i32, usize, usize)>, // left, top, hot item, number of actions
    pub(crate) menu_items: Vec<usize>, // the actions, as indexes into menu_labels()
    pub(crate) menu_pinned: bool, // the menu's file is already in Start: item 4 reads "Remove from Start"
    pub(crate) menu_search_pinned: bool, // the menu's file is pinned in search: item 5 reads "Unpin from search"
    pub(crate) purge: Option<PView>,
    pub(crate) run: bool,
    pub(crate) recent: bool, // rows are the search history (empty query)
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
            glyph: ("\u{E721}", n_dim()),
            title: (winrust_common::tr!("rust_search.checking_what_will_be_removed").into(), n_text()),
            path: path.clone(),
            lines: vec![(winrust_common::tr!("rust_search.counting_files_and_searching_the").into(), n_dim(), false)],
            note: String::new(),
            buttons: vec![],
        },
        Purge::Working(path) => PView {
            glyph: ("\u{E74D}", n_danger()),
            title: (winrust_common::tr!("rust_search.deleting").into(), n_text()),
            path: path.clone(),
            lines: vec![(purge_working_hint(winrust_common::shortcuts::get(winrust_common::shortcuts::Action::SearchOpen), winrust_common::shortcuts::get(winrust_common::shortcuts::Action::SearchWinS)), n_dim(), false)],
            note: String::new(),
            buttons: vec![],
        },
        Purge::Confirm { path, files, bytes, hits, hot } => {
            let mut lines = vec![(format!("{}  \u{00B7}  {}", files_text(*files as usize), size_text(*bytes)), n_text(), false)];
            if hits.is_empty() {
                lines.push((winrust_common::tr!("rust_search.no_registry_entries_point_to").into(), n_dim(), false));
            } else {
                lines.push((winrust_common::trf!("rust_search.point_to_it_and_will", entries_text(hits.len())), n_dim(), false));
                lines.extend(hits.iter().take(LIST_MAX).map(|h| (h.describe(), n_faint(), true)));
                if hits.len() > LIST_MAX {
                    lines.push((winrust_common::trf!("rust_search.more", hits.len() - LIST_MAX), n_faint(), true));
                }
            }
            PView {
                glyph: ("\u{E74D}", n_danger()),
                title: (winrust_common::tr!("rust_search.delete_forever").into(), n_danger()),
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
            glyph: if *ok { ("\u{E73E}", n_accent()) } else { ("\u{E7BA}", n_danger()) },
            title: (title.clone(), if *ok { n_text() } else { n_danger() }),
            path: path.clone(),
            lines: lines.iter().enumerate().map(|(i, l)| (l.clone(), if i == 0 { n_text() } else { n_dim() }, false)).collect(),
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
        let (rad, l, t, bw, bh) = (4.0 * s, *l as f32, *t as f32, (*r - *l) as f32, (*b - *t) as f32);
        if *danger {
            // the destructive button stays an outline until it is the chosen one
            round_rect(g, l, t, bw, bh, rad, n_danger());
            if !*hot {
                round_rect(g, l + 1.5 * s, t + 1.5 * s, bw - 3.0 * s, bh - 3.0 * s, rad - 1.5 * s, n_bg());
            }
        } else {
            round_rect(g, l, t, bw, bh, rad, if *hot { n_menu_hot() } else { n_field() });
        }
    }
    GdipDeleteGraphics(g);
    let left = p(INPUT_TEXT_X);
    text(dc, v.fonts[F_ICON], pv.glyph.1, RECT { left: p(FIELD_X + 12), top: top + p(12), right: p(FIELD_X + 12) + p(16), bottom: top + p(40) }, pv.glyph.0, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    text(dc, v.fonts[F_STRONG], pv.title.1, RECT { left, top: top + p(12), right: w - p(22), bottom: top + p(40) }, &pv.title.0, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    text(dc, v.fonts[F_PATH], n_dim(), RECT { left, top: top + p(40), right: w - p(22), bottom: top + p(60) }, &pv.path, DT_SINGLELINE | DT_PATH_ELLIPSIS);
    let mut y = top + p(74);
    for (line, c, small) in &pv.lines {
        let hgt = p(if *small { 18 } else { 22 });
        let (font, indent) = if *small { (v.fonts[F_HINT], p(12)) } else { (v.fonts[F_NAME], 0) };
        text(dc, font, *c, RECT { left: left + indent, top: y, right: w - p(22), bottom: y + hgt }, line, DT_SINGLELINE | DT_VCENTER | DT_PATH_ELLIPSIS);
        y += hgt;
    }
    let bottom = top + p(PANEL_H);
    if !pv.note.is_empty() {
        text(dc, v.fonts[F_HINT], n_faint(), RECT { left: p(FIELD_X + 12), top: bottom - p(20 + 36 + 30), right: w - p(22), bottom: bottom - p(20 + 36 + 8) }, &pv.note, DT_SINGLELINE | DT_VCENTER | DT_PATH_ELLIPSIS);
    }
    for ((l, t, r, b), label, danger, hot) in &pv.buttons {
        let c = if *danger && *hot { n_bg() } else if *danger { n_danger() } else { n_text() };
        text(dc, v.fonts[F_NAME], c, RECT { left: *l, top: *t, right: *r, bottom: *b }, label, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    }
}


