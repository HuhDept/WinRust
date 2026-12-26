//! Open-Meteo weather on demand: a worker thread per fetch, a 15 minute cache, exponential backoff on errors and a
//! reset on network changes or resume.

use std::sync::Mutex;
use std::time::{Duration, Instant};
use winrust_common::widgets::Kind;
use super::weather_http::http_get;
use super::weather_parse::{forecast_url, geocode_url, parse_forecast, parse_geo};
use super::{lock, notify};

pub use super::weather_parse::{convert, Now, Snap};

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
}

static STATE: Mutex<State> = Mutex::new(State { snap: Snap { data: None, loading: false, error: false, fetched: 0 }, loading: false, failures: 0, next: None, geo: None });

pub fn snapshot() -> Snap {
    lock(&STATE).snap.clone()
}

/// Starts a fetch if the cache is empty or expired and no fetch is running.
pub fn tick() {
    if !crate::app::widget_state(Kind::Weather).on {
        return;
    }
    let loc = crate::app::weather_location();
    let mut st = lock(&STATE);
    if st.loading {
        return;
    }
    let changed = st.geo.as_ref().is_some_and(|g| g.location != loc);
    let geo = st.geo.take().filter(|g| g.location == loc);
    let due = changed || match st.next {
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
    if !had_data {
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
        // a location edit also drops the resolved coordinates
        let loc = crate::app::weather_location();
        if st.geo.as_ref().is_some_and(|g| g.location != loc) {
            st.geo = None;
        }
    }
    tick();
}

fn spawn_fetch(loc: String) {
    let spawned = std::thread::Builder::new().name("widgets-weather".into()).spawn(move || {
        let geo = {
            let cached = {
                let st = lock(&STATE);
                st.geo.as_ref().filter(|g| g.location == loc).map(|g| (g.lat, g.lon))
            };
            match cached {
                Some(pair) => Some(pair),
                None => {
                    let url = geocode_url(&loc);
                    http_get(&url).ok().and_then(|t| parse_geo(&t))
                }
            }
        };
        let now = geo.and_then(|(lat, lon)| {
            let url = forecast_url(lat, lon);
            http_get(&url).ok().and_then(|t| parse_forecast(&t))
        });
        let mut st = lock(&STATE);
        st.loading = false;
        st.snap.loading = false;
        match now {
            Some(n) => {
                if st.geo.as_ref().is_none_or(|g| g.location != loc) {
                    if let Some((lat, lon)) = geo {
                        st.geo = Some(Geo { location: loc, lat, lon });
                    }
                }
                st.snap.data = Some(n);
                st.snap.error = false;
                st.snap.fetched = unix_now();
                st.failures = 0;
                st.next = Some(Instant::now() + Duration::from_secs(15 * 60));
            }
            None => {
                st.snap.error = true;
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
        st.loading = false;
        st.snap.loading = false;
        st.snap.error = true;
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
