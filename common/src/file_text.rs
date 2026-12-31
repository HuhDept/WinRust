//! What a list of files says about a file or a drive: size, date and free space, in the words of the file manager.
use crate::{Lang, lang};
use std::{cell::RefCell, env, fs, io, path::PathBuf, ptr};
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};

/// Explorer shows file sizes in KB; the bigger ones read better in MB / GB / TB.
pub fn size_text(b: u64) -> String {
    match b {
        0..0x10_0000 => format!("{} KB", b.div_ceil(1024)),
        0x10_0000..0x4000_0000 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        0x4000_0000..0x100_0000_0000 => format!("{:.2} GB", b as f64 / (1u64 << 30) as f64),
        _ => format!("{:.2} TB", b as f64 / (1u64 << 40) as f64),
    }
}

/// "56 GB free of 238 GB"
pub fn free_text((free, total): (u64, u64)) -> String {
    let gb = |b: u64| b as f64 / 1_073_741_824.0;
    // whole gigabytes would read "0 GB", or a number of four digits
    if free < 1 << 30 || !(10 << 30..1 << 40).contains(&total) {
        trf!("rust_explorer.free_of", size_text(free), size_text(total))
    } else {
        trf!("rust_explorer.gb_free_of_gb", format!("{:.0}", gb(free)), format!("{:.0}", gb(total)))
    }
}

/// "3 items" with the right plural: the status line counts rows and the selection.
pub fn items_text(k: usize) -> String {
    use crate::plural::{PluralForm, category};
    let lang = lang!();
    let form = category(lang, k as u64);
    match lang {
        Lang::Ru => match form {
            PluralForm::One => format!("{k} объект"),
            PluralForm::Few => format!("{k} объекта"),
            _ => format!("{k} объектов"),
        },
        Lang::Uk => match form {
            PluralForm::One => format!("{k} об'єкт"),
            PluralForm::Few => format!("{k} об'єкти"),
            _ => format!("{k} об'єктів"),
        },
        Lang::Ja => format!("{k} 個の項目"),
        Lang::Pt => format!("{k} ite{}", if k == 1 { "m" } else { "ns" }),
        Lang::Zh => format!("{k} 个项目"),
        Lang::ZhTw => format!("{k} 個項目"),
        Lang::Tr => format!("{k} öğe"),
        Lang::Ko => format!("{k}개 항목"),
        Lang::Fr => format!("{k} élément{}", if k == 1 { "" } else { "s" }),
        Lang::De => format!("{k} Element{}", if k == 1 { "" } else { "e" }),
        Lang::Es => format!("{k} elemento{}", if k == 1 { "" } else { "s" }),
        Lang::Pl => match form {
            PluralForm::One => format!("{k} element"),
            PluralForm::Few => format!("{k} elementy"),
            _ => format!("{k} elementów"),
        },
        Lang::Ar => match form {
            PluralForm::One => format!("{k} عنصر"),
            PluralForm::Two => format!("{k} عنصران"),
            PluralForm::Few => format!("{k} عناصر"),
            PluralForm::Many => format!("{k} عنصرًا"),
            PluralForm::Zero | PluralForm::Other => format!("{k} عنصر"),
        },
        Lang::Id => format!("{k} item"),
        Lang::Nl => format!("{k} item{}", if k == 1 { "" } else { "s" }),
        Lang::It => format!("{k} element{}", if k == 1 { "o" } else { "i" }),
        Lang::Lo => format!("{k} ລາຍການ"),
        Lang::Cs => match form {
            PluralForm::One => format!("{k} položka"),
            PluralForm::Few => format!("{k} položky"),
            _ => format!("{k} položek"),
        },
        Lang::En => format!("{k} item{}", if k == 1 { "" } else { "s" }),
    }
}

/// The bit of `DateFormat` that says no "Today" / "Yesterday"; the others are the order (0 ymd, 1 dmy, 2 mdy).
pub const ABSOLUTE: u8 = 4;

/// The file manager's date display preference (its "Date format" menu).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct DateFormat(pub u8);

impl DateFormat {
    pub fn parse(text: &str) -> Self {
        let mut fields = text.split_whitespace();
        let order = match fields.next() {
            Some("ymd") => 0,
            Some("dmy") => 1,
            Some("mdy") => 2,
            _ => return Self::default(),
        };
        Self(order | if fields.next() == Some("absolute") { ABSOLUTE } else { 0 })
    }

    pub fn text(self) -> String {
        let order = ["ymd", "dmy", "mdy"][self.index()];
        let mode = if self.relative() { "relative" } else { "absolute" };
        format!("{order} {mode}\n")
    }

    pub fn index(self) -> usize { (self.0 & !ABSOLUTE) as usize }
    pub fn relative(self) -> bool { self.0 & ABSOLUTE == 0 }

    pub fn display(self, t: &SYSTEMTIME) -> String {
        let (y, m, d, h, min) = (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute);
        match self.index() {
            1 => format!("{d:02}.{m:02}.{y:04} {h:02}:{min:02}"),
            2 => format!("{m:02}/{d:02}/{y:04} {h:02}:{min:02}"),
            _ => format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}"),
        }
    }

    pub fn file() -> io::Result<PathBuf> {
        env::var_os("APPDATA").map(PathBuf::from).filter(|p| p.is_absolute())
            .map(|p| p.join("rust-explorer").join("date-format.txt"))
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    /// The one picked in the file manager, else the default.
    pub fn load() -> Self { Self::file().and_then(fs::read_to_string).map(|s| Self::parse(&s)).unwrap_or_default() }
}

