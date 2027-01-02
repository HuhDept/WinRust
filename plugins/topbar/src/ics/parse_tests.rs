use super::*;

/// The events of a file with `body` in it that touch 2026, on a PC in UTC+1 without daylight saving.
fn events(body: &str) -> Vec<String> {
    let text = format!("BEGIN:VCALENDAR\r\nX-WR-CALNAME:Work\\, mine\r\n{}\r\nEND:VCALENDAR\r\n", body.replace('\n', "\r\n"));
    let (name, v) = calendar(&text, day_number((2026, 1, 1)), day_number((2026, 12, 31)), &|t| t + 60).unwrap();
    assert_eq!(name, "Work, mine");
    v.into_iter().map(|e| {
        let (_, m, d) = crate::ics::date_of(e.first);
        let to = if e.last > e.first { format!("+{}", e.last - e.first) } else { String::new() };
        format!("{m}-{d}{to} {} {}", e.minute.map_or("all".into(), |t| format!("{}:{:02}", t / 60, t % 60)), e.title)
    }).collect()
}

fn event(body: &str) -> Vec<String> { events(&format!("BEGIN:VEVENT\n{body}\nEND:VEVENT")) }

const BERLIN: &str = "BEGIN:VTIMEZONE\nTZID:Europe/Berlin\nBEGIN:DAYLIGHT\nTZOFFSETFROM:+0100\nTZOFFSETTO:+0200\nDTSTART:19700329T020000\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\nEND:DAYLIGHT\nBEGIN:STANDARD\nTZOFFSETFROM:+0200\nTZOFFSETTO:+0100\nDTSTART:19701025T030000\nRRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU\nEND:STANDARD\nEND:VTIMEZONE\n";

#[test]
fn single_events() {
    assert_eq!(event("DTSTART:20260105T083000Z\nDTEND:20260105T093000Z\nSUMMARY:Call\\, then lun\n ch"), ["1-5 9:30 Call, then lunch"]);
    assert_eq!(event("DTSTART:20260105T233000Z\nSUMMARY:Late"), ["1-6 0:30 Late"], "another day here");
    assert_eq!(event("DTSTART;VALUE=DATE:20260105\nDTEND;VALUE=DATE:20260108\nSUMMARY:Trip"), ["1-5+2 all Trip"], "the end is not with it");
    assert_eq!(event("DTSTART;VALUE=DATE:20260105\nSUMMARY:Day"), ["1-5 all Day"]);
    assert_eq!(event("DTSTART:20260105T220000\nDURATION:PT2H\nSUMMARY:To midnight"), ["1-5 22:00 To midnight"]);
    assert_eq!(event("DTSTART:20260105T220000\nDURATION:P1DT3H\nSUMMARY:Long"), ["1-5+2 22:00 Long"]);
    assert_eq!(event("DTSTART:20251231T220000\nDURATION:PT4H\nSUMMARY:New year"), ["12-31+1 22:00 New year"], "began before the span");
    assert_eq!(event("DTSTART:20260105T080000"), ["1-5 8:00 …"]);
}

#[test]
fn what_is_cancelled_broken_or_an_alarm_is_left_out() {
    assert!(event("DTSTART:20260105T080000Z\nSTATUS:CANCELLED\nSUMMARY:x").is_empty());
    assert!(event("SUMMARY:no start").is_empty());
    assert!(event("DTSTART:2026é105T080000Z").is_empty() && event("DTSTART:20261305").is_empty());
    assert_eq!(event("DTSTART:20260105T080000\nSUMMARY:Real\nBEGIN:VALARM\nSUMMARY:Alarm\nEND:VALARM"), ["1-5 8:00 Real"]);
    assert!(calendar("<html>Sign in</html>", 0, 1, &|t| t).is_none());
    assert!(calendar("", 0, 1, &|t| t).is_none());
}

#[test]
fn a_repeating_event_follows_the_clock_of_its_zone() {
    // 9:00 in Berlin is 8:00 UTC in winter and 7:00 in summer; this PC stays at UTC+1
    let v = events(&format!("{BERLIN}BEGIN:VEVENT\nDTSTART;TZID=Europe/Berlin:20260316T090000\nRRULE:FREQ=WEEKLY;COUNT=3\nSUMMARY:Team\nEND:VEVENT"));
    assert_eq!(v, ["3-16 9:00 Team", "3-23 9:00 Team", "3-30 8:00 Team"]);
}

#[test]
fn days_taken_out_moved_and_cancelled() {
    let v = events("BEGIN:VEVENT\nUID:a\nDTSTART:20260105T080000Z\nRRULE:FREQ=DAILY;UNTIL=20260109T080000Z\nEXDATE:20260106T080000Z\nSUMMARY:Run\nEND:VEVENT\n\
        BEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20260107T080000Z\nDTSTART:20260107T100000Z\nSUMMARY:Run later\nEND:VEVENT\n\
        BEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20260108T080000Z\nDTSTART:20260108T080000Z\nSTATUS:CANCELLED\nEND:VEVENT");
    assert_eq!(v, ["1-5 9:00 Run", "1-9 9:00 Run", "1-7 11:00 Run later"]);
}

#[test]
fn rules_end_on_their_last_day() {
    assert_eq!(event("DTSTART;VALUE=DATE:20260105\nRRULE:FREQ=DAILY;UNTIL=20260106\nSUMMARY:x"), ["1-5 all x", "1-6 all x"]);
    assert_eq!(event("DTSTART:20260105T080000\nRRULE:FREQ=DAILY;UNTIL=20260106\nSUMMARY:x").len(), 2);
    // the birthday of somebody born long ago, and a rule that is not known
    assert_eq!(event("DTSTART;VALUE=DATE:19500704\nRRULE:FREQ=YEARLY\nSUMMARY:Birthday"), ["7-4 all Birthday"]);
    assert_eq!(event("DTSTART:20260105T080000\nRRULE:FREQ=HOURLY\nSUMMARY:x"), ["1-5 8:00 x"]);
}
