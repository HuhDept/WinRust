//! Status icons describe the value below the card title, independently of its navigation icon.
use super::*;

pub(super) fn network(net: Option<&state::Net>, t: &Theme) -> (&'static str, String, u32) {
    match net {
        Some(n) => {
            let (glyph, kind) = if n.wifi { ("\u{E701}", "Wi-Fi") } else { ("\u{E839}", "Ethernet") };
            let color = if n.good { t.online.unwrap_or(t.good) } else { t.warn };
            (glyph, format!("{kind}: {}", n.name), color)
        }
        None => ("\u{EB55}", tr!("rust_settings.not_connected").into(), t.dim),
    }
}

pub(super) fn bluetooth(bt: &bt::State, t: &Theme) -> (&'static str, String, Option<u32>) {
    let on: Vec<&str> = bt.paired.iter().filter(|d| d.connected).map(|d| d.name.as_str()).collect();
    let s = match bt.bt {
        None => tr!("rust_settings.no_adapter").into(),
        Some(true) if !on.is_empty() => on.join(", "),
        Some(b) => security::on_label(b),
    };
    (ICONS[BT_PAGE].0, format!("Bluetooth: {s}"), bt.bt.filter(|_| t.themed).map(|enabled| if enabled { t.good } else { t.dim }))
}

pub(super) fn update(wu: &wu::State, checked: Option<&str>) -> (&'static str, String, bool) {
    let current = wu.busy.is_none() && wu.found.as_ref().is_some_and(|f| wu::available(f) == 0);
    let (glyph, text) = match (&wu.busy, &wu.found, checked) {
        (None, None, Some(day)) => ("\u{E787}", trf!("rust_settings.last_checked", day)),
        _ if current => ("\u{E73E}", wu_status(wu)),
        (None, Some(_), _) => ("\u{E896}", wu_status(wu)),
        _ => ("\u{E823}", wu_status(wu)),
    };
    (glyph, text, current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_status_uses_the_calendar_only_for_a_date_and_never_repeats_the_heading() {
        let mut wu = wu::State::default();
        let date = "2026-12-29";
        let (calendar, text, _) = update(&wu, Some(date));
        assert!(text.contains(date));
        assert_eq!(calendar, "\u{E787}");
        let unchecked = update(&wu, None).0;
        wu.busy = Some("checking".into());
        let busy = update(&wu, Some(date)).0;
        wu.busy = None;
        wu.found = Some(Vec::new());
        let (done, _, current) = update(&wu, Some(date));
        assert!(current);
        assert_eq!(done, "\u{E73E}");
        wu.found = Some(vec![wu::Found { id: "1".into(), title: "Update".into(), optional: false, driver: false }]);
        let (available, _, current) = update(&wu, Some(date));
        assert!(!current);
        assert_eq!(available, "\u{E896}");
        assert_ne!(calendar, ICONS[WU_PAGE].0);
        for glyph in [unchecked, busy, done, available] {
            assert_ne!(glyph, calendar);
            assert_ne!(glyph, ICONS[WU_PAGE].0);
        }
    }

    #[test]
    fn connection_icons_distinguish_the_link_from_the_network_heading() {
        let t = theme();
        let mut net = state::Net::default();
        let offline = network(None, &t).0;
        let cable = network(Some(&net), &t).0;
        net.wifi = true;
        let wifi = network(Some(&net), &t).0;
        let icons = [ICONS[NET_PAGE].0, offline, cable, wifi, bluetooth(&bt::State::default(), &t).0];
        for (i, glyph) in icons.iter().enumerate() {
            assert!(!icons[..i].contains(glyph));
        }
    }
}
