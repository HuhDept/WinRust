//! topbar flyouts: the month grid and reminders.
//! (split out of fly.rs; shares its items through `super::*`).
use super::*;
/// January..December in the UI language; Japanese and Chinese name the month by its number (see `month_title`).
pub(super) fn month_name(m: i32) -> &'static str {
    [
        tr!("topbar.january"),
        tr!("topbar.february"),
        tr!("topbar.march"),
        tr!("topbar.april"),
        tr!("topbar.may"),
        tr!("topbar.june"),
        tr!("topbar.july"),
        tr!("topbar.august"),
        tr!("topbar.september"),
        tr!("topbar.october"),
        tr!("topbar.november"),
        tr!("topbar.december"),
    ][(m.clamp(1, 12) - 1) as usize]
}

thread_local! {
    /// Currently viewed Jalali `(year, month)` when Jalali is the primary calendar.
    pub(super) static JALALI_CAL: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
}

pub(super) fn jalali_primary() -> bool {
    winrust_common::jalali::primary_is_jalali()
}

pub(super) fn jalali_secondary() -> bool {
    winrust_common::jalali::shows_secondary()
}

/// Effective first day of week (`0 = Monday .. 6 = Sunday`): Saturday (`5`) when Jalali is primary.
pub(super) fn effective_first_day() -> i32 {
    if jalali_primary() { 5 } else { week_rule().first_day }
}

/// Ensures `JALALI_CAL` holds a valid Jalali month and returns it.
pub(super) fn jalali_month() -> (i32, i32) {
    let cur = JALALI_CAL.get();
    if cur.0 != 0 {
        return cur;
    }
    let t = cal_today();
    let j = winrust_common::jalali::from_gregorian(t.0, t.1 as u32, t.2 as u32);
    let m = (j.year, j.month as i32);
    JALALI_CAL.set(m);
    m
}

pub(super) fn set_jalali_month(jy: i32, jm: i32) {
    JALALI_CAL.set((jy, jm));
    let (gy, gm, _) = winrust_common::jalali::to_gregorian(jy, jm as u32, 15);
    CAL.set((gy, gm as i32));
}

pub(super) fn sync_jalali_to_greg(gy: i32, gm: i32, gd: i32) {
    let j = winrust_common::jalali::from_gregorian(gy, gm as u32, gd as u32);
    JALALI_CAL.set((j.year, j.month as i32));
}

pub(super) fn jalali_step_month(delta: i32) -> (i32, i32) {
    let (mut jy, mut jm) = jalali_month();
    jm += delta;
    while jm < 1 {
        jy -= 1;
        jm += 12;
    }
    while jm > 12 {
        jy += 1;
        jm -= 12;
    }
    set_jalali_month(jy, jm);
    (jy, jm)
}

/// The calendar's first-day column (`0..7` relative to `first_day`) and days in the viewed Jalali month.
pub(super) fn jalali_cal_grid(jy: i32, jm: i32) -> (i32, i32) {
    let first_mon0 = winrust_common::jalali::weekday_mon0_of_jalali(jy, jm as u32, 1);
    let first = (first_mon0 - effective_first_day()).rem_euclid(7);
    (first, winrust_common::jalali::month_days(jy, jm))
}

/// Short Gregorian range label for the header when Jalali is primary and dual mode is enabled.
pub(super) fn jalali_header_secondary(jy: i32, jm: i32) -> String {
    let (y1, m1, _) = winrust_common::jalali::to_gregorian(jy, jm as u32, 1);
    let dim = winrust_common::jalali::month_days(jy, jm) as u32;
    let (y2, m2, _) = winrust_common::jalali::to_gregorian(jy, jm as u32, dim);
    let s1 = month_name(m1 as i32);
    let s2 = month_name(m2 as i32);
    if y1 == y2 && m1 == m2 {
        format!("{s1} {y1}")
    } else if y1 == y2 {
        format!("{s1} – {s2} {y1}")
    } else {
        format!("{s1} {y1} – {s2} {y2}")
    }
}

