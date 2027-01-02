//! The values of the rows on screen, kept between frames, and how rows group into cards.

use super::*;
use std::{collections::HashMap, rc::Rc};

/// A row's value as it was last read.
#[derive(Clone, PartialEq)]
pub(super) enum Value {
    Text(Rc<str>),
    Switch(Option<bool>),
    Level(Option<f32>),
    Kelvin(Option<u32>),
}

thread_local! {
    /// The values of the rows on screen by row: a frame of a hover or a scroll must not ask the audio service, the display
    /// driver and the registry again.
    static VALUES: RefCell<HashMap<usize, Value>> = RefCell::new(HashMap::new());
}

/// Something may have changed: the next paint reads the rows' values again.
pub(crate) fn stale() {
    super::paint::forget_frame();
    VALUES.with_borrow_mut(HashMap::clear);
    security::stale();
    audio::forget();
}

/// Where the live value of a row comes from.
#[derive(Clone, Copy)]
enum Source {
    Toggle { key: &'static str, name: &'static str, on_when: u32, default: u32 },
    Switch(fn() -> Option<bool>),
    Text(fn() -> String),
    AppOut(u32),
    MixerDev(u64),
    Level(Dial),
}

impl Source {
    fn of(row: &Row) -> Option<Source> {
        Some(match row {
            Row::Hint(inner, _) => return Source::of(inner),
            Row::Reveal(_, _, inner) => return Source::of(inner),
            Row::Toggle { key, name, on_when, default, .. } => Source::Toggle { key, name, on_when: *on_when, default: *default },
            Row::Switch(_, read, _) => Source::Switch(*read),
            Row::Cycle(_, _, Op::AppOut(pid)) => Source::AppOut(*pid),
            Row::Cycle(_, _, Op::MixerDev(k)) => Source::MixerDev(*k),
            Row::Cycle(_, read, _) => Source::Text(*read),
            Row::Slider(_, dial, _) => Source::Level(*dial),
            _ => return None,
        })
    }

    fn read(self) -> Value {
        match self {
            Source::Toggle { key, name, on_when, default } => Value::Switch(Some(is_on(sys::dword(HKEY_CURRENT_USER, key, name), on_when, default))),
            Source::Switch(read) => Value::Switch(read()),
            Source::Text(read) => Value::Text(read().into()),
            Source::AppOut(pid) => Value::Text(audio::app_out::text(pid).into()),
            Source::MixerDev(k) => Value::Text(topbar_opts::mixer::text(k).into()),
            Source::Level(Dial::Night) => Value::Kelvin(winrust_common::night_light::temperature()),
            Source::Level(dial) => Value::Level(dial.level()),
        }
    }
}

/// Reads the values on screen again: whether each is still what was painted. `rows`: the page's rows as just read.
pub(super) fn shown_values_hold(rows: Option<&[Row]>) -> bool {
    audio::forget();
    let shown: Vec<(usize, Value)> = VALUES.with_borrow(|m| m.iter().map(|(&i, v)| (i, v.clone())).collect());
    // read outside the borrows: a COM call can run the window procedure
    let sources: Vec<_> = APP.with_borrow(|a| {
        let rows = rows.unwrap_or_else(|| a.pages.get(a.page).map_or(&[], |p| &p.rows));
        shown.iter().map(|&(i, _)| rows.get(i).and_then(Source::of)).collect()
    });
    shown.iter().zip(sources).all(|((_, old), source)| source.is_some_and(|s| s.read() == *old))
}

/// The value of row `i` as it is drawn.
pub(super) fn value(i: usize, row: &Row) -> Option<Value> {
    if let Some(v) = VALUES.with_borrow(|m| m.get(&i).cloned()) {
        return Some(v);
    }
    let v = Source::of(row)?.read(); // outside the borrow: a COM call can run the window procedure
    VALUES.with_borrow_mut(|m| m.insert(i, v.clone()));
    Some(v)
}

pub(super) fn value_text(i: usize, row: &Row) -> Rc<str> {
    match value(i, row) {
        Some(Value::Text(s)) => s,
        _ => "".into(),
    }
}

pub(super) fn value_switch(i: usize, row: &Row) -> Option<bool> {
    match value(i, row) {
        Some(Value::Switch(v)) => v,
        _ => None,
    }
}

/// The groups of a page's rows as (first, end): each starts at a header (the first one may have none).
pub(super) fn groups(heads: &[bool]) -> Vec<(usize, usize)> {
    let starts: Vec<usize> = (0..heads.len()).filter(|&i| i == 0 || heads[i]).collect();
    starts.iter().enumerate().map(|(k, &s)| (s, starts.get(k + 1).copied().unwrap_or(heads.len()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_in_one_group_that_starts_at_its_header() {
        assert_eq!(groups(&[true, false, false, true, false]), [(0, 3), (3, 5)]);
        assert_eq!(groups(&[false, false, true]), [(0, 2), (2, 3)]);
        assert!(groups(&[]).is_empty());
    }

    #[test]
    fn a_changed_value_on_screen_is_noticed() {
        thread_local! { static LEVEL: std::cell::Cell<u32> = const { std::cell::Cell::new(1) }; }
        let rows = [Row::Header("h".into()), Row::Hint(Box::new(Row::Cycle("a".into(), || LEVEL.get().to_string(), Op::Nop)), "hint".into())];
        VALUES.with_borrow_mut(HashMap::clear);
        assert_eq!(&*value_text(1, &rows[1]), "1");
        assert!(shown_values_hold(Some(&rows)));
        LEVEL.set(2);
        assert_eq!(&*value_text(1, &rows[1]), "1", "kept between frames");
        assert!(!shown_values_hold(Some(&rows)));
        assert!(!shown_values_hold(Some(&rows[..1])), "the row is gone");
    }
}
