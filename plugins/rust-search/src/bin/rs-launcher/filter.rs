//! The types of files under the search box: one click or Tab, and the card lists only the files of that type. The services are
//! asked again with `ext:`, so all of them are found and not only those among the rows on the card.
use crate::*;
use winrust_common::Lang;

/// What stands behind each name of the row. The first shows everything.
const TYPES: [&str; 8] = [
    "",
    "xls,xlsx,xlsm,xlsb,xltx,ods,csv",
    "doc,docx,docm,dot,dotx,rtf,odt",
    "pdf",
    "ppt,pptx,pptm,pps,ppsx,odp",
    "msg,eml,pst",
    "jpg,jpeg,png,gif,bmp,tif,tiff,webp,heic,svg,psd",
    "zip,rar,7z,iso,tar,gz,tgz",
];

// logical pixels
pub(crate) const ROW: i32 = 38;
const CHIP_H: i32 = 26;
const GAP: i32 = 4;

/// "All", "Email" and "Images"; the names of the programs are the same everywhere.
fn words(lang: Lang) -> [&'static str; 3] {
    match lang {
        Lang::Ru => ["Все", "Почта", "Изображения"],
        Lang::Ja => ["すべて", "メール", "画像"],
        Lang::Pt => ["Todos", "E-mail", "Imagens"],
        Lang::Zh => ["全部", "邮件", "图片"],
        Lang::Cs => ["Vše", "E-mail", "Obrázky"],
        Lang::Es => ["Todos", "Correo", "Imágenes"],
        Lang::De => ["Alle", "E-Mail", "Bilder"],
        Lang::Fr => ["Tout", "E-mail", "Images"],
        Lang::Tr => ["Tümü", "E-posta", "Resimler"],
        Lang::ZhTw => ["全部", "郵件", "圖片"],
        Lang::Ko => ["전체", "메일", "이미지"],
        Lang::Uk => ["Усі", "Пошта", "Зображення"],
        Lang::Ar => ["الكل", "البريد", "الصور"],
        Lang::Pl => ["Wszystkie", "E-mail", "Obrazy"],
        _ => ["All", "Email", "Images"],
    }
}

fn names(lang: Lang) -> [&'static str; TYPES.len()] {
    let [all, email, images] = words(lang);
    [all, "Excel", "Word", "PDF", "PowerPoint", email, images, "Zip"]
}

/// Shown for a typed text that asks for names of files. While one of them is renamed the text is its name: the row stays, or the
/// files would move under the hand.
pub(crate) fn visible(s: &St) -> bool {
    let text = String::from_utf16_lossy(if s.rename.is_some() { &s.saved } else { &s.text });
    !s.run && s.purge.is_none() && !text.trim().is_empty() && !text.trim_start().starts_with(content::PREFIX)
}

/// The room the row takes, in logical pixels.
pub(crate) fn height(s: &St) -> i32 {
    if visible(s) { ROW } else { 0 }
}

/// Where each name stands, in client pixels. Chinese, Japanese and Korean letters are twice as wide as the others.
fn chips(s: &St, lang: Lang) -> Vec<(RECT, &'static str)> {
    let p = |v: i32| (v as f32 * s.scale).round() as i32;
    let (mut left, top) = (PAD + 6, history_h(s) + INPUT_H + 2);
    names(lang).into_iter().map(|name| {
        let w = 24 + name.chars().map(|c| if c >= '\u{1100}' { 14 } else { 7 }).sum::<i32>();
        let r = RECT { left: p(left), top: p(top), right: p(left + w), bottom: p(top + CHIP_H) };
        left += w + GAP;
        (r, name)
    }).collect()
}

/// The row for one paint: place, name, chosen. Empty when it is not shown.
pub(crate) fn row(s: &St) -> Vec<(RECT, &'static str, bool)> {
    if !visible(s) { return Vec::new(); }
    chips(s, winrust_common::lang!()).into_iter().enumerate().map(|(i, (r, name))| (r, name, i == s.filter)).collect()
}

/// The name at a point. All the height between the text and the first file belongs to the row: a finger needs it.
fn hit(s: &St, x: i32, y: i32) -> Option<usize> {
    let p = |v: i32| (v as f32 * s.scale).round() as i32;
    let top = history_h(s) + INPUT_H;
    if !visible(s) || !(p(top)..p(top + ROW + PAD)).contains(&y) { return None; }
    let row = chips(s, winrust_common::lang!());
    let i = row.iter().rposition(|(r, _)| r.left <= x)?;
    (x <= row[i].0.right).then_some(i)
}

fn step(at: usize, back: bool) -> usize {
    (at + if back { TYPES.len() - 1 } else { 1 }) % TYPES.len()
}