/// Small Jalali label shown under a Gregorian day cell in `BothGregFirst` mode.
pub(super) fn jalali_cell_label(y: i32, m: i32, d: i32) -> String {
    let j = winrust_common::jalali::from_gregorian(y, m as u32, d as u32);
    let persian = winrust_common::jalali::persian_digits();
    if j.day == 1 {
        winrust_common::jalali::month_name(j.month as i32).to_string()
    } else {
        winrust_common::jalali::digits(&j.day.to_string(), persian)
    }
}

/// The calendar header: "Сентябрь 2026", "2026年9月", or "دی ۱۴۰۵".
pub(super) fn month_title(y: i32, m: i32) -> String {
    if jalali_primary() {
        let (jy, jm) = jalali_month();
        return winrust_common::jalali::format_month_year(jy, jm, winrust_common::jalali::persian_digits());
    }
    match winrust_common::lang!() {
        winrust_common::Lang::Ja | winrust_common::Lang::Zh | winrust_common::Lang::ZhTw => format!("{y}年{m}月"),
        _ => format!("{} {y}", month_name(m)),
    }
}

/// Weekday initials of the calendar's first row, Monday first.
pub(super) fn weekday_initials() -> [&'static str; 7] {
    [
        tr!("topbar.mo"),
        tr!("topbar.tu"),
        tr!("topbar.we"),
        tr!("topbar.th"),
        tr!("topbar.fr"),
        tr!("topbar.sa"),
        tr!("topbar.su"),
    ]
}

/// Drawing and hit testing share the same rows. Expand into the existing notification area.
pub(super) fn note_cards(list: &[crate::notif::Note], w: i32) -> impl Iterator<Item = (&crate::notif::Note, RECT, RECT)> {
    let cm = cal_metrics();
    let reading = READING.get().filter(|id| list.iter().any(|n| n.id == *id));
    list.iter().filter(move |n| reading.is_none_or(|id| id == n.id))
        .take(crate::notif::ROWS).enumerate().map(move |(i, n)| {
            let top = cm.note_y + 40 + 56 * i as i32;
            let bottom = if reading.is_some() { cm.note_y + cm.note_h - 10 } else { top + 50 };
            (n, side_r(w, 14, top, w - 14, bottom), side_r(w, w - 48, top + 8, w - 20, top + 36))
        })
}
/// Monday-first column of the 1st, and the days in month `m` of year `y`.
pub(crate) fn cal_grid(y: i32, m: i32) -> (i32, i32) {
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let yy = if m < 3 { y - 1 } else { y };
    let first = ((yy + yy / 4 - yy / 100 + yy / 400 + t[m as usize - 1] + 1) % 7 + 6) % 7;
    let dim = match m {
        2 => if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 29 } else { 28 },
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (first, dim)
}

