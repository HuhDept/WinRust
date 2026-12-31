//! Desktop widgets configuration: shared by desktop-widgets and the Widgets page of rust-settings.
//! Stored as plain `key=value` lines in `%ProgramData%\WinRust\widgets.txt`.
use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, PostMessageW, RegisterWindowMessageW};

mod codec;
mod kind;
mod size;
pub use kind::{ALL, COUNT, Kind};
pub use size::{FOCUS_MODES, FocusMode, PRAYER_METHODS, PrayerMethod, SIZES, Size, Units};

/// Shared file name under `%ProgramData%\WinRust`.
pub const FILE: &str = "widgets.txt";

/// One widget's saved state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct State {
    pub on: bool,
    pub size: Size,
    pub col: i32,
    pub row: i32,
    pub free: bool,
    pub fx: i32,
    pub fy: i32,
}

impl State {
    const fn new(size: Size, col: i32, row: i32) -> State {
        State { on: true, size, col, row, free: false, fx: 0, fy: 0 }
    }
}

/// The complete configuration.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cfg {
    pub widgets: [State; COUNT],
    pub weather_location: String,
    pub weather_units: Units,
    pub focus_mode: FocusMode,
    pub screen_time: bool,
    pub github_enabled: bool,
    pub github_user: String,
    /// Prayer coordinates in 1/10000 degrees (kept integer so the whole config compares with Eq).
    pub prayer_lat_e4: i32,
    pub prayer_lon_e4: i32,
    pub prayer_method: PrayerMethod,
    pub clock_24h: bool,
    pub calendar_hijri: bool,
    pub calendar_week_numbers: bool,
    /// Smart Boost alert threshold for eligible temp files in MB.
    pub boost_threshold_mb: u32,
    /// Minutes between automatic temp-folder rescans.
    pub boost_interval_min: u32,
    pub boost_notify: bool,
    pub boost_confirm: bool,
    /// Shows the localized widget name under each card.
    pub show_labels: bool,
    /// Stable display key per widget (empty = primary display); restores free/grid cards after a monitor reconnects.
    pub monitor_keys: [String; COUNT],
}

impl Default for Cfg {
    fn default() -> Self {
        let mut w = [State::new(Size::One, 0, 0); COUNT];
        w[Kind::Clock.index()] = State::new(Size::Wide, 0, 0);
        w[Kind::Calendar.index()] = State::new(Size::Tall, 2, 0);
        w[Kind::Focus.index()] = State::new(Size::Wide, 4, 0);
        w[Kind::Notes.index()] = State::new(Size::Wide, 6, 0);
        w[Kind::Weather.index()] = State::new(Size::Wide, 0, 1);
        w[Kind::Apps.index()] = State::new(Size::Wide, 4, 1);
        w[Kind::ScreenTime.index()] = State::new(Size::Wide, 6, 1);
        w[Kind::Media.index()] = State::new(Size::Wide, 0, 2);
        w[Kind::System.index()] = State::new(Size::Wide, 2, 2);
        w[Kind::Cleanup.index()] = State::new(Size::Wide, 4, 2);
        w[Kind::GitHub.index()] = State::new(Size::Wide, 6, 2);
        w[Kind::Storage.index()] = State::new(Size::One, 0, 3);
        w[Kind::Battery.index()] = State::new(Size::One, 1, 3);
        w[Kind::Prayer.index()] = State::new(Size::Wide, 2, 3);
        Cfg {
            widgets: w,
            weather_location: "Moscow".into(),
            weather_units: Units::Celsius,
            focus_mode: FocusMode::Work,
            screen_time: false,
            github_enabled: false,
            github_user: String::new(),
            prayer_lat_e4: 214_225,
            prayer_lon_e4: 398_262,
            prayer_method: PrayerMethod::Mwl,
            clock_24h: true,
            calendar_hijri: false,
            calendar_week_numbers: false,
            boost_threshold_mb: 512,
            boost_interval_min: 30,
            boost_notify: false,
            boost_confirm: true,
            show_labels: true,
            monitor_keys: std::array::from_fn(|_| String::new()),
        }
    }
}

impl Cfg {
    pub fn get(&self, kind: Kind) -> &State {
        &self.widgets[kind.index()]
    }

    pub fn get_mut(&mut self, kind: Kind) -> &mut State {
        &mut self.widgets[kind.index()]
    }

    pub fn monitor_key(&self, kind: Kind) -> &str { &self.monitor_keys[kind.index()] }
}

/// Reads `widgets.txt`; a missing or unreadable file gives the defaults.
pub fn load() -> Cfg {
    crate::style::data_file(FILE)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| Cfg::parse(&t))
        .unwrap_or_default()
}

/// The broadcast message sent after `widgets.txt` changes.
pub fn changed_msg() -> u32 {
    static M: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    match M.load(std::sync::atomic::Ordering::Relaxed) {
        0 => {
            let name: Vec<u16> = "WinRustWidgetsChanged\0".encode_utf16().collect();
            let m = unsafe { RegisterWindowMessageW(name.as_ptr()) };
            M.store(m, std::sync::atomic::Ordering::Relaxed);
            m
        }
        m => m,
    }
}

