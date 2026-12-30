//! rust-explorer: extra sort-by options beyond the visible Details columns (#4993).
//!
//! Adds Date created (`CREATED_COL = 5`) from file metadata already read on listing, and
//! video/media duration (`DURATION_COL = 6`) fetched lazily on a background thread via
//! `IShellItem2::GetUInt64(&PKEY_MEDIA_DURATION)` so folder opens stay fast and cloud-only
//! placeholders are never hydrated just to sort.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};

use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::Shell::{IShellItem2, SHCreateItemFromParsingName},
    },
    core::{GUID, PCWSTR},
};
use winrust_common::t;

use crate::{RESORT_TIMER, SORT_COL, ST, availability, exact, listing, w, wm};

pub(crate) const CREATED_COL: usize = 5;
pub(crate) const DURATION_COL: usize = 6;

const MAX_CACHE_ENTRIES: usize = 4096;

/// `System.Media.Duration` (`FMTID_AudioSummaryInformation`, `PIDASI_TIMELENGTH`), in 100 ns units.
const PKEY_MEDIA_DURATION: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x6444_0490_4c8b_11d1_8b70_0800_36b1_1a03),
    pid: 3,
};

type CacheKey = (PathBuf, u64, u64); // (full path, file size, last write time)

fn cache() -> &'static Mutex<HashMap<CacheKey, Option<u64>>> {
    static CACHE: OnceLock<Mutex<HashMap<CacheKey, Option<u64>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

static SCAN_GEN: AtomicU64 = AtomicU64::new(0);

/// Localized label for the "Date created" sort option.
pub(crate) fn created_label() -> &'static str {
    t!("Дата создания", "Date created",
        ar: "تاريخ الإنشاء", ja: "作成日時", pt: "Data de criação", zh: "创建日期",
        cs: "Datum vytvoření", es: "Fecha de creación", de: "Erstellungsdatum",
        fr: "Date de création", tr: "Oluşturma tarihi", tw: "建立日期",
        ko: "만든 날짜", uk: "Дата створення", pl: "Data utworzenia")
}

/// Localized label for the "Length" (video/audio duration) sort option.
pub(crate) fn duration_label() -> &'static str {
    t!("Продолжительность", "Length",
        ar: "المدة", ja: "長さ", pt: "Duração", zh: "时长",
        cs: "Délka", es: "Duración", de: "Länge",
        fr: "Durée", tr: "Uzunluk", tw: "長度",
        ko: "길이", uk: "Тривалість", pl: "Długość")
}

/// True for common video and audio extensions whose Windows Shell property store can expose duration.
pub(crate) fn is_media_file(name: &str) -> bool {
    let file = name.rsplit('\\').next().unwrap_or(name);
    let Some((_, ext)) = file.rsplit_once('.') else { return false };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "m4v" | "flv"
            | "mpg" | "mpeg" | "ts" | "m2ts" | "3gp" | "ogv" | "asf" | "vob"
            | "mp3" | "flac" | "wav" | "m4a" | "ogg" | "wma" | "aac" | "opus"
    )
}

/// RAII guard pairing `CoInitializeEx(COINIT_APARTMENTTHREADED)` with `CoUninitialize`.
struct ComGuard(bool);

impl ComGuard {
    fn enter() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize(); }
        }
    }
}

fn read_duration(path: &Path) -> Option<u64> {
    let wide = w(&path.to_string_lossy());
    let item: IShellItem2 = unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()?;
    let val = unsafe { item.GetUInt64(&PKEY_MEDIA_DURATION) }.ok()?;
    (val > 0).then_some(val)
}

fn cache_get(key: &CacheKey) -> Option<Option<u64>> {
    cache().lock().ok()?.get(key).copied()
}

fn cache_put(key: CacheKey, val: Option<u64>) {
    if let Ok(mut map) = cache().lock() {
        if map.len() >= MAX_CACHE_ENTRIES {
            map.clear();
        }
        map.insert(key, val);
    }
}

/// Fills any already-cached durations onto `rows` in place.
pub(crate) fn fill_cached(dir: &Path, rows: &mut [crate::Row]) {
    let Ok(map) = cache().lock() else { return };
    for r in rows.iter_mut() {
        if r.hdr || r.dir || r.duration.is_some() || !is_media_file(&r.name) {
            continue;
        }
        let key = (exact::row_path(dir, &r.name), r.size, r.time);
        if let Some(Some(d)) = map.get(&key) {
            r.duration = Some(*d);
        }
    }
}