pub fn date_text(ft: u64, f: DateFormat) -> String {
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    if ft == 0 { return String::new(); }
    unsafe {
        let t = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
        let (mut u, mut l): (SYSTEMTIME, SYSTEMTIME) = (std::mem::zeroed(), std::mem::zeroed());
        if FileTimeToSystemTime(&t, &mut u) == 0 || SystemTimeToTzSpecificLocalTime(ptr::null(), &u, &mut l) == 0 { return String::new(); }
        f.display(&l)
    }
}

/// Today's and yesterday's local date texts, the days `friendly_date_in` names. Made once for a batch of rows, so a
/// batch converts each row's time once instead of three times.
pub struct Days { pub today: String, pub yest: String }

pub fn days_now(f: DateFormat) -> Days {
    let mut now: FILETIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime(&mut now) };
    let now = (now.dwHighDateTime as u64) << 32 | now.dwLowDateTime as u64;
    Days { today: date_text(now, f), yest: date_text(now.saturating_sub(864_000_000_000), f) } // 24 h in 100 ns ticks
}

/// "Today, 09:48" / "Yesterday, 21:50" for recent files, the plain date otherwise.
pub fn friendly_date(ft: u64, f: DateFormat) -> String {
    if !f.relative() { return date_text(ft, f); }
    thread_local!(static DAYS: RefCell<Option<(std::time::Instant, Days, DateFormat)>> = const { RefCell::new(None) });
    DAYS.with_borrow_mut(|d| {
        if d.as_ref().is_none_or(|(at, _, of)| *of != f || at.elapsed().as_secs() >= 1) {
            *d = Some((std::time::Instant::now(), days_now(f), f));
        }
        friendly_date_in(date_text(ft, f), &d.as_ref().unwrap().1, f)
    })
}

/// `friendly_date` of the date text `s` (from `date_text`) against `days`.
pub fn friendly_date_in(s: String, days: &Days, f: DateFormat) -> String {
    if !f.relative() { return s; }
    let (today, yest) = (&days.today, &days.yest);
    match s.get(..10) {
        Some(d) if s.len() >= 16 && today.get(..10) == Some(d) => trf!("rust_explorer.today_2", &s[11..]),
        Some(d) if s.len() >= 16 && yest.get(..10) == Some(d) => trf!("rust_explorer.yesterday_2", &s[11..]),
        _ => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: DateFormat = DateFormat(0);

    #[test]
    fn sizes_read_like_explorers() {
        assert_eq!(size_text(1), "1 KB");
        assert_eq!(size_text(2048), "2 KB");
        assert_eq!(size_text(5 << 20), "5.0 MB");
        assert_eq!(size_text(3 << 30), "3.00 GB");
        assert_eq!(size_text(1023 << 30), "1023.00 GB");
        assert_eq!(size_text(7 << 38), "1.75 TB");
    }

    #[test]
    fn dates_are_formatted_and_zero_is_blank() {
        assert_eq!(date_text(0, F), "");
        let t = date_text(132_000_000_000_000_000, F); // some day in 2019, local time zone
        assert!(t.len() == 16 && t.starts_with("20"), "{t}");
    }

    #[test]
    fn a_batch_names_today_and_yesterday_like_one_row_does() {
        let days = Days { today: "2026-12-24 10:15".into(), yest: "2026-12-23 10:15".into() };
        assert_eq!(friendly_date_in("2026-12-24 09:48".into(), &days, F), "Сегодня, 09:48");
        assert_eq!(friendly_date_in("2026-12-23 21:50".into(), &days, F), "Вчера, 21:50");
        assert_eq!(friendly_date_in("2026-12-22 21:50".into(), &days, F), "2026-12-22 21:50");
        assert_eq!(friendly_date_in("2026-12-24".into(), &days, F), "2026-12-24"); // too short for a time: left as is
        assert_eq!(friendly_date_in(String::new(), &days, F), "");
        // no reference days (their conversion failed): every date stays plain
        let none = Days { today: String::new(), yest: String::new() };
        assert_eq!(friendly_date_in("2026-12-24 09:48".into(), &none, F), "2026-12-24 09:48");
        // an old time reads the same through the single-row path
        let old = 126_000_000_000_000_000; // a 2000s FILETIME
        assert_eq!(friendly_date(old, F), date_text(old, F));
        assert_eq!(friendly_date(0, F), "");
    }

    #[test]
    fn free_space_is_told_in_whole_gigabytes() {
        assert_eq!(free_text((60 << 30, 238 << 30)), "Свободно 60 ГБ из 238 ГБ");
        assert_eq!(free_text((300 << 30, 2 << 40)), "300.00 GB свободно из 2.00 TB");
    }

    #[test]
    fn missing_preference_keeps_previous_layout() {
        for s in ["", "invalid", "not-a-date absolute"] { assert_eq!(DateFormat::parse(s), F); }
    }
}
