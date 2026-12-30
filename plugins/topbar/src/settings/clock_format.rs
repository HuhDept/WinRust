use super::*;

#[derive(Clone, Copy, Default, PartialEq)]
struct Format {
    hour: u8,
    date: u8,
    seconds: bool,
    weekday: bool,
    inline: bool,
    date_first: bool,
    week: bool,
}

const FILE: &str = "bar-clock.txt";

thread_local! {
    static CURRENT: Cell<Format> = Cell::new(load());
}

fn path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join(FILE))
}

fn load() -> Format {
    let raw = path().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
    match raw.as_slice() {
        [1, hour @ (0 | 12 | 24), date @ 0..=3, flags @ 0..=31] => Format {
            hour: *hour, date: *date, seconds: flags & 1 != 0, weekday: flags & 2 != 0,
            inline: flags & 4 != 0, date_first: flags & 8 != 0, week: flags & 16 != 0,
        },
        _ => Format::default(),
    }
}

fn save(f: Format) {
    let flags = f.seconds as u8 | (f.weekday as u8) << 1 | (f.inline as u8) << 2 | (f.date_first as u8) << 3 | (f.week as u8) << 4;
    let path = path();
    if path.is_none_or(|p| winrust_common::user_fs::write(p, [1, f.hour, f.date, flags]).is_err()) {
        unsafe { MessageBoxW(WIN.get(), wide(tr!("topbar.could_not_save")).as_ptr(), wide(label()).as_ptr(), MB_ICONERROR); }
        return;
    }
    CURRENT.set(f);
    unsafe { relook(false); second::invalidate(); }
}

pub(crate) fn reload() -> bool {
    let next = load();
    CURRENT.replace(next) != next
}

pub(super) fn reset() {
    if CURRENT.get() != Format::default() { save(Format::default()); }
}

fn localized(t: &SYSTEMTIME, pattern: &str, date: bool) -> String {
    let mut buf = [0u16; 80];
    let pattern = wide(pattern);
    let n = unsafe {
        let format = if date { GetDateFormatW } else { GetTimeFormatW };
        format(0x0400, 0, t, pattern.as_ptr(), buf.as_mut_ptr(), buf.len() as i32)
    };
    String::from_utf16_lossy(&buf[..n.saturating_sub(1).max(0) as usize])
}

/// "W52", short enough for the bar, as the user's language writes it.
pub(crate) fn week_label(n: i32) -> String {
    trf!("topbar.w", n = n)
}

fn week_of(t: &SYSTEMTIME) -> i32 {
    crate::week::number(t.wYear.into(), t.wMonth.into(), t.wDay.into(), week_rule())
}

/// The week number of the day the clock shows, when the clock is set to show it.
pub(crate) fn week(t: &SYSTEMTIME) -> Option<i32> {
    CURRENT.get().week.then(|| week_of(t))
}

pub(crate) fn shows_week() -> bool { CURRENT.get().week }

impl Format {
    fn time(self, t: &SYSTEMTIME, mut time: String) -> String {
        if self.hour == 12 {
            time = localized(t, if self.seconds { "hh:mm:ss tt" } else { "hh:mm tt" }, false);
        } else if self.hour == 24 {
            time = format!("{:02}:{:02}", t.wHour, t.wMinute);
            if self.seconds { time.push_str(&format!(":{:02}", t.wSecond)); }
        }
        time
    }

    fn render(self, t: &SYSTEMTIME, (time, mut date): (String, String)) -> (String, String) {
        let (y, m, d) = (t.wYear, t.wMonth, t.wDay);
        let mut time = self.time(t, time);
        date = match self.date {
            1 => format!("{y:04}-{m:02}-{d:02}"),
            2 => format!("{d:02}/{m:02}/{y:04}"),
            3 => format!("{}/{m:02}/{d:02}", if y > 1911 { y - 1911 } else { y }),
            _ => date,
        };
        if self.weekday { date.push_str(&format!(" {}", localized(t, "ddd", true))); }
        if self.week { date.push_str(&format!(" {}", week_label(week_of(t)))); }
        if self.date_first { std::mem::swap(&mut time, &mut date); }
        if self.inline { return (format!("{time}  {date}"), String::new()); }
        (time, date)
    }
}

pub(crate) fn render_with_auto_inline(t: &SYSTEMTIME, original: (String, String), side: bool, auto_inline: bool) -> (String, String) {
    let f = CURRENT.get();
    let rendered = Format { week: f.week && !side, ..f }.render(t, original);
    if auto_inline && !f.inline {
        (rendered.0, String::new())
    } else {
        rendered
    }
}

#[cfg(test)]
pub(crate) fn render(t: &SYSTEMTIME, original: (String, String), side: bool) -> (String, String) {
    render_with_auto_inline(t, original, side, false)
}