/// Compare local calendar dates, not elapsed hours across a clock change.
pub(super) fn day_distance(today: (i32, i32, i32), picked: (i32, i32, i32)) -> Option<String> {
    let serial = |(y, m, d)| crate::lunar::days_from_civil(y, m as u32, d as u32);
    let delta = serial(picked) - serial(today);
    let n = delta.abs();
    match delta.cmp(&0) {
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some(trf!("topbar.days_ahead", n = n)),
        std::cmp::Ordering::Less => Some(trf!("topbar.days_ago", n = n)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_distance_counts_civil_days_in_both_directions() {
        let leap = (2024, 2, 29);
        assert_eq!(day_distance(leap, leap), None);
        assert_eq!(day_distance((2024, 2, 28), (2024, 3, 1)).as_deref(), Some("Дней до даты: 2"));
        assert_eq!(day_distance((2024, 3, 1), leap).as_deref(), Some("Дней назад: 1"));
        assert_eq!(day_distance((2025, 1, 1), (2024, 12, 31)).as_deref(), Some("Дней назад: 1"));
        assert_eq!(day_distance((2023, 12, 31), (2024, 12, 31)).as_deref(), Some("Дней до даты: 366"));
    }
}

/// The calendar's today, for its mark, the count of days and the keys: by the bar's clock, which may have a UTC offset of its own.
pub(super) fn cal_today() -> (i32, i32, i32) {
    let t = unsafe { display_now() };
    (t.wYear as i32, t.wMonth as i32, t.wDay as i32)
}

/// The day the reminders are for: the one clicked in the month, else today by the system's clock, which they go off by.
pub(super) fn pick_day() -> (i32, i32, i32) {
    let p = SELDAY.get();
    if p.0 == 0 { let n = crate::rem::now(); (n.0, n.1, n.2) } else { p }
}

/// The heading over the reminders: the picked day, with its name or kind when the user's file marks it. The name needs the
/// room of the word "Reminders".
pub(super) fn day_heading(picked: (i32, i32, i32), day: Option<&crate::days::Day>) -> String {
    let date = if jalali_primary() {
        let j = winrust_common::jalali::from_gregorian(picked.0, picked.1 as u32, picked.2 as u32);
        let j_str = winrust_common::jalali::format_long(j, winrust_common::jalali::persian_digits());
        if jalali_secondary() {
            format!("{j_str} ({:04}-{:02}-{:02})", picked.0, picked.1, picked.2)
        } else {
            j_str
        }
    } else {
        let month = month_title(picked.0, picked.1);
        match winrust_common::lang!() {
            winrust_common::Lang::Ja | winrust_common::Lang::Zh | winrust_common::Lang::ZhTw => format!("{month}{}日", picked.2),
            winrust_common::Lang::Pl => format!("{}.{:02}.{}", picked.2, picked.1, picked.0),
            _ => format!("{} {month}", picked.2),
        }
    };
    let Some(day) = day else {
        return format!("{} · {date}", tr!("topbar.reminders"));
    };
    let kind = if day.off {
        tr!("topbar.day_off")
    } else {
        tr!("topbar.working_day")
    };
    format!("{date} · {}", if day.label.is_empty() { kind } else { &day.label })
}

/// The input pill, its Add button, and the delete button of reminder row `i`.
pub(super) fn rem_input(w: i32) -> RECT { let y = cal_metrics().rem_y; side_r(w, 16, y + 38, w - 108, y + 68) }

pub(super) fn rem_add(w: i32) -> RECT { let y = cal_metrics().rem_y; side_r(w, w - 66, y + 38, w - 16, y + 68) }

pub(super) fn rem_del(w: i32, i: i32) -> RECT { let y = cal_metrics().rem_y; side_r(w, w - 44, y + 74 + 30 * i, w - 18, y + 100 + 30 * i) }

/// The repeat button at the right of the title: its glyph alone, or how the reminder being typed repeats.
pub(super) fn rem_every(w: i32) -> RECT { let y = cal_metrics().rem_y; side_r(w, if every_label(REM_EVERY.get()).is_empty() { w - 44 } else { w - 122 }, y + 6, w - 16, y + 34) }

pub(super) fn every_label(e: crate::rem::Every) -> &'static str {
    match e {
        crate::rem::Every::Once => "",
        crate::rem::Every::Day => tr!("topbar.daily"),
        crate::rem::Every::Weekday => tr!("topbar.weekdays"),
        crate::rem::Every::Week => tr!("topbar.weekly"),
        crate::rem::Every::Month(_) => tr!("topbar.monthly"),
    }
}

/// Adds what is typed as a reminder for the picked day (Enter / the Add button).
pub(super) fn rem_commit() {
    let text = REM_TEXT.take();
    let now = crate::rem::now();
    match crate::rem::parse(&text, pick_day(), now).map(|r| crate::rem::repeating(r, REM_EVERY.get(), now)) {
        // a time already gone would fire at once and vanish: refuse it and say so
        Some(r) if r.at <= now => {
            REM_TEXT.set(text);
            REM_PAST.set(true);
        }
        Some(r) => {
            REM_EVERY.set(crate::rem::Every::Once);
            crate::rem::add(r);
        }
        None => {
            REM_PAST.set(crate::rem::bad_time(&text));
            REM_TEXT.set(text);
        }
    }
}

/// The lunar label locale: Some(false) for Simplified Chinese, Some(true) for
/// Traditional Chinese, None when the UI language should not show lunar dates.
pub(super) fn lunar_ui() -> Option<bool> {
    match winrust_common::lang!() {
        winrust_common::Lang::Zh => Some(false),
        winrust_common::Lang::ZhTw => Some(true),
        _ => None,
    }
}

/// The lunar label under solar day d of month (y, m): "十三", or "闰六月" on a lunar month's 1st.
pub(super) fn lunar_day(y: i32, m: i32, d: i32, traditional: bool) -> Option<String> {
    let l = crate::lunar::from_solar(y, m as u32, d as u32)?;
    Some(crate::lunar::cell_label(&l, traditional))
}

/// Today's full lunar date, shown in the header while the current month is open.
pub(super) fn lunar_today(y: i32, m: i32, traditional: bool) -> Option<String> {
    let n = cal_today();
    if (n.0, n.1) != (y, m) { return None; }
    let l = crate::lunar::from_solar(n.0, n.1 as u32, n.2 as u32)?;
    Some(crate::lunar::full_label(&l, traditional))
}

// Match the buttons, reminder dots and notifications to the same visible page.
// A mouse move only searches the prepared hit list, even during the opening slide.
#[derive(Default, PartialEq)]
pub(super) struct CalendarPage {
    month: (i32, i32),
    today: (i32, i32, i32),
    picked: (i32, i32, i32),
    mini: bool,
    layout: (i32, bool, bool, i32),
    scale: i32,
    every: crate::rem::Every,
    pub(super) marks: u32,
    pub(super) marks_second: ((i32, i32), u32), // second Gregorian month overlapped by a Jalali month
    pub(super) days: Vec<crate::days::Day>, // the shown month's marked days (topbar-days.txt)
    pub(super) picked_day: Option<crate::days::Day>,
    pub(super) reminders: (Vec<crate::rem::Rem>, usize, usize), // `rem_rows::in_view`
    pub(super) notes: Option<Vec<crate::notif::Note>>,
    pub(super) first: usize,
    pub(super) total: usize,
    reading: Option<u32>,
}

thread_local! {
    static PAGE: RefCell<std::rc::Rc<CalendarPage>> = RefCell::default();
    static HITS: RefCell<Vec<(RECT, Act)>> = const { RefCell::new(Vec::new()) };
    static FIRST: Cell<usize> = const { Cell::new(0) };
    static WHEEL: Cell<(i32, i32)> = const { Cell::new((0, 0)) }; // (cards detent acc, open body px rem)
}

pub(super) fn calendar_page() -> std::rc::Rc<CalendarPage> {
    PAGE.with_borrow(std::rc::Rc::clone)
}

pub(super) fn reset_notes() {
    FIRST.set(0);
    WHEEL.set((0, 0));
    READING.set(None);
    rem_rows::reset();
}

pub(super) fn reset_note_scroll() { NOTE_SCROLL.set(0); WHEEL.set((WHEEL.get().0, 0)); }

fn note_start(first: usize, total: usize, steps: i32) -> usize {
    first.saturating_add_signed(steps as isize).min(total.saturating_sub(crate::notif::ROWS))
}

/// The wheel message has screen coordinates. Only the reminders and the card viewport consume it.
pub(super) unsafe fn wheel_notes(hw: HWND, mut pt: POINT, delta: i16) {
    let cm = cal_metrics();
    if rem_rows::wheel(hw, pt, delta) || !cm.show_notifs || ScreenToClient(hw, &mut pt) == 0 || pt.x < 0 || pt.x >= sc(CAL_W)
        || pt.y < sc(cm.note_y + 40) || pt.y >= sc(cm.note_y + cm.note_h - 8) {
        return;
    }
    let (mut acc, mut rem) = WHEEL.get();
    if READING.get().is_some() {
        let px = wheel_scroll_px(&mut rem, delta, sc(36));
        WHEEL.set((acc, rem));
        if px == 0 { return; }
        NOTE_SCROLL.set(NOTE_SCROLL.get().saturating_sub(px).max(0));
    } else {
        let steps = wheel_detents(&mut acc, delta);
        WHEEL.set((acc, rem));
        let page = calendar_page();
        let first = note_start(page.first, page.total, -steps);
        if first == page.first { return; }
        FIRST.set(first);
        refresh_calendar();
        hover_calendar(hw);
    }
    InvalidateRect(hw, null(), 0);
}

pub(super) fn refresh_calendar() -> bool {
    let picked = pick_day();
    let month = CAL.get();
    let mini = CAL_MINI.get();
    let cm = cal_metrics();
    // Copy only the cards in view. An incoming notification must not evict the open body.
    let mut total = 0;
    let mut first = 0;
    let notes = if !cm.show_notifs { None } else {
        crate::notif::LIST.lock().unwrap().as_ref().map(|list| {
            total = list.len();
            first = note_start(FIRST.get(), total, 0);
            FIRST.set(first);
            if let Some(open) = list.iter().find(|n| Some(n.id) == READING.get()) {
                return vec![open.clone()];
            }
            READING.set(None);
            list.iter().skip(first).take(crate::notif::ROWS).cloned().collect()
        })
    };
    let (marks, marks_second) = if !cm.show_rem && !mini {
        (0, ((0, 0), 0))
    } else if jalali_primary() {
        let (jy, jm) = jalali_month();
        let (y1, m1, _) = winrust_common::jalali::to_gregorian(jy, jm as u32, 1);
        let dim = winrust_common::jalali::month_days(jy, jm) as u32;
        let (y2, m2, _) = winrust_common::jalali::to_gregorian(jy, jm as u32, dim);
        let gm1 = (y1, m1 as i32);
        let gm2 = (y2, m2 as i32);
        let first_marks = if gm1 == month { crate::rem::marked_days(gm1) } else { crate::rem::marked_days(month) };
        let other = if gm1 != month { gm1 } else { gm2 };
        (first_marks, (other, if other != month { crate::rem::marked_days(other) } else { 0 }))
    } else {
        (crate::rem::marked_days(month), ((0, 0), 0))
    };
    let next = CalendarPage {
        month: if jalali_primary() { jalali_month() } else { month }, today: cal_today(), picked, mini, layout: (cm.clock_h, cm.show_rem, cm.show_notifs, cm.total_h), scale: sc(96),
        every: REM_EVERY.get(),
        marks,
        marks_second,
        days: crate::days::of_month(month),
        picked_day: crate::days::on(picked),
        reminders: if !cm.show_rem { Default::default() } else { rem_rows::in_view(picked) },
        notes, first, total, reading: READING.get(),
    };
    if *calendar_page() == next { return false; }
    PAGE.set(std::rc::Rc::new(next));
    HITS.set(rects(Kind::Cal)); if FLY.get() == Some(Kind::Cal) && !FH.get().is_null() { unsafe { resize_state_panel(FH.get(), Kind::Cal); } }
    true
}

pub(super) fn calendar_hit(x: i32, y: i32) -> Option<(RECT, Act)> {
    if cal_reminders_on() {
        let preset = quick_time::hit(x, y);
        if quick_time::open() || preset.is_some() { return preset; }
    }
    HITS.with_borrow(|v| v.iter().rev().copied().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom))
}

