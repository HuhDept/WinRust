//! The Bluetooth picker uses the page's normal rows, keyboard navigation and Back button.
use super::*;

pub(super) fn find_row() -> Row {
    let label = tr!("rust_settings.find_devices");
    let hint = tr!("rust_settings.put_the_device_in_pairing_mode_first");
    Row::Hint(Box::new(Row::Item(label.into(), String::new(), Cmd::BtScan)), hint.into())
}

pub(super) fn rows(s: &bt::State, radio: Row) -> Vec<Row> {
    use bt::Search;
    let title = tr!("rust_settings.nearby_devices");
    let mut rows = vec![Row::Header(title.into())];
    if s.bt != Some(true) {
        let hint = tr!("rust_settings.turn_on_bluetooth_to_find_devices");
        rows.push(Row::Hint(Box::new(radio), hint.into()));
        return rows;
    }
    if let Some(d) = s.nearby.iter().find(|d| s.doing(&d.id) == Some(bt::Doing::Pairing)) {
        rows.push(Row::State(d.name.clone(), super::devices::doing_text(bt::Doing::Pairing).into(), Tone::Todo));
        return rows;
    }
    let mut nearby = bt::unpaired(&s.nearby, &s.paired).peekable();
    let action = if matches!(s.search, Search::Running | Search::Waiting) {
        let looking = tr!("rust_settings.searching_for_devices");
        let stop = tr!("rust_settings.stop");
        Row::Item(looking.into(), stop.into(), Cmd::BtStop)
    } else {
        let retry = tr!("rust_settings.search_again");
        let status = match s.search {
            Search::Incomplete => tr!("rust_settings.search_incomplete"),
            Search::Ended if nearby.peek().is_none() => tr!("rust_settings.no_devices_found"),
            _ => "",
        };
        Row::Item(retry.into(), status.into(), Cmd::BtScan)
    };
    let hint = tr!("rust_settings.dualsense_unplug_usb_and_hold_create_ps");
    rows.push(Row::Hint(Box::new(action), hint.into()));
    let pair = tr!("rust_settings.pair");
    rows.extend(nearby.map(|d| Row::Item(d.name.clone(), pair.into(), Cmd::BtPair(d.id.clone()))));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_is_visible_before_the_first_result_and_only_offers_unpaired_devices() {
        let mut s = bt::State::default();
        s.bt = Some(true);
        s.search = bt::Search::Running;
        let view = |s: &bt::State| rows(s, Row::Switch("Bluetooth".into(), bt_on, Op::Bt));
        assert!(matches!(&view(&s)[1], Row::Hint(row, _) if matches!(**row, Row::Item(_, _, Cmd::BtStop))));
        let dev = |id: &str| bt::Dev { id: id.into(), name: "Wireless Controller".into(), ..Default::default() };
        s.nearby = vec![dev("old"), dev("new")];
        s.paired.push(dev("old"));
        let v = view(&s);
        assert!(matches!(&v[2..], [Row::Item(_, _, Cmd::BtPair(id))] if id == "new"));
        s.nearby.clear();
        s.search = bt::Search::Ended;
        let retry = |s: &bt::State| match &view(s)[1] {
            Row::Hint(row, _) => match row.as_ref() { Row::Item(_, label, Cmd::BtScan) => label.clone(), _ => panic!() },
            _ => panic!(),
        };
        let empty = retry(&s);
        s.search = bt::Search::Incomplete;
        assert_ne!(retry(&s), empty, "a failed scan is not an empty room");
        s.bt = Some(false);
        assert!(matches!(&view(&s)[1], Row::Hint(row, _) if matches!(**row, Row::Switch(_, _, Op::Bt))));
    }
}
