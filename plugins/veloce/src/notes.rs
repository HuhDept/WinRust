//! The notifications module: a bell with the count on the bar, and a flyout listing what Windows' notification center
//! keeps (newest first) with a dismiss button on each and "Clear all". Pure and tested; reading Windows' list is in
//! `notif.rs`.

use crate::flyout::{Metrics, frame, text};
use crate::layout::Bounds;
use crate::scene::{Action, Align, Font, Item, Paint, Scene, Weight};

pub const BELL_GLYPH: char = '\u{EA8F}';
const CLOSE_GLYPH: char = '\u{E711}';

/// The most notifications the flyout lists.
pub const MAX_NOTES: usize = 6;

/// One notification.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub text: String,
}

/// One line out of a toast's text elements: title and body, line breaks and runs of spaces made single spaces.
pub fn one_line(parts: &[String]) -> String {
    parts.iter().flat_map(|p| p.split_whitespace()).collect::<Vec<_>>().join(" ")
}

/// What the flyout shows besides the notes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotesView {
    /// None: Windows does not let veloce read them (the flyout says how to allow it).
    pub notes: Option<Vec<Note>>,
    pub title: String,
    pub clear_label: String,
    pub empty_label: String,
    pub denied_label: String,
    /// "and 3 more"
    pub more_label: String,
}

/// The "and N more" count under the list.
pub fn hidden_count(total: usize) -> usize {
    total.saturating_sub(MAX_NOTES)
}