/// Tells every running WinRust window that the widget settings changed.
pub fn broadcast() {
    unsafe { PostMessageW(HWND_BROADCAST, changed_msg(), 0, 0) };
}

/// The broadcast message that stops the desktop widgets process.
pub fn quit_msg() -> u32 {
    static M: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    match M.load(std::sync::atomic::Ordering::Relaxed) {
        0 => {
            let name: Vec<u16> = "WinRustWidgetsQuit\0".encode_utf16().collect();
            let m = unsafe { RegisterWindowMessageW(name.as_ptr()) };
            M.store(m, std::sync::atomic::Ordering::Relaxed);
            m
        }
        m => m,
    }
}

/// Asks the running desktop widgets process to exit.
pub fn quit() {
    unsafe { PostMessageW(HWND_BROADCAST, quit_msg(), 0, 0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_fit_the_grid_and_cover_every_widget() {
        let cfg = Cfg::default();
        assert_eq!(cfg.widgets.len(), ALL.len());
        assert_eq!(cfg.weather_units, Units::Celsius);
        assert!(ALL.iter().all(|&k| cfg.get(k).on));
        assert_eq!((cfg.get(Kind::Clock).size, cfg.get(Kind::Calendar).size), (Size::Wide, Size::Tall));
        // no two default widgets overlap on the shared grid
        for (i, a) in ALL.iter().enumerate() {
            let (sa, wa) = (cfg.get(*a), cfg.get(*a));
            for b in &ALL[i + 1..] {
                let wb = cfg.get(*b);
                let overlap = sa.col < wb.col + wb.size.cols() && wb.col < sa.col + wa.size.cols() && sa.row < wb.row + wb.size.rows() && wb.row < sa.row + wa.size.rows();
                assert!(!overlap, "{} covers {}", a.key(), b.key());
            }
        }
    }

    #[test]
    fn text_round_trips_every_field() {
        let mut cfg = Cfg::default();
        cfg.get_mut(Kind::Clock).size = Size::Tall;
        cfg.get_mut(Kind::Clock).free = true;
        cfg.get_mut(Kind::Clock).fx = -120;
        cfg.get_mut(Kind::Clock).fy = 45;
        cfg.get_mut(Kind::Battery).on = false;
        cfg.get_mut(Kind::Weather).col = 7;
        cfg.get_mut(Kind::Weather).row = 2;
        cfg.weather_location = "São Paulo".into();
        cfg.weather_units = Units::Fahrenheit;
        cfg.focus_mode = FocusMode::Stopwatch;
        cfg.screen_time = true;
        cfg.github_enabled = true;
        cfg.github_user = "rust-lang".into();
        cfg.prayer_lat_e4 = 557_500;
        cfg.prayer_lon_e4 = 376_200;
        cfg.prayer_method = PrayerMethod::Karachi;
        cfg.clock_24h = false;
        cfg.calendar_hijri = true;
        cfg.calendar_week_numbers = true;
        cfg.boost_threshold_mb = 1024;
        cfg.boost_interval_min = 45;
        cfg.boost_notify = true;
        cfg.boost_confirm = false;
        cfg.show_labels = false;
        cfg.monitor_keys[Kind::Clock.index()] = r"\\?\DISPLAY#SAM0F9E#5&2a7c&0&UID4353#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}".into();
        let back = Cfg::parse(&cfg.text());
        assert_eq!(back, cfg);
        assert_eq!(Cfg::parse(&format!("\u{feff}{}", cfg.text())), cfg);
    }

    #[test]
    fn junk_and_out_of_range_values_are_ignored_or_clamped() {
        let cfg = Cfg::parse("junk\nclock.size=99\nclock.pos=999,-4\nclock.fx=oops\nclock.on=maybe\nweather.location=\nweather.units=F\nboost.threshold_mb=1\nboost.interval_min=99999\n");
        let c = cfg.get(Kind::Clock);
        assert_eq!((c.size, c.col, c.row, c.fx, c.on, c.free), (Size::Wide, 64, 0, 0, true, false));
        assert_eq!(cfg.weather_location, "Moscow");
        assert_eq!(cfg.weather_units, Units::Fahrenheit);
        assert_eq!((cfg.boost_threshold_mb, cfg.boost_interval_min), (64, 1440));
        assert_eq!(Size::parse("2X2"), Some(Size::Tall));
        assert_eq!(Size::parse("weird"), None);
        assert_eq!(FocusMode::parse("long"), FocusMode::LongBreak);
        assert_eq!((FocusMode::Work.secs(), FocusMode::ShortBreak.secs(), FocusMode::LongBreak.secs(), FocusMode::Stopwatch.secs()), (1500, 300, 900, 0));
        assert_eq!(PrayerMethod::parse("makkah"), PrayerMethod::UmmAlQura);
        assert_eq!(PrayerMethod::parse("unknown"), PrayerMethod::Mwl);
    }
}