/// The clock label alone, independent of the taskbar's date order or single-line layout.
pub(crate) fn render_time(t: &SYSTEMTIME, original: String) -> String {
    CURRENT.get().time(t, original)
}

// The width reservation follows the displayed format, not the live digits.
pub(crate) fn width_key_with_auto_inline(auto_inline: bool) -> [u8; 3] {
    let f = CURRENT.get();
    let inline = f.inline || auto_inline;
    [f.hour, f.date, f.seconds as u8 | (f.weekday as u8) << 1 | (inline as u8) << 2 | (f.date_first as u8) << 3 | (f.week as u8) << 4]
}
/// Whether the clock is set to "One line".
pub(crate) fn one_line() -> bool {
    CURRENT.get().inline
}

pub(crate) fn custom() -> bool { CURRENT.get() != Format::default() }

pub(crate) fn custom_time() -> bool { CURRENT.get().hour != 0 }

pub(crate) fn hour_mode() -> u8 { CURRENT.get().hour }

pub(crate) fn toggle_seconds() {
    let f = CURRENT.get();
    save(Format { seconds: !f.seconds, ..f });
}

pub(crate) fn seconds() -> bool {
    if custom_time() { CURRENT.get().seconds } else { SHOW_SECONDS.get() }
}

pub(super) fn label() -> &'static str {
    tr!("topbar.clock")
}