pub fn notes_scene(v: &NotesView, m: &Metrics, hover: Option<Action>) -> Scene {
    let s = m.scale;
    let pad = (14.0 * s).round();
    let width = (360.0 * s).round();
    let inner = width - 2.0 * pad;
    let head_h = (30.0 * s).round();
    let row_h = (56.0 * s).round();
    let gap = (6.0 * s).round();
    let r = (m.radius * 0.6).round();
    let small = (m.font_px * 0.9).round();
    let mut items = Vec::new();
    let mut hits = Vec::new();
    let mut y = pad;

    let hb = Bounds { x: pad, y, w: inner, h: head_h };
    items.push(text(hb, &v.title, m.font_px, Weight::Bold, Align::Start, Paint::Primary));
    let notes = v.notes.as_deref().unwrap_or(&[]);
    if !notes.is_empty() {
        let cw = (96.0 * s).round();
        let cb = Bounds { x: hb.right() - cw, w: cw, ..hb };
        if hover == Some(Action::ClearNotes) {
            items.push(Item::Fill { bounds: cb, radius: r, paint: Paint::Hover, alpha: 1.0 });
        }
        items.push(text(cb, &v.clear_label, small, Weight::Regular, Align::Center, Paint::Accent));
        hits.push((cb, Action::ClearNotes));
    }
    y += head_h + gap;

    match &v.notes {
        None => {
            let b = Bounds { x: pad, y, w: inner, h: row_h };
            let a = Action::NotesAccess;
            items.push(Item::Fill { bounds: b, radius: r, paint: if hover == Some(a) { Paint::Active } else { Paint::Hover }, alpha: 1.0 });
            let tb = Bounds { x: b.x + pad, w: b.w - 2.0 * pad, ..b };
            items.push(text(tb, &v.denied_label, small, Weight::Regular, Align::Start, Paint::Primary));
            hits.push((b, a));
            y += row_h;
        }
        Some(list) if list.is_empty() => {
            let b = Bounds { x: pad, y, w: inner, h: row_h };
            items.push(text(b, &v.empty_label, m.font_px, Weight::Regular, Align::Center, Paint::Muted));
            y += row_h;
        }
        Some(list) => {
            for (i, n) in list.iter().take(MAX_NOTES).enumerate() {
                let b = Bounds { x: pad, y, w: inner, h: row_h };
                let row_hover = matches!(hover, Some(Action::Note(k) | Action::DismissNote(k)) if k == i);
                items.push(Item::Fill { bounds: b, radius: r, paint: if row_hover { Paint::Active } else { Paint::Hover }, alpha: 1.0 });
                let xw = (28.0 * s).round();
                let xb = Bounds { x: b.right() - xw - gap, y: b.y + (b.h - xw) / 2.0, w: xw, h: xw };
                let tx = b.x + (12.0 * s).round();
                let tw = xb.x - tx - gap;
                let half = (b.h / 2.0).round();
                let ab = Bounds { x: tx, y: b.y + (4.0 * s).round(), w: tw, h: half - (4.0 * s).round() };
                items.push(text(ab, &n.app, small, Weight::Bold, Align::Start, Paint::Muted));
                let nb = Bounds { x: tx, y: b.y + half, w: tw, h: half - (6.0 * s).round() };
                items.push(text(nb, &n.text, m.font_px, Weight::Regular, Align::Start, Paint::Primary));
                if row_hover {
                    if hover == Some(Action::DismissNote(i)) {
                        items.push(Item::Fill { bounds: xb, radius: xw / 2.0, paint: Paint::Hover, alpha: 1.0 });
                    }
                    items.push(Item::Text { bounds: xb, text: CLOSE_GLYPH.to_string(), font: Font::Icons, size_px: small, weight: Weight::Regular,
                        align: Align::Center, paint: Paint::Primary });
                }
                // The dismiss button first: the first hit wins.
                hits.push((xb, Action::DismissNote(i)));
                hits.push((b, Action::Note(i)));
                y += row_h + gap;
            }
            y -= gap;
            if hidden_count(list.len()) > 0 {
                let b = Bounds { x: pad, y: y + gap, w: inner, h: head_h };
                items.push(text(b, &v.more_label, small, Weight::Regular, Align::Center, Paint::Muted));
                y += gap + head_h;
            }
        }
    }
    y += pad;

    let mut sc = Scene { width, height: y, ..Default::default() };
    frame(&mut sc, m);
    sc.items.extend(items);
    sc.hits = hits;
    sc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m() -> Metrics {
        Metrics { scale: 1.0, font_px: 14.0, radius: 10.0, border_px: 1.0 }
    }

    fn view(notes: Option<Vec<Note>>) -> NotesView {
        NotesView {
            notes,
            title: "Notifications".into(),
            clear_label: "Clear all".into(),
            empty_label: "No notifications".into(),
            denied_label: "Allow access".into(),
            more_label: "and more".into(),
        }
    }

    fn note(id: u32) -> Note {
        Note { id, app: "Mail".into(), text: format!("message {id}") }
    }

    #[test]
    fn toast_lines_become_one() {
        assert_eq!(one_line(&["Title".into(), "two\r\n lines".into(), String::new()]), "Title two lines");
    }

    #[test]
    fn the_dismiss_button_wins_over_its_row() {
        let sc = notes_scene(&view(Some(vec![note(1), note(2)])), &m(), None);
        let (xb, _) = sc.hits.iter().find(|(_, a)| *a == Action::DismissNote(1)).unwrap();
        assert_eq!(sc.hit(xb.x + xb.w / 2.0, xb.y + xb.h / 2.0), Some(Action::DismissNote(1)));
        let (rb, _) = sc.hits.iter().find(|(_, a)| *a == Action::Note(1)).unwrap();
        assert_eq!(sc.hit(rb.x + 20.0, rb.y + rb.h / 2.0), Some(Action::Note(1)));
        assert!(sc.hits.iter().any(|(_, a)| *a == Action::ClearNotes));
        assert!(sc.texts().contains(&"message 2"));
    }

    #[test]
    fn empty_denied_and_overflowing_lists() {
        let empty = notes_scene(&view(Some(vec![])), &m(), None);
        assert!(empty.texts().contains(&"No notifications"));
        assert!(empty.hits.is_empty());
        let denied = notes_scene(&view(None), &m(), None);
        assert_eq!(denied.hits.iter().map(|(_, a)| *a).collect::<Vec<_>>(), [Action::NotesAccess]);
        let many: Vec<Note> = (0..9).map(note).collect();
        let sc = notes_scene(&view(Some(many)), &m(), None);
        assert_eq!(sc.hits.iter().filter(|(_, a)| matches!(a, Action::Note(_))).count(), MAX_NOTES);
        assert!(sc.texts().contains(&"and more"));
        assert_eq!(hidden_count(9), 3);
        assert_eq!(hidden_count(2), 0);
    }
}
