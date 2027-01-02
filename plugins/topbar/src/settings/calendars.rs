//! Clock settings: the calendars shown by their link (`ics`), each with its own button to take it out.
use super::*;
use crate::ics;

pub(super) fn rows(rows: &mut Vec<Row>) {
    rows.push(head(tr!("topbar.google_and_other_calendars")));
    for (i, (name, state)) in ics::list().into_iter().enumerate() {
        let row = Row::new(name, Kind::Choice(vec![tr!("topbar.delete").to_string()], None), move |_| ics::remove(i));
        rows.push(if state == ics::State::Failed { row.hint(tr!("topbar.calendar_could_not_be_read")) } else { row });
    }
    let editing = FIELD.with_borrow(|f| f.as_ref().filter(|f| f.mode == FieldMode::Calendar).map(|f| (f.line.text.clone(), f.error.clone())));
    rows.push(match editing {
        Some((text, error)) => Row::new(text, Kind::Field, |_| {}).hint(if error.is_empty() { tr!("topbar.enter_save_esc_cancel_2").to_string() } else { error }),
        None => Row::new(tr!("topbar.add_a_calendar_by_its_link"), Kind::Action, |_| {
            ics::refresh(); // one that failed gets another try
            open_field(FieldMode::Calendar, String::new());
        }),
    });
    rows.push(Row::new(tr!("topbar.where_the_calendar_link_is"), Kind::Note, |_| {}));
}