pub(super) fn rows() -> Vec<Row> {
    let f = CURRENT.get();
    let system = tr!("topbar.system_default_2");
    let (a, b) = unsafe { clock_texts() };
    let hidden = crate::opt(Opt::NoClock) != 0;
    let preview = if hidden { tr!("topbar.clock_hidden_on_the_taskbar").into() } else if b.is_empty() { a } else { format!("{a}\n{b}") };
    let mut rows = vec![
        head(tr!("topbar.preview")),
        Row::new(preview, Kind::Note, |_| {}),
        toggle(tr!("topbar.show_clock_on_the_taskbar"), !hidden, || {
            flip(Opt::NoClock);
            unsafe { relook(true); }
        }),
        choice(tr!("topbar.time"), &[(0, system.into()), (12, "12 h".into()), (24, "24 h".into())], f.hour,
            move |hour| save(Format { hour, ..f })),
        choice(tr!("topbar.date"), &[(0, system.into()), (1, "Y-M-D".into()), (2, "D/M/Y".into()), (3, tr!("topbar.roc_minguo").into())], f.date,
            move |date| save(Format { date, ..f })),
    ];
    if f.hour != 0 {
        rows.push(toggle(tr!("topbar.seconds"), f.seconds, move || save(Format { seconds: !f.seconds, ..f })));
    }
    rows.extend([
        toggle(tr!("topbar.weekday"), f.weekday, move || save(Format { weekday: !f.weekday, ..f })),
        toggle(tr!("topbar.week_number"), f.week, move || save(Format { week: !f.week, ..f })),
        toggle(tr!("topbar.date_first"), f.date_first, move || save(Format { date_first: !f.date_first, ..f })),
        toggle(tr!("topbar.single_line"), f.inline, move || save(Format { inline: !f.inline, ..f })),
        head(tr!("topbar.calendar")),
        toggle(tr!("topbar.live_clock_with_seconds_in_calendar"), crate::opt(Opt::CalClock) != 0, || flip(Opt::CalClock)),
        toggle(tr!("topbar.hide_reminders_in_calendar"), crate::opt(Opt::CalNoReminders) != 0, || flip(Opt::CalNoReminders)),
        toggle(tr!("topbar.hide_notifications_in_calendar"), crate::opt(Opt::CalNoNotifs) != 0, || flip(Opt::CalNoNotifs)),
        toggle(tr!("topbar.months_glide_in_the_calendar"), opt(Opt::CalJump) == 0, || flip(Opt::CalJump)),
    ]);
    rows
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_custom_clock_formats_fit_at_different_text_sizes() {
        use crate::second::clock_width::natural_reserve;
        // Exercise the actual custom formatter, not a recreated time/date
        // string, and the same DirectWrite measurement as the horizontal bar.
        let old = SCALE.get();
        SCALE.set(1.0);
        for pct in [80, 125, 150] {
            unsafe {
                let face = wide("Segoe UI Variable Text");
                let font = |px: i32, weight| CreateFontW(-(px * pct / 100).max(1), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
                let bold = font(13, 600);
                let small = font(12, 400);
                let dc = CreateCompatibleDC(null_mut());
                assert!(!bold.is_null() && !small.is_null() && !dc.is_null());
                let previous = SelectObject(dc, bold);
                for f in [
                    Format { hour: 24, date: 1, seconds: true, date_first: true, ..Format::default() },
                    Format { hour: 12, date: 2, seconds: true, inline: true, date_first: true, ..Format::default() },
                ] {
                    let mut t: SYSTEMTIME = zeroed();
                    (t.wYear, t.wMonth, t.wDay) = (2026, 12, 28);
                    let samples = (0..24).map(|h| {
                        t.wHour = h;
                        f.render(&t, clock_texts_for(&t, 0x0409, false, true))
                    }).collect::<Vec<_>>();
                    let (a, b) = natural_reserve(&samples, f.inline || !f.date_first, |s| text_size(dc, bold, s).0, |s| text_size(dc, small, s).0);
                    let reserved = clock_cell_w(a, b);
                    for h in 0..24 {
                        t.wHour = h;
                        for m in [0, 8, 11, 44, 59] {
                            t.wMinute = m;
                            for second in 0..60 {
                                t.wSecond = second;
                                let (x, y) = f.render(&t, clock_texts_for(&t, 0x0409, false, true));
                                let actual = clock_cell_w(text_size(dc, bold, &x).0, text_size(dc, small, &y).0);
                                assert!(actual <= reserved, "{pct}% text, {x} / {y}: needs {actual}px, reserved {reserved}px");
                            }
                        }
                    }
                }
                SelectObject(dc, previous);
                DeleteDC(dc);
                DeleteObject(bold);
                DeleteObject(small);
            }
        }
        SCALE.set(old);
    }
    #[test]
    fn midnight_leap_day_and_era() {
        let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
        t.wYear = 2024;
        t.wMonth = 2;
        t.wDay = 29;
        let f = Format { hour: 12, date: 3, seconds: true, ..Format::default() };
        let (time, date) = f.render(&t, ("old".into(), "old".into()));
        assert!(time.contains("12:00:00"));
        assert_eq!(date, "113/02/29");
        t.wYear = 1911;
        assert_eq!(f.render(&t, Default::default()).1, "1911/02/29");
    }
    #[test]
    fn single_line_survives_the_side_bar() {
        let t = unsafe { std::mem::zeroed() };
        let old = ("08:12".into(), "date".into());
        CURRENT.set(Format { inline: true, ..Format::default() });
        assert_eq!(render(&t, old.clone(), true), ("08:12  date".into(), String::new()));
        CURRENT.set(Format::default());
        assert_eq!(render(&t, old, true), ("08:12".into(), "date".into()));
    }

    #[test]
    fn island_time_is_independent_of_taskbar_layout() {
        let mut t: SYSTEMTIME = unsafe { zeroed() };
        (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond) = (2026, 12, 31, 9, 8, 7);
        let original = ("system time".to_string(), "system date".to_string());
        let old = CURRENT.get();
        for hour in [0, 12, 24] {
            for seconds in [false, true] {
                let base = Format { hour, date: 1, seconds, ..Format::default() };
                let expected = base.time(&t, original.0.clone());
                if hour == 0 { assert_eq!(expected, original.0); }
                if hour == 24 { assert_eq!(expected, if seconds { "09:08:07" } else { "09:08" }); }
                if hour == 12 { assert!(expected.contains(if seconds { "09:08:07" } else { "09:08" })); }
                for date_first in [false, true] {
                    for inline in [false, true] {
                        let f = Format { date_first, inline, ..base };
                        CURRENT.set(f);
                        assert_eq!(render_time(&t, original.0.clone()), expected);
                        let date = "2026-12-31".to_string();
                        let (first, second) = if date_first { (date, expected.clone()) } else { (expected.clone(), date) };
                        let pair = if inline { (format!("{first}  {second}"), String::new()) } else { (first, second) };
                        assert_eq!(render(&t, original.clone(), false), pair);
                    }
                }
            }
        }
        CURRENT.set(old);
    }
    #[test]
    fn default_and_compact() {
        let t = unsafe { std::mem::zeroed() };
        let old = ("08:12".into(), "date".into());
        assert_eq!(Format::default().render(&t, old.clone()), old);
        let f = Format { inline: true, ..Format::default() };
        assert_eq!(f.render(&t, old), ("08:12  date".into(), String::new()));
    }
    #[test]
    fn week_follows_the_date() {
        let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
        (t.wYear, t.wMonth, t.wDay) = (2026, 6, 17); // mid-year: any region's rule gives 24 or 25
        let old = ("08:12".to_string(), "date".to_string());
        let week = week_label(week_of(&t));
        assert!(week == "нед. 24" || week == "нед. 25", "{week}");
        let f = Format { week: true, ..Format::default() };
        assert_eq!(f.render(&t, old.clone()), ("08:12".into(), format!("date {week}")));
        let f = Format { inline: true, date_first: true, ..f };
        assert_eq!(f.render(&t, old), (format!("date {week}  08:12"), String::new()));
    }
}
