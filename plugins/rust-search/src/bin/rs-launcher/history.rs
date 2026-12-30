//! What the search remembers: the words searched before stand over the text, the files opened before under it. One button
//! forgets them all.
use crate::*;
use winrust_common::{Lang, shortcuts};

// logical pixels
pub(crate) const ROW: i32 = 38;

/// The files opened before are on the card, under a title of their own. They stay until the answer to the first letter comes.
pub(crate) fn files(s: &St) -> bool {
    s.recent && s.purge.is_none()
}

/// The room of the title, in logical pixels.
pub(crate) fn height(s: &St) -> i32 {
    if files(s) { ROW } else { 0 }
}

fn label(lang: Lang) -> &'static str {
    match lang {
        Lang::Ru => "Очистить историю",
        Lang::Ja => "履歴を消去",
        Lang::Pt => "Limpar histórico",
        Lang::Zh => "清除历史记录",
        Lang::Cs => "Vymazat historii",
        Lang::Es => "Borrar historial",
        Lang::De => "Verlauf löschen",
        Lang::Fr => "Effacer l’historique",
        Lang::Tr => "Geçmişi temizle",
        Lang::ZhTw => "清除歷程記錄",
        Lang::Ko => "기록 지우기",
        Lang::Uk => "Очистити історію",
        Lang::Ar => "مسح السجل",
        Lang::Pl => "Wyczyść historię",
        _ => "Clear history",
    }
}

/// Where the button begins, in logical pixels. Chinese, Japanese and Korean letters are twice as wide as the others.
fn left(lang: Lang) -> i32 {
    W - PAD - 28 - label(lang).chars().map(|c| if c >= '\u{1100}' { 14 } else { 7 }).sum::<i32>()
}

/// The words leave the button its room.
pub(crate) fn words_end() -> i32 {
    left(winrust_common::lang!())
}

/// The button's line and the part of the card that answers for it: all the height of the row, a finger needs it. It stands
/// after the words; without any it is beside the title of the files.
fn button(s: &St) -> Option<(RECT, RECT)> {
    let p = |v: i32| (v as f32 * s.scale).round() as i32;
    let (line, row) = if history_h(s) > 0 {
        (9, 0..editor::HISTORY_H)
    } else if files(s) {
        (INPUT_H + 2, INPUT_H..INPUT_H + ROW + PAD)
    } else {
        return None;
    };
    let left = p(words_end());
    Some((RECT { left, top: p(line), right: p(W - PAD - 14), bottom: p(line + 26) }, RECT { left, top: p(row.start), right: p(W), bottom: p(row.end) }))
}

pub(crate) fn line(s: &St) -> Option<RECT> {
    button(s).map(|(line, _)| line)
}

/// Where the title of the files stands.
pub(crate) fn title(s: &St) -> Option<RECT> {
    let p = |v: i32| (v as f32 * s.scale).round() as i32;
    let top = history_h(s) + INPUT_H + 2;
    files(s).then(|| RECT { left: p(PAD + 16), top: p(top), right: p(W / 2), bottom: p(top + 26) })
}

/// The word at a point of their row, which answers over its whole height.
pub(crate) fn word(s: &St, x: i32) -> Option<usize> {
    let n = s.edit.history.len();
    (0..n).find(|&i| { let r = chip(i, n, s.scale); (r.left..r.right).contains(&x) })
}

fn over(s: &St, x: i32, y: i32) -> bool {
    s.menu.is_none() && s.rename.is_none() && button(s).is_some_and(|(_, row)| (row.left..row.right).contains(&x) && (row.top..row.bottom).contains(&y))
}

/// The mouse button went down. What is forgotten does not come back, so only letting go on the same button counts.
pub(crate) fn press(x: i32, y: i32) {
    st(|s| s.edit.armed = over(s, x, y));
}

/// True when the click was the button's.
pub(crate) unsafe fn click(h: HWND, x: i32, y: i32) -> bool {
    let hit = st(|s| std::mem::take(&mut s.edit.armed) && over(s, x, y));
    if hit { clear(h); }
    hit
}

pub(crate) unsafe fn clear(h: HWND) {
    recent::clear();
    st(forget);
    text_changed(h); // an empty box lists the files again: they stay on the card if the disk kept them
}

/// The card opens with the last word in the box. A forgotten word goes from there too, or closing the card would remember it again.
fn forget(s: &mut St) {
    let words = std::mem::take(&mut s.edit.history);
    if words.contains(&String::from_utf16_lossy(&s.text)) {
        s.text.clear();
        s.reset_edit(false);
    }
}

