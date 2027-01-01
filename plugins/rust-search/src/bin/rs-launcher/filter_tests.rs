use super::*;

/// All languages in the order of the switch button, so that one added later is covered, too.
fn langs() -> impl Iterator<Item = Lang> {
    std::iter::successors(Some(Lang::En), |l| Some(l.next()).filter(|n| *n != Lang::En))
}

fn typed(text: &str) -> St {
    St { scale: 1.0, text: text.encode_utf16().collect(), results: vec!["x".into(); 12], ..St::default() }
}

#[test]
fn the_names_and_the_key_fit_in_every_language() {
    for lang in langs() {
        let row = chips(&typed("a"), lang);
        assert_eq!(row.len(), TYPES.len(), "{lang:?}");
        assert!(row.iter().all(|(_, name)| !name.trim().is_empty()), "{lang:?}");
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
fn a_type_in_the_text_stands_for_the_row() {
    for text in ["offer ext:dwg", "EXT:pdf", "ext:xls,xlsx offer"] {
        st(|s| *s = St { filter: 1, ..typed(text) });
        assert_eq!(request(text, types()), text, "no name ends in two types");
        assert!(st(|s| row(s).is_empty()), "{text:?}");
    }
    st(|s| *s = St { filter: 1, ..typed("next:a extra") });
    assert_ne!(types(), "", "these are words");
    st(|s| *s = St::default());
}

#[test]
fn the_title_names_only_a_type_that_is_listed() {
    let h = unsafe { CreateWindowExW(0, wide("STATIC").as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), null_mut(), null()) };
    assert!(!h.is_null());
    let title_for = |text: &str| unsafe {
        st(|s| s.text = text.encode_utf16().collect());
        text_changed(h);
        let mut name = [0u16; 200];
        let len = GetWindowTextW(h, name.as_mut_ptr(), name.len() as i32);
        String::from_utf16_lossy(&name[..len as usize])
    };
    st(|s| *s = typed("offer"));
    unsafe { choose(h, 1) };
    for text in ["", "text:offer", "offer ext:dwg"] {
        assert_eq!(title_for("offer"), title(1), "the type is still chosen");
        assert_eq!(title_for(text), title(0), "{text:?}");
    }
    unsafe { DestroyWindow(h) };
    st(|s| *s = St::default());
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
    st(|s| *s = St { filter: 3, ..typed("a") });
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
    let all: Vec<&str> = TYPES.iter().flat_map(|(_, types)| types.split(',')).collect();
    assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), all.len());
    assert!(all.iter().all(|t| t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())));
}

#[test]
fn the_order_of_the_results_knows_the_types() {
    let made_by_programs = ["svg", "tar", "gz", "tgz"]; // there by the thousand: not what somebody looks for first
    for t in TYPES[1..].iter().flat_map(|(_, types)| types.split(',')) {
        let document = place::kind_of(&format!(r"C:\Users\me\Documents\a.{t}")) != place::Kind::OwnFile;
        assert_eq!(document, !made_by_programs.contains(&t), "{t}: `document` in place.rs has to know it, too");
    }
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
    assert_eq!(title(1), format!("{} – {}", launcher_title(), lookup(winrust_common::lang!(), Key::RustSearchExcel)));
}