pub(super) unsafe fn hover_calendar(hw: HWND) {
    let mut pt = POINT::default();
    if GetCursorPos(&mut pt) != 0 && ScreenToClient(hw, &mut pt) != 0 {
        let item = calendar_hit(pt.x, pt.y).map(|hit| hit.1);
        if OVER.replace(item) != item {
            InvalidateRect(hw, null(), 0);
        }
    }
}

#[cfg(test)]
mod scroll_tests {
    use super::{day_heading, note_start};

    #[test]
    fn heading_names_only_a_day_from_the_file() {
        let mut day = crate::days::Day { date: (2026, 10, 1), off: true, label: "National Day".into() };
        assert_eq!(day_heading(day.date, None), "Напоминания · 1 Октябрь 2026");
        assert_eq!(day_heading(day.date, Some(&day)), "1 Октябрь 2026 · National Day");
        day.label.clear();
        assert_eq!(day_heading(day.date, Some(&day)), "1 Октябрь 2026 · Выходной");
        day.off = false;
        assert_eq!(day_heading(day.date, Some(&day)), "1 Октябрь 2026 · Рабочий день");
    }

    #[test]
    fn notification_page_stays_full_and_reclamps_after_dismissals() {
        let rows = crate::notif::ROWS;
        assert_eq!(note_start(0, rows + 3, 1), 1);
        assert_eq!(note_start(1, rows + 3, 8), 3);
        assert_eq!(note_start(3, rows + 1, 0), 1);
        assert_eq!(note_start(1, rows, -3), 0);
        assert_eq!(note_start(1, 0, 0), 0);
    }
}
