#![allow(unsafe_op_in_unsafe_fn)]
//! The month's six weeks in the calendar: its days, the grey days of the months before and after that fill them, and the
//! week numbers. While the weeks glide to another month (`cal_wheel::glide`), the ones in sight move with them.

use super::*;
use crate::fly::cal_wheel::glide;

/// Text centred in `r`, cut off where it leaves the month's `area`.
unsafe fn label(dc: HDC, s: &str, r: RECT, area: RECT, c: u32) {
    winrust_common::dwrite::draw_text_clipped(dc, s, r, area, c, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
}

/// The part of `r` inside `area`, and whether that is all of it.
fn cut(r: RECT, area: RECT) -> (RECT, bool) {
    let c = RECT { left: r.left.max(area.left), top: r.top.max(area.top), right: r.right.min(area.right), bottom: r.bottom.min(area.bottom) };
    (c, (c.top, c.bottom) == (r.top, r.bottom))
}

/// Paints the weeks of the shown month, whose grid starts `cy` below the top of the panel.
pub(super) unsafe fn paint(dc: HDC, cy: i32, g: &dyn Fn(Act, RECT, u32, u32, i32), picked: (i32, i32, i32), f_txt: HFONT, f_tiny: HFONT) {
    let ((y, m), p, n) = (CAL.get(), pal(), cal_today());
    let go = glide::step();
    let moving = go.left != 0.0 || go.lit < 1.0;
    if moving {
        BUSY.set(true); // another frame, at the screen's pace
    }
    let area = rm(0, cy + 82, CAL_W, cy + 326);
    let off = (go.left * sc(mz(40)) as f64).round() as i32;
    let at = |l: i32, t: i32, r: i32, b: i32| {
        let c = rm(l, t, r, b);
        RECT { top: c.top + off, bottom: c.bottom + off, ..c }
    };
    let j_primary = jalali_primary();
    let j_secondary = jalali_secondary();
    let persian_digits = winrust_common::jalali::persian_digits();
    let (jy, jm) = if j_primary { jalali_month() } else { (0, 0) };
    let first = if j_primary {
        winrust_common::jalali::days_from_jalali(jy, jm as u32, 1)
    } else {
        crate::lunar::days_from_civil(y, m as u32, 1)
    };
    let rule = week_rule();
    let first_day = effective_first_day();
    let start = if j_primary {
        glide::week_day((first + 3 - first_day).div_euclid(7), first_day)
    } else {
        glide::week_day(glide::top_week((y, m), first_day), first_day)
    };
    // the rows in sight, counted from the month's first week
    let from = -(go.left.ceil() as i32) - 1;
    let rows = if go.left == 0.0 || j_primary { 0..6 } else { from..from + 9 };
    let (page, lunar_ui) = (calendar_page(), lunar_ui());
    let weeks = settings::clock_format::shows_week(); // week numbers left of the rows, with the clock's
    let grey = mix(p.dim, p.bg, 0.35);
    let red = mix(crate::paint::atmosphere::signal(BAD), p.text, 0.2); // a day off, readable on the light and the dark ground
    let round = sc(mz(18));
    for row in rows {
        let (top, bottom) = (cy + 84 + 40 * row, cy + 120 + 40 * row);
        let band = at(0, top, CAL_W, bottom);
        if band.bottom <= area.top || band.top >= area.bottom {
            continue;
        }
        if weeks {
            let week_x = if cal_rtl() { CAL_W - 18 } else { 2 }; // beside the first day
            let d = glide::day_date(start + 7 * row);
            SelectObject(dc, f_tiny);
            label(dc, &crate::week::number(d.0, d.1, d.2, rule).to_string(), at(week_x, top, week_x + 16, bottom), area, p.dim);
        }
        SelectObject(dc, f_txt);
        for col in 0..7 {
            let day_no = start + 7 * row + col;
            let date = glide::day_date(day_no);
            let j_date = if j_primary || j_secondary {
                Some(winrust_common::jalali::from_gregorian(date.0, date.1 as u32, date.2 as u32))
            } else {
                None
            };
            let left = col_left(col, cal_rtl());
            let cell = at(left, top, left + 42, bottom);
            let (seen, whole) = cut(cell, area);
            let today = n == date;
            if today {
                fill(dc, seen, p.accent, if whole { round } else { 0 });
            } else if picked == date {
                fill(dc, seen, mix(p.bg, p.text, 0.14), if whole { round } else { 0 }); // the day the reminders below are for
            } else if !moving {
                g(Act::CalDay(day_no - first + 1), cell, p.bg, mix(p.bg, p.text, 0.07), round);
            }
            let in_month = if j_primary {
                j_date.is_some_and(|j| (j.year, j.month as i32) == (jy, jm))
            } else {
                (date.0, date.1) == (y, m)
            };
            let main_text = if j_primary {
                let jd = j_date.unwrap().day;
                winrust_common::jalali::digits(&jd.to_string(), persian_digits)
            } else {
                date.2.to_string()
            };
            if !in_month {
                // a day of the month before or after; the one just left fades to grey
                let ink = if today { p.bg } else if !j_primary && (date.0, date.1) == go.was { mix(grey, p.text, 1.0 - go.lit) } else { grey };
                label(dc, &main_text, cell, area, ink);
                continue;
            }
            let d = date.2;
            let mark = crate::days::find(&page.days, (date.0, date.1, d));
            // the user's own name for the day, else secondary calendar day (Gregorian when Jalali primary, Jalali when dual Greg, or Lunar)
            let small = mark
                .map(|x| x.label.clone())
                .filter(|l| !l.is_empty())
                .or_else(|| {
                    if j_primary && j_secondary {
                        Some(if d == 1 {
                            format!("{} {}", d, month_name(date.1).chars().take(3).collect::<String>())
                        } else {
                            d.to_string()
                        })
                    } else if !j_primary && j_secondary {
                        Some(jalali_cell_label(date.0, date.1, d))
                    } else {
                        lunar_ui.and_then(|tw| lunar_day(date.0, date.1, d, tw))
                    }
                });
            let off_day = mark.is_some_and(|x| x.off);
            let ink = if today { p.bg } else { mix(grey, if off_day { red } else { p.text }, go.lit) };
            if whole && mark.is_some() && !off_day {
                // a working day: a short bar above the number
                let (cx, t) = ((cell.left + cell.right) / 2, cell.top + sc(mz(2)));
                fill(dc, RECT { left: cx - sc(mz(7)), top: t, right: cx + sc(mz(7)), bottom: t + sc(mz(2)) }, ink, 0);
            }
            if let Some(lab) = &small {
                // primary day above; secondary day / mark in small print below
                label(dc, &main_text, at(left, top, left + 42, top + 18), area, ink);
                SelectObject(dc, f_tiny);
                label(dc, lab, at(left, top + 17, left + 42, bottom), area, if today || off_day { ink } else { p.dim });
                SelectObject(dc, f_txt);
            } else {
                label(dc, &main_text, cell, area, ink);
            }
            let has_mark = if (date.0, date.1) == (y, m) {
                page.marks & (1 << d) != 0
            } else if j_primary && (date.0, date.1) == page.marks_second.0 {
                page.marks_second.1 & (1 << d) != 0
            } else {
                false
            };
            if whole && has_mark {
                // a dot: something is set for this day; top-right when the small line uses the bottom
                let (cx, cy_dot) = if small.is_some() {
                    (cell.right - sc(mz(9)), cell.top + sc(mz(9)))
                } else {
                    ((cell.left + cell.right) / 2, cell.bottom - sc(mz(5)))
                };
                let dot = sc(mz(2));
                fill(dc, RECT { left: cx - dot, top: cy_dot - dot, right: cx + dot, bottom: cy_dot + dot }, if today { p.bg } else { p.accent }, 2 * dot);
            }
        }
    }
}
