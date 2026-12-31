//! Open-Meteo weather on demand: a worker thread per fetch, a 15 minute live cache with an on-disk
//! stale snapshot fallback, exponential backoff on errors and a reset on network changes or resume.

use std::sync::Mutex;
use std::time::{Duration, Instant};
use winrust_common::widgets::Kind;
use super::weather_cache;
use super::weather_http::http_get;
use super::weather_parse::{forecast_url, geocode_url, parse_forecast, parse_geo, ClockTime};
use super::{lock, notify};

pub use super::weather_parse::{Now, Snap};

const CACHE_TTL_SECS: u64 = 15 * 60;

struct Geo {
    location: String,
    lat: f64,
    lon: f64,
}

struct State {
    snap: Snap,
    loading: bool,
    failures: u32,
    next: Option<Instant>,
    geo: Option<Geo>,
    cache_tried: bool,
    loc: String,
}

static STATE: Mutex<State> = Mutex::new(State {
    snap: Snap { data: None, loading: false, error: false, fetched: 0, updated: None, offline: false },
    loading: false,
    failures: 0,
    next: None,
    geo: None,
    cache_tried: false,
    loc: String::new(),
});

pub fn snapshot() -> Snap {
    lock(&STATE).snap.clone()
}

fn reset_for_location(st: &mut State, loc: &str) {
    st.loc = loc.to_string();
    st.geo = None;
    st.cache_tried = false;
    st.loading = false;
    st.next = None;
    st.failures = 0;
    st.snap.data = None;
    st.snap.loading = false;
    st.snap.error = false;
    st.snap.fetched = 0;
    st.snap.updated = None;
    st.snap.offline = false;
}

fn load_cache(st: &mut State, loc: &str) -> bool {
    let Some(entry) = weather_cache::load_for(loc) else { return false };
    let now = unix_now();
    let fresh = entry.fetched > 0 && now.saturating_sub(entry.fetched) < CACHE_TTL_SECS;
    st.snap.data = Some(entry.data);
    st.snap.fetched = entry.fetched;
    st.snap.updated = Some(entry.updated);
    st.snap.offline = !fresh;
    st.snap.error = false;
    if fresh {
        let remain = (entry.fetched + CACHE_TTL_SECS).saturating_sub(now).max(1);
        st.next = Some(Instant::now() + Duration::from_secs(remain));
        st.failures = 0;
    } else {
        st.next = None;
    }
    true
}

/// Starts a fetch if the cache is empty or expired and no fetch is running.
pub fn tick() {
    if !crate::app::widget_state(Kind::Weather).on {
        return;
    }
    let loc = crate::app::weather_location();
    let mut st = lock(&STATE);
    if st.loc != loc {
        reset_for_location(&mut st, &loc);
    }
    let mut loaded = false;
    if !st.cache_tried {
        st.cache_tried = true;
        if st.snap.data.is_none() {
            loaded = load_cache(&mut st, &loc);
        }
    }
    if loaded {
        drop(st);
        notify(Kind::Weather);
        st = lock(&STATE);
    }
    if st.loading {
        return;
    }
    let geo = st.geo.take().filter(|g| g.location == loc);
    let due = match st.next {
        Some(t) => Instant::now() >= t,
        None => true,
    };
    if !due {
        st.geo = geo;
        return;
    }
    st.geo = geo;
    st.loading = true;
    if st.snap.data.is_none() {
        st.snap.loading = true;
    }
    let had_data = st.snap.data.is_some();
    drop(st);
    if !had_data && !loaded {
        notify(Kind::Weather);
    }
    spawn_fetch(loc);
}

/// A network change, resume or manual Refresh: forget the schedule and backoff, fetch now.
pub fn refresh() {
    {
        let mut st = lock(&STATE);
        st.next = None;
        st.failures = 0;
        let loc = crate::app::weather_location();
        if st.geo.as_ref().is_some_and(|g| g.location != loc) {
            st.geo = None;
        }
    }
    tick();
}

fn spawn_fetch(loc: String) {
    let thread_loc = loc.clone();
    let spawned = std::thread::Builder::new().name("widgets-weather".into()).spawn(move || {
        let geo = {
            let cached = {
                let st = lock(&STATE);
                st.geo.as_ref().filter(|g| g.location == thread_loc).map(|g| (g.lat, g.lon))
            };
            match cached {
                Some(pair) => Some(pair),
                None => {
                    let url = geocode_url(&thread_loc);
                    http_get(&url).ok().and_then(|t| parse_geo(&t))
                }
            }
        };
        let fetched = geo.and_then(|(lat, lon)| {
            let url = forecast_url(lat, lon);
            let raw = http_get(&url).ok()?;
            let now = parse_forecast(&raw)?;
            Some((now, raw))
        });
        let mut st = lock(&STATE);
        // A fetch for a previous city must not disturb the new city's in-flight request or schedule.
        if st.loc != thread_loc {
            drop(st);
            return;
        }
        st.loading = false;
        st.snap.loading = false;
        match fetched {
            Some((n, raw)) => {
                if st.geo.as_ref().is_none_or(|g| g.location != thread_loc) {
                    if let Some((lat, lon)) = geo {
                        st.geo = Some(Geo { location: thread_loc.clone(), lat, lon });
                    }
                }
                let updated = ClockTime::now();
                let fetched_at = unix_now();
                weather_cache::save_for(&thread_loc, fetched_at, updated, &raw);
                st.snap.data = Some(n);
                st.snap.error = false;
                st.snap.offline = false;
                st.snap.fetched = fetched_at;
                st.snap.updated = Some(updated);
                st.failures = 0;
                st.next = Some(Instant::now() + Duration::from_secs(CACHE_TTL_SECS));
            }
            None => {
                st.snap.error = true;
                if st.snap.data.is_some() {
                    st.snap.offline = true;
                }
                st.failures = st.failures.saturating_add(1);
                let secs = backoff_secs(st.failures);
                st.next = Some(Instant::now() + Duration::from_secs(secs));
            }
        }
        drop(st);
        notify(Kind::Weather);
    });
    if spawned.is_err() {
        let mut st = lock(&STATE);
        if st.loc != loc {
            return;
        }
        st.loading = false;
        st.snap.loading = false;
        st.snap.error = true;
        if st.snap.data.is_some() {
            st.snap.offline = true;
        }
        st.next = Some(Instant::now() + Duration::from_secs(30));
        drop(st);
        notify(Kind::Weather);
    }
}

/// 30 s, 60 s, 2 min, 4 min, 8 min, then 15 min.
pub fn backoff_secs(failures: u32) -> u64 {
    let shift = failures.saturating_sub(1).min(5);
    (30u64 << shift).min(15 * 60)
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_to_fifteen_minutes() {
        assert_eq!((backoff_secs(1), backoff_secs(2), backoff_secs(4), backoff_secs(30)), (30, 60, 240, 900));
    }
}
