use super::*;

#[test]
fn reversed_drag_cut_and_undo_restore_the_selection() {
    let mut line = Line::selected("A中🙂B".into());
    line.pointer.stops = vec![(0, 10), (1, 20), (4, 35), (8, 50), (9, 60)];
    line.point(51, false);
    line.point(19, true);
    assert_eq!(&line.text[line.range()], "中🙂");
    line.copy(true, |_| false);
    assert_eq!(line.text, "A中🙂B");
    line.copy(true, |s| s == "中🙂");
    assert_eq!(line.text, "AB");
    line.restore(false);
    assert_eq!((line.anchor, line.caret), (8, 1));
    line.restore(true);
    assert_eq!(line.text, "AB");
    line.restore(false);
    line.character('文' as u16, 60);
    assert_eq!(line.text, "A文B");
    assert!(line.redo.is_empty());
}

#[test]
fn paste_obeys_the_import_rule_and_respects_grapheme_boundaries_at_the_limit() {
    let mut line = Line::selected("old".into());
    line.paste(" 外\t观\r\n名 ", 60);
    assert_eq!(line.text, " 外 观 名 ");
    line.compact_paste(true);
    line.position(0, false);
    line.position(line.text.len(), true);
    line.paste(" A\tB\r\nC ", 1024);
    assert_eq!(line.text, "ABC");
    line.paste("👩‍💻", 5);
    assert_eq!(line.text, "ABC");
    line.paste("👩‍💻", 6);
    assert_eq!(line.text, "ABC👩‍💻");
}

#[test]
fn control_moves_and_deletes_words_and_backspace_removes_a_cluster() {
    let mut line = Line::selected("one two e\u{301}".into());
    line.collapse();
    unsafe {
        assert!(line.input(null_mut(), VK_BACK, false, false, 64));
        assert_eq!(line.text, "one two ");
        assert!(line.input(null_mut(), VK_LEFT, true, true, 64));
        assert_eq!(&line.text[line.range()], "two ");
        assert!(line.input(null_mut(), VK_DELETE, true, false, 64));
        assert_eq!(line.text, "one ");
        assert!(line.input(null_mut(), VK_Z, true, false, 64));
        assert_eq!(line.text, "one two ");
    }
}

#[test]
fn surrogate_pairs_survive_typed_input() {
    let mut line = Line::default();
    for unit in "中🙂A".encode_utf16() {
        line.character(unit, 2);
    }
    assert_eq!(line.text, "中🙂");
    line.restore(false);
    assert!(line.text.is_empty());
}

#[test]
fn rejected_rename_text_cannot_replace_the_selection() {
    let mut line = Line::selected("Группа".into());
    line.skip_brackets();
    line.paste("[]", 40);
    assert!(line.has_selection());
    line.character('[' as u16, 40);
    assert!(line.has_selection());
    line.paste("а[б]в", 40);
    assert_eq!(line.text, "абв");
}

#[test]
fn passwords_never_send_text_to_the_clipboard_or_keep_an_undo_copy() {
    let mut line = Line::password();
    line.paste("test\r\n word\t", 64);
    assert!(unsafe { line.input(null_mut(), VK_A, true, false, 64) });
    line.copy(true, |_| panic!("password reached clipboard"));
    line.restore(false);
    assert!(line.undo.is_empty());
    assert_eq!(line.text, "test word");
}
