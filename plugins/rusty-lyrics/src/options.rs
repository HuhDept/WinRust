//! The settings as the user sees them: their names, what there is to choose from, and what each choice writes into the file.
//! The menu and the settings window both show this one list.
use crate::settings::{Click, Monitors, Settings};

pub struct Pick {
    pub name: String,
    pub word: String,
    pub on: bool,
}

/// A setting. Without picks it is a switch.
pub struct Opt {
    pub name: &'static str,
    pub key: &'static str,
    pub picks: Vec<Pick>,
    pub on: bool,
    pub menu: bool, // it is in the menu, too
}

impl Opt {
    /// What a click on a switch writes.
    pub fn other(&self) -> &'static str {
        if self.on { "off" } else { "on" }
    }
}

fn pick(name: impl Into<String>, word: impl ToString, on: bool) -> Pick {
    Pick { name: name.into(), word: word.to_string(), on }
}

/// Numbers to choose from. One that the user wrote into the file is there as well, in its place.
fn numbers<T: Copy + Ord + ToString>(all: &[T], now: T, name: impl Fn(T) -> String) -> Vec<Pick> {
    let mut all = all.to_vec();
    if !all.contains(&now) { all.push(now); }
    all.sort_unstable();
    all.into_iter().map(|n| pick(name(n), n, n == now)).collect()
}

fn choice(name: &'static str, key: &'static str, menu: bool, picks: Vec<Pick>) -> Opt {
    Opt { name, key, picks, on: false, menu }
}

fn switch(name: &'static str, key: &'static str, menu: bool, on: bool) -> Opt {
    Opt { name, key, picks: vec![], on, menu }
}

fn pause(secs: u64) -> String {
    match secs {
        0 => tr!("rusty_lyrics.never").into(),
        60 => tr!("rusty_lyrics.1_minute").into(),
        n => trf!("rusty_lyrics.seconds", n),
    }
}

/// How much earlier (or, below 0, later) than the song says the lyrics come.
fn shift(ms: i64) -> String {
    let secs = ms.unsigned_abs() as f64 / 1000.0;
    match ms {
        0 => tr!("rusty_lyrics.as_timed").into(),
        1.. => trf!("rusty_lyrics.s_earlier", secs),
        _ => trf!("rusty_lyrics.s_later", secs),
    }
}

/// All of them in groups, each with its title.
pub fn all(s: &Settings) -> Vec<(&'static str, Vec<Opt>)> {
    let monitors = |name: &str, word, of| pick(name, word, s.monitors == of);
    let click = |name: &str, word, of| pick(name, word, s.click == of);
    vec![
        ("", vec![
            switch(tr!("rusty_lyrics.show_lyrics"), "show", false, s.show),
            choice(tr!("rusty_lyrics.place_on_the_bar"), "side", false, vec![
                pick(tr!("rusty_lyrics.at_the_left_end"), "left", s.left),
                pick(tr!("rusty_lyrics.beside_the_tray"), "right", !s.left),
            ]),
            choice(tr!("rusty_lyrics.show_on"), "monitors", true, vec![
                monitors(tr!("rusty_lyrics.all_monitors"), "all", Monitors::All),
                monitors(tr!("rusty_lyrics.primary_monitor_only"), "primary", Monitors::Primary),
                monitors(tr!("rusty_lyrics.other_monitors_only"), "others", Monitors::Others),
            ]),
        ]),
        (tr!("rusty_lyrics.text"), vec![
            choice(tr!("rusty_lyrics.size"), "size", false, numbers(&[80, 90, 100, 110, 120, 130], s.size, |n| format!("{n} %"))),
            choice(tr!("rusty_lyrics.width"), "width", false, numbers(&[200, 240, 300, 360, 420, 500, 600], s.width, |n| format!("{n} px"))),
            choice(tr!("rusty_lyrics.lines"), "lines", false, vec![
                pick(tr!("rusty_lyrics.only_the_current_one"), "1", s.one),
                pick(tr!("rusty_lyrics.current_and_next"), "2", !s.one),
            ]),
            choice(tr!("rusty_lyrics.timing"), "offset", false, numbers(&[-2000, -1000, -500, -250, 0, 250, 500, 1000, 2000], s.offset, shift)),
        ]),
        (tr!("rusty_lyrics.when_to_hide"), vec![
            choice(tr!("rusty_lyrics.hide_after_a_pause_of"), "hide", true, {
                let mut all = numbers(&[10, 30, 60, 0], s.hide, pause);
                all.rotate_left(1); // "never" last
                all
            }),
            switch(tr!("rusty_lyrics.hide_when_there_are_no"), "hide_no_lyrics", true, s.hide_no_lyrics),
        ]),
        (tr!("rusty_lyrics.mouse"), vec![
            switch(tr!("rusty_lyrics.preview_on_hover"), "card", true, s.card),
            choice(tr!("rusty_lyrics.left_click"), "click", true, vec![
                click(tr!("rusty_lyrics.does_nothing"), "nothing", Click::Nothing),
                click(tr!("rusty_lyrics.opens_spotify"), "spotify", Click::Spotify),
                click(tr!("rusty_lyrics.pauses_and_plays"), "pause", Click::Pause),
            ]),
        ]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::tests::{FIRST, after};

    fn flat(s: &Settings) -> Vec<Opt> {
        all(s).into_iter().flat_map(|g| g.1).collect()
    }

    #[test]
    fn what_is_picked_is_what_is_ticked_the_next_time() {
        for (r, o) in flat(&FIRST).iter().enumerate() {
            if o.picks.is_empty() {
                assert_eq!(flat(&after(o.key, o.other()))[r].on, !o.on, "{}", o.key);
            }
            for (i, p) in o.picks.iter().enumerate() {
                let now = &flat(&after(o.key, &p.word))[r].picks;
                assert_eq!(now.iter().map(|p| p.on).collect::<Vec<_>>(), (0..o.picks.len()).map(|n| n == i).collect::<Vec<_>>(), "{} = {}", o.key, p.word);
            }
        }
    }

    #[test]
    fn a_number_of_the_users_own_stands_in_its_place() {
        let picks = |s: Settings, key| flat(&s).into_iter().find(|o| o.key == key).unwrap().picks.into_iter().map(|p| (p.word, p.on)).collect::<Vec<_>>();
        let of = |all: &[&str], on: &str| all.iter().map(|w| (w.to_string(), *w == on)).collect::<Vec<_>>();
        assert_eq!(picks(Settings { hide: 45, ..FIRST }, "hide"), of(&["10", "30", "45", "60", "0"], "45"));
        assert_eq!(picks(Settings { hide: 0, ..FIRST }, "hide"), of(&["10", "30", "60", "0"], "0"));
        assert_eq!((shift(0), shift(250), shift(-1500)), ("Точно по песне".into(), "На 0.25 с раньше".into(), "На 1.5 с позже".into()));
    }
}