/// True when the click was the row's.
pub(crate) unsafe fn click(h: HWND, x: i32, y: i32) -> bool {
    let Some(i) = st(|s| hit(s, x, y)) else { return false };
    choose(h, i);
    true
}

/// Tab goes to the next name, Shift+Tab to the one before.
pub(crate) unsafe fn tab(h: HWND, back: bool) {
    if let Some(i) = st(|s| visible(s).then(|| step(s.filter, back))) { choose(h, i); }
}

unsafe fn choose(h: HWND, i: usize) {
    if st(|s| s.rename.is_some() || std::mem::replace(&mut s.filter, i) == i) { return; }
    name_window(h);
    text_changed(h); // the files on the card are the answer to another question now, as after typing
}

/// A type left over from the last time would look like files that are missing.
pub(crate) unsafe fn reset(h: HWND) {
    if st(|s| std::mem::take(&mut s.filter)) != 0 { name_window(h); }
}

fn title(filter: usize) -> String {
    let all = launcher_title();
    if filter == 0 { all.to_string() } else { format!("{all} – {}", names(winrust_common::lang!())[filter]) }
}

/// The card is drawn by hand: its name is how a screen reader learns which files are listed.
pub(crate) unsafe fn name_window(h: HWND) {
    SetWindowTextW(h, wide(&title(st(|s| s.filter))).as_ptr());
}

/// The chosen types, "" for all files.
pub(crate) fn types() -> &'static str {
    TYPES[st(|s| s.filter)]
}

/// What the services are asked: the typed words, then the types.
pub(crate) fn request(q: &str, types: &str) -> String {
    if types.is_empty() { q.to_string() } else { format!("{q} ext:{types}") }
}

/// Adds Windows' own tools named by the text. They are shortcuts: a chosen type leaves them out.
pub(crate) fn add_tools(found: &mut Vec<String>, q: &str, types: &str) {
    if types.is_empty() { winrust_common::apps::include_system_links(found, q); }
}

