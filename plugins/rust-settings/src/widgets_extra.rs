//! More Widgets settings: clock format, week numbers, Hijri readout, labels, temperature units and prayer calculation method.

use super::*;
use super::widgets::{cached, save};
use winrust_common::widgets::{self, PRAYER_METHODS, Units};

pub(crate) fn units_text() -> String {
    units_text_other(cached().weather_units)
}

/// Temperature unit choices for the picker of `Op::WidgetUnits`.
pub(crate) fn units_choices() -> (Vec<String>, Option<usize>) {
    let cur = if cached().weather_units == Units::Celsius { 0 } else { 1 };
    (vec![units_text_other(Units::Celsius), units_text_other(Units::Fahrenheit)], Some(cur))
}

fn units_text_other(u: Units) -> String {
    if u == Units::Celsius {
        t!("°C (Цельсий)", "°C (Celsius)", ja: "°C (摂氏)", pt: "°C (Celsius)", zh: "°C（摄氏）", es: "°C (Celsius)", de: "°C (Celsius)", fr: "°C (Celsius)", tr: "°C (Santigrat)", tw: "°C（攝氏）", ko: "°C(섭씨)", uk: "°C (Цельсій)").to_string()
    } else {
        t!("°F (Фаренгейт)", "°F (Fahrenheit)", ja: "°F (華氏)", pt: "°F (Fahrenheit)", zh: "°F（华氏）", es: "°F (Fahrenheit)", de: "°F (Fahrenheit)", fr: "°F (Fahrenheit)", tr: "°F (Fahrenhayt)", tw: "°F（華氏）", ko: "°F(화씨)", uk: "°F (Фаренгейт)").to_string()
    }
}

pub(crate) fn clock_24h_on() -> Option<bool> {
    Some(cached().clock_24h)
}

pub(crate) fn calendar_hijri_on() -> Option<bool> {
    Some(cached().calendar_hijri)
}

pub(crate) fn calendar_week_numbers_on() -> Option<bool> {
    Some(cached().calendar_week_numbers)
}

pub(crate) fn labels_on() -> Option<bool> {
    Some(cached().show_labels)
}

pub(crate) fn toggle_labels() -> Result<(), String> {
    let mut c = widgets::load();
    c.show_labels = !c.show_labels;
    save(&c)
}

pub(crate) fn toggle_clock_24h() -> Result<(), String> {
    let mut c = widgets::load();
    c.clock_24h = !c.clock_24h;
    save(&c)
}

pub(crate) fn toggle_calendar_hijri() -> Result<(), String> {
    let mut c = widgets::load();
    c.calendar_hijri = !c.calendar_hijri;
    save(&c)
}

pub(crate) fn toggle_calendar_week_numbers() -> Result<(), String> {
    let mut c = widgets::load();
    c.calendar_week_numbers = !c.calendar_week_numbers;
    save(&c)
}

pub(crate) fn prayer_method_text() -> String {
    cached().prayer_method.title().to_string()
}

pub(crate) fn prayer_method_choices() -> (Vec<String>, Option<usize>) {
    let cur = cached().prayer_method;
    let idx = PRAYER_METHODS.iter().position(|&m| m == cur);
    (PRAYER_METHODS.iter().map(|m| m.title().to_string()).collect(), idx)
}

pub(crate) fn set_prayer_method_index(i: usize) -> Result<(), String> {
    let Some(&m) = PRAYER_METHODS.get(i) else { return Ok(()) };
    let mut c = widgets::load();
    if c.prayer_method != m {
        c.prayer_method = m;
        save(&c)?;
    }
    Ok(())
}