pub(crate) unsafe fn draw(dc: HDC, v: &View) {
    if let Some(r) = v.files {
        text(dc, v.fonts[F_PATH], c_dim(), r, winrust_common::t!("Недавние", "Recent", cs: "Nedávné", ar: "الأخيرة", ja: "最近", pt: "Recentes", zh: "最近打开", es: "Recientes", de: "Zuletzt geöffnet", fr: "Récents", tr: "Son kullanılanlar", tw: "最近開啟", ko: "최근 항목", uk: "Нещодавні", pl: "Ostatnie"), DT_SINGLELINE | DT_VCENTER);
    }
    let Some(r) = v.clear else { return };
    text(dc, v.fonts[F_PATH], c_accent(), r, label(winrust_common::lang!()), DT_SINGLELINE | DT_VCENTER | DT_RIGHT | DT_END_ELLIPSIS);
    if v.history.is_empty() {
        let key = shortcuts::Shortcut::new(shortcuts::MOD_CONTROL | shortcuts::MOD_SHIFT, VK_DELETE as u32).display();
        text(dc, v.fonts[F_HINT], c_faint(), RECT { left: r.left / 2, right: r.left, ..r }, &key, DT_SINGLELINE | DT_VCENTER | DT_RIGHT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(words: &[&str], text: &str, recent: bool) -> St {
        let history = words.iter().map(|w| w.to_string()).collect();
        St { scale: 1.0, text: text.encode_utf16().collect(), recent, results: vec![r"C:\a.txt".into(); 12], edit: editor::Edit { history, ..Default::default() }, ..St::default() }
    }

    #[test]
    fn one_button_stands_where_the_history_is() {
        let top = |s: &St| button(s).map(|(_, row)| row.top);
        assert_eq!(top(&card(&["old"], "", true)), Some(0), "it forgets the files under the text too");
        assert_eq!(top(&card(&["old"], "a", false)), Some(0));
        assert_eq!(top(&card(&[], "", true)), Some(INPUT_H));
        assert_eq!(top(&card(&[], "a", false)), None, "the card shows no history");
        assert_eq!(top(&card(&[], "", false)), None, "there is none");
        assert_eq!(top(&St { run: true, ..card(&["old"], "", false) }), None, "Run has a history of its own");
    }

    #[test]
    fn a_finger_has_room_for_the_button_and_for_every_word() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for n in 0..=6 {
                let s = St { scale, ..card(&["old"; 6][..n], "", true) };
                let p = |v: i32| (v as f32 * scale).round() as i32;
                let (line, row) = button(&s).unwrap();
                assert!(row.bottom - row.top >= p(40) && line.top > row.top && line.bottom < row.bottom, "{scale} {n}");
                assert!(p(history_h(&s)) >= if n == 0 { 0 } else { p(40) });
                for i in 0..n {
                    let r = chip(i, n, scale);
                    assert!(r.right < row.left && r.right - r.left >= p(75), "{scale} {n} {i}");
                    assert_eq!((word(&s, r.left), word(&s, r.right - 1)), (Some(i), Some(i)));
                }
                assert_eq!((word(&s, row.left), word(&s, 0)), (None, None));
                st(|now| *now = s);
                if n == 0 { assert_eq!((row_at(row.bottom - 1), row_at(row.bottom + 1)), (None, Some(0)), "{scale}"); }
                assert!(st(|s| over(s, row.left, row.top) && over(s, row.right - 1, row.bottom - 1) && !over(s, row.left - 1, row.top) && !over(s, row.left, row.bottom)));
                st(|s| *s = St::default());
            }
        }
    }

    #[test]
    fn the_words_keep_their_room_in_every_language() {
        for lang in [
            Lang::En, Lang::Ru, Lang::Ja, Lang::Pt, Lang::Zh, Lang::Cs, Lang::Es, Lang::De, Lang::Fr, Lang::Tr, Lang::ZhTw, Lang::Ko, Lang::Uk, Lang::Ar, Lang::Pl,
        ] {
            assert!((400..W - PAD - 60).contains(&left(lang)) && left(lang) >= 14 + 6 * 80, "{lang:?}: {}", left(lang));
        }
    }

    #[test]
    fn a_forgotten_word_leaves_the_box_and_a_new_text_stays() {
        let after = |text: &str| {
            let mut s = card(&["report", "old"], text, false);
            s.reset_edit(true); // as the card opens
            forget(&mut s);
            assert!(s.edit.history.is_empty());
            String::from_utf16_lossy(&s.text)
        };
        assert_eq!([after("report"), after("old"), after("reports"), after("")], ["", "", "reports", ""]);
    }

    #[test]
    fn only_a_press_and_a_release_on_the_button_count() {
        st(|s| *s = card(&["old"], "a", false));
        let (x, y) = st(|s| button(s).map(|(line, _)| (line.right - 5, line.top + 5))).unwrap();
        let armed = |x, y| { press(x, y); st(|s| s.edit.armed) };
        assert!(armed(x, y));
        assert!(!armed(x, INPUT_H + 60));
        assert!(!unsafe { click(null_mut(), x, y) }, "pressed elsewhere");
        st(|s| s.rename = Some(r"C:\a.txt".into()));
        assert!(!armed(x, y));
        st(|s| (s.rename, s.menu) = (None, Some(MenuSt { len: 1, items: vec![0], x: 0, y: 0, hot: 0, path: String::new(), f: 1.0 })));
        assert!(!armed(x, y), "the click closes the menu");
        assert_eq!(st(|s| s.edit.history.len()), 1);
        st(|s| *s = St::default());
    }

    #[test]
    fn the_files_stay_in_place_until_the_answer_to_the_first_letter_comes() {
        for words in [&[][..], &["old"]] {
            let (empty, typed) = (card(words, "", true), card(words, "a", true));
            assert!(title(&empty).is_some() && title(&typed).is_some());
            assert_eq!(target_height(&empty), target_height(&typed));
            assert_eq!(target_height(&typed) - target_height(&card(words, "a", false)), ROW as f32, "the answer has no title");
        }
    }

    #[test]
    fn the_selected_file_stays_on_a_low_card_when_others_vanish() {
        let mut s = St { results: (0..12).map(|i| format!(r"C:\{i}.txt")).collect(), ..card(&[], "", true) };
        s.card_position(RECT { left: 0, top: 0, right: 1280, bottom: 480 });
        let page = drives::rows(&s);
        assert!(page < MAX_ROWS, "{page}");
        (s.sel, s.top) = (11, 12 - page);
        assert!(take_out(&mut s, &[r"C:\0.txt".into()]));
        assert_eq!((s.sel, s.top), (10, 11 - page));
    }
}