pub(crate) unsafe fn draw(dc: HDC, w: i32, v: &View) {
    let Some(&(last, ..)) = v.filter.last() else { return };
    let p = |x: i32| (x as f32 * v.scale).round() as i32;
    let mut g: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    for (i, (r, _, chosen)) in v.filter.iter().enumerate() {
        if *chosen {
            // a type hides files: it stands out more than "All"
            let c = if i == 0 { c_sel() } else { cr(mixc(pal().bg, pal().accent, 0.36)) };
            round_rect(g, r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, CHIP_H as f32 / 2.0 * v.scale, c);
        }
    }
    GdipDeleteGraphics(g);
    for (r, name, chosen) in &v.filter {
        text(dc, v.fonts[F_PATH], if *chosen { c_text() } else { c_dim() }, *r, name, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    }
    text(dc, v.fonts[F_HINT], c_faint(), RECT { left: last.right, right: w - p(PAD + 14), ..last }, "Tab", DT_SINGLELINE | DT_VCENTER | DT_RIGHT);
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGS: [Lang; 15] = [
        Lang::En, Lang::Ru, Lang::Ja, Lang::Pt, Lang::Zh, Lang::Cs, Lang::Es, Lang::De, Lang::Fr, Lang::Tr, Lang::ZhTw, Lang::Ko, Lang::Uk, Lang::Ar, Lang::Pl,
    ];

    fn typed(text: &str) -> St {
        St { scale: 1.0, text: text.encode_utf16().collect(), results: vec!["x".into(); 12], ..St::default() }
    }

    #[test]
    fn the_names_and_the_key_fit_in_every_language() {
        for lang in LANGS {
            let row = chips(&typed("a"), lang);
            assert_eq!(row.len(), TYPES.len(), "{lang:?}");
            assert!(row.windows(2).all(|w| w[0].0.right < w[1].0.left), "{lang:?}");
            assert!(row[row.len() - 1].0.right + 40 <= W - PAD - 14, "{lang:?}: no room for the key");
        }
    }

    #[test]
    fn a_click_finds_a_name_and_a_finger_has_the_room_for_it() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for history in [vec![], vec!["old".to_string()]] {
                let mut s = typed("a");
                (s.scale, s.edit.history) = (scale, history);
                let p = |v: i32| (v as f32 * scale).round() as i32;
                let (top, row) = (p(history_h(&s) + INPUT_H), chips(&s, winrust_common::lang!()));
                st(|now| *now = s);
                let files = (top..top + p(200)).find(|&y| row_at(y).is_some()).unwrap();
                assert!(files - top >= p(40), "{scale}: {}", files - top);
                for (i, (r, _)) in row.iter().enumerate() {
                    assert!(r.top >= top && r.bottom < files);
                    for (x, y) in [(r.left, top + 1), ((r.left + r.right) / 2, files - 2), (r.right, r.top)] {
                        assert_eq!(st(|s| hit(s, x, y)), Some(i), "{scale} {i}");
                    }
                }
                let x = row[1].0.left;
                assert_eq!(st(|s| (hit(s, x, top - 1), hit(s, x, files), hit(s, p(W) - 1, top + 9), hit(s, 0, top + 9))), (None, None, None, None));
                st(|s| *s = St::default());
            }
        }
    }

    #[test]
    fn tab_walks_through_the_row_and_starts_over() {
        let mut at = 0;
        let forth: Vec<usize> = TYPES.iter().map(|_| { at = step(at, false); at }).collect();
        assert_eq!(forth, [1, 2, 3, 4, 5, 6, 7, 0]);
        assert_eq!((step(0, true), step(3, true)), (7, 2));
    }

    #[test]
    fn the_row_belongs_to_a_typed_search() {
        assert!(visible(&typed("a")));
        for text in ["", "  ", "text:a", " text:"] {
            assert!(!visible(&typed(text)), "{text:?}");
        }
        assert!(!visible(&St { run: true, ..typed("notepad") }));
        assert!(!visible(&St { purge: Some(Purge::Scanning("x".into())), ..typed("a") }));
        let renaming = St { rename: Some(r"C:\a.txt".into()), saved: vec![97], ..typed("") };
        assert!(visible(&renaming), "the files must not move while the name of one is edited");
    }

    #[test]
    fn a_name_being_edited_keeps_the_type() {
        st(|s| *s = St { rename: Some(r"C:\a.txt".into()), saved: vec![97], ..typed("b.txt") });
        let r = st(|s| chips(s, winrust_common::lang!())[1].0);
        assert!(unsafe { click(null_mut(), r.left, r.top) }, "no file is opened under it either");
        unsafe { tab(null_mut(), false) };
        assert_eq!((st(|s| s.filter), types()), (0, ""));
        st(|s| *s = St::default());
    }

    #[test]
    fn every_opening_starts_with_all_files() {
        st(|s| s.filter = 3);
        assert_eq!(types(), "pdf");
        unsafe { reset(null_mut()) };
        assert_eq!(types(), "");
        st(|s| *s = St::default());
    }

    #[test]
    fn a_low_screen_shows_fewer_files_and_the_whole_card() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for history in [vec![], vec!["old".to_string()]] {
                let mut s = typed("a");
                (s.scale, s.edit.history) = (scale, history);
                let (_, y) = s.card_position(RECT { left: 0, top: 0, right: 1280, bottom: 720 });
                assert!(y + target_height(&s).ceil() as i32 <= 720, "{scale}");
                s.card_position(RECT { left: 0, top: 0, right: 2560, bottom: 2000 });
                assert_eq!(drives::rows(&s), MAX_ROWS, "{scale}");
            }
        }
    }

    #[test]
    fn the_selected_row_stays_on_a_low_card_when_the_types_come() {
        let mut s = typed("");
        s.card_position(RECT { left: 0, top: 0, right: 1280, bottom: 480 });
        assert_eq!(drives::rows(&s), MAX_ROWS);
        (s.sel, s.sel_f) = (MAX_ROWS - 1, (MAX_ROWS - 1) as f32);
        s.text = vec![97]; // the first letter
        drives::keep_selected(&mut s);
        let page = drives::rows(&s);
        assert!(page < MAX_ROWS, "{page}");
        assert_eq!((s.sel, s.top, s.sel_f), (MAX_ROWS - 1, MAX_ROWS - page, (page - 1) as f32));
    }

    #[test]
    fn a_type_stands_behind_one_name_only() {
        let all: Vec<&str> = TYPES.iter().flat_map(|t| t.split(',')).collect();
        assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), all.len());
        assert!(all.iter().all(|t| t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())));
    }

    #[test]
    fn the_types_follow_the_words() {
        assert_eq!(request("rossi offer", ""), "rossi offer");
        assert_eq!(request("rossi offer", "pdf"), "rossi offer ext:pdf");
    }

    #[test]
    fn a_type_leaves_the_tools_of_windows_out() {
        let found = |types| { let mut v = vec![]; add_tools(&mut v, "event viewer", types); v };
        let mut tools = vec![];
        winrust_common::apps::include_system_links(&mut tools, "event viewer");
        assert_eq!((found(""), found("pdf")), (tools, vec![]));
    }

    #[test]
    fn the_window_is_named_after_the_type() {
        assert_eq!(title(0), launcher_title());
        assert_eq!(title(1), format!("{} – Excel", launcher_title()));
    }
}