/// Background-scan completion payload delivered on `wm::ROWS`.
pub(crate) struct FoundDurations {
    gen: u64,
    dir: PathBuf,
    entries: Vec<(String, u64, u64, Option<u64>)>,
}

/// Applies cached durations immediately and starts a background scan for uncached local media rows.
pub(crate) fn ensure_durations(h: windows_sys::Win32::Foundation::HWND) {
    if crate::desk() || SORT_COL.load(Relaxed) != DURATION_COL {
        return;
    }
    let dir = crate::cur_dir();
    if dir.as_os_str().is_empty() || crate::no_folder(&dir) || crate::zipx::split_zip(&dir).is_some() {
        return;
    }
    let mut missing: Vec<(String, u64, u64)> = Vec::new();
    let mut filled_any = false;
    ST.with_borrow_mut(|st| {
        if st.dir != dir {
            return;
        }
        for r in st.rows.iter_mut().chain(st.hidden.iter_mut().flatten()) {
            if r.hdr || r.dir || r.avail == availability::ONLINE || !is_media_file(&r.name) {
                continue;
            }
            let key = (exact::row_path(&dir, &r.name), r.size, r.time);
            match cache_get(&key) {
                Some(Some(d)) => {
                    if r.duration != Some(d) {
                        r.duration = Some(d);
                        filled_any = true;
                    }
                }
                Some(None) => {}
                None => missing.push((r.name.clone(), r.size, r.time)),
            }
        }
    });
    if filled_any {
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetTimer(h, RESORT_TIMER, 120, None); }
    }
    if missing.is_empty() {
        return;
    }
    let gen = SCAN_GEN.fetch_add(1, Relaxed) + 1;
    let hw = h as isize;
    let _ = std::thread::Builder::new().spawn(move || {
        let _com = ComGuard::enter();
        let mut entries = Vec::with_capacity(missing.len());
        for (name, size, time) in missing {
            if SCAN_GEN.load(Relaxed) != gen {
                return;
            }
            let path = exact::row_path(&dir, &name);
            let dur = read_duration(&path);
            cache_put((path, size, time), dur);
            entries.push((name, size, time, dur));
        }
        if SCAN_GEN.load(Relaxed) == gen && !entries.is_empty() {
            let _ = wm::ROWS.post(hw, listing::Answer::Durations(FoundDurations { gen, dir, entries }));
        }
    });
}

/// Applies completed media durations to the active directory and schedules a re-sort if anything changed.
pub(crate) fn apply_durations(h: windows_sys::Win32::Foundation::HWND, found: FoundDurations) {
    if found.gen != SCAN_GEN.load(Relaxed) || crate::desk() {
        return;
    }
    let mut changed = false;
    ST.with_borrow_mut(|st| {
        if st.dir != found.dir {
            return;
        }
        let lookup: HashMap<(&str, u64, u64), Option<u64>> = found
            .entries
            .iter()
            .map(|(n, s, t, d)| ((n.as_str(), *s, *t), *d))
            .collect();
        for r in st.rows.iter_mut().chain(st.hidden.iter_mut().flatten()) {
            if r.hdr || r.dir {
                continue;
            }
            if let Some(Some(dur)) = lookup.get(&(r.name.as_str(), r.size, r.time)) {
                if r.duration != Some(*dur) {
                    r.duration = Some(*dur);
                    changed = true;
                }
            }
        }
    });
    if changed && SORT_COL.load(Relaxed) == DURATION_COL && !crate::ui::searching() {
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetTimer(h, RESORT_TIMER, 120, None); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_common_media_extensions_case_insensitively() {
        assert!(is_media_file("clip.mp4"));
        assert!(is_media_file(r"C:\Videos\MOVIE.MKV"));
        assert!(is_media_file("song.flac"));
        assert!(!is_media_file("notes.txt"));
        assert!(!is_media_file("noext"));
        assert!(!is_media_file("video."));
    }

    #[test]
    fn labels_are_non_empty() {
        assert!(!created_label().is_empty());
        assert!(!duration_label().is_empty());
    }
}
