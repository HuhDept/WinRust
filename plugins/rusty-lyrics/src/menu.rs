//! The menu of the right mouse button on the text.
use crate::bar::Area;
use crate::options;
use crate::popup::{self, Row};
use crate::settings::Settings;

/// What the user picked.
pub enum Picked {
    Set(&'static str, String), // `key = word` for the file
    Customize,
    Author,
}

fn row(text: impl Into<String>, id: usize) -> Row {
    Row { text: text.into(), id, ..Default::default() }
}

/// The rows, and what each of their ids is (from 1).
fn rows(set: &Settings) -> (Vec<Row>, Vec<Picked>) {
    let (mut rows, mut picks) = (vec![], vec![]);
    let mut add = |p| {
        picks.push(p);
        picks.len()
    };
    for o in options::all(set).into_iter().flat_map(|g| g.1).filter(|o| o.menu) {
        let key = o.key;
        if o.picks.is_empty() {
            rows.push(Row { on: o.on, ..row(o.name, add(Picked::Set(key, o.other().into()))) });
        } else {
            let sub = o.picks.into_iter().map(|p| Row { on: p.on, ..row(p.name, add(Picked::Set(key, p.word))) }).collect();
            rows.push(Row { sub, ..row(o.name, 0) });
        }
    }
    rows.push(Row::default());
    rows.push(row(tr!("rusty_lyrics.customize"), add(Picked::Customize)));
    rows.push(Row::default());
    let by = trf!("rusty_lyrics.rusty_lyrics_by_mindus1", env!("CARGO_PKG_VERSION"));
    rows.push(Row { dim: true, ..row(by, add(Picked::Author)) });
    (rows, picks)
}

/// Opens the menu over the text (`of`: its place on the bar) and waits for the user.
pub fn ask(set: &Settings, of: Area, dpi: i32) -> Option<Picked> {
    let (rows, picks) = rows(set);
    let id = popup::ask(rows, of, dpi, false)?;
    picks.into_iter().nth(id - 1)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn picture(set: &Settings, dpi: i32) -> crate::draw::Canvas {
        popup::picture(rows(set).0, dpi, 1)
    }
    use crate::settings::tests::FIRST;

    #[test]
    fn every_row_does_what_it_says() {
        let (rows, picks) = rows(&FIRST);
        let ids: Vec<usize> = rows.iter().flat_map(|r| std::iter::once(r.id).chain(r.sub.iter().map(|s| s.id))).filter(|&id| id > 0).collect();
        assert_eq!(ids, (1..=picks.len()).collect::<Vec<_>>());
        for r in &rows { assert_eq!(r.id == 0, r.text.is_empty() || !r.sub.is_empty(), "{}", r.text); }
        assert_eq!(rows.iter().map(|r| r.sub.len()).collect::<Vec<_>>(), [3, 4, 0, 0, 3, 0, 0, 0, 0]);
        let last = rows.last().unwrap();
        assert!(last.dim && last.text.contains(env!("CARGO_PKG_VERSION")) && last.text.contains("Mindus1"));
    }
}
