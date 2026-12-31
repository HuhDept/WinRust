//! Opt-in GitHub user summary: public repo/follower counts fetched on demand, cached on disk for 30 minutes.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use winrust_common::widgets::Kind;
use super::weather_http::http_get;
use super::{lock, notify};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub login: String,
    pub name: String,
    pub repos: u32,
    pub followers: u32,
    pub following: u32,
    /// Unix seconds when this summary was fetched.
    pub fetched: u64,
}

#[derive(Clone, Default)]
pub struct Snap {
    pub enabled: bool,
    pub user: String,
    pub data: Option<Stats>,
    pub loading: bool,
    pub error: bool,
}

struct Inner {
    snap: Snap,
    loading: bool,
    failures: u32,
    next: Option<Instant>,
}

static STATE: Mutex<Inner> = Mutex::new(Inner { snap: Snap { enabled: false, user: String::new(), data: None, loading: false, error: false }, loading: false, failures: 0, next: None });

pub fn snapshot() -> Snap {
    lock(&STATE).snap.clone()
}

fn cache_file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"WinRust\desktop-widgets\github.txt"))
}

fn save_cache(user: &str, s: &Stats) {
    let Some(p) = cache_file() else { return };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let text = format!(
        "user={user}\nlogin={}\nname={}\nrepos={}\nfollowers={}\nfollowing={}\nfetched={}\n",
        s.login.replace(['\r', '\n'], " "),
        s.name.replace(['\r', '\n'], " "),
        s.repos,
        s.followers,
        s.following,
        s.fetched
    );
    let _ = std::fs::write(p, text);
}

fn load_cache(user: &str) -> Option<Stats> {
    let text = std::fs::read_to_string(cache_file()?).ok()?;
    let mut map = std::collections::HashMap::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    if map.get("user")? != user {
        return None;
    }
    Some(Stats {
        login: map.get("login").cloned().unwrap_or_default(),
        name: map.get("name").cloned().unwrap_or_default(),
        repos: map.get("repos")?.parse().ok()?,
        followers: map.get("followers")?.parse().ok()?,
        following: map.get("following")?.parse().ok()?,
        fetched: map.get("fetched")?.parse().ok()?,
    })
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Applies the opt-in switch and username from settings.
pub fn configure(enabled: bool, user: String) {
    let mut st = lock(&STATE);
    let changed = st.snap.enabled != enabled || st.snap.user != user;
    if changed {
        let keep = st.snap.enabled && st.snap.user == user && enabled;
        if !keep {
            st.snap.data = None;
        }
        st.snap.enabled = enabled;
        st.snap.user = user;
        st.snap.error = false;
        st.snap.loading = false;
        st.loading = false;
        st.failures = 0;
        st.next = None;
    }
    drop(st);
    if changed {
        notify(Kind::GitHub);
    }
    tick();
}

/// Called from the host's 15-second tick; starts a fetch only when enabled, due and not already loading.
pub fn tick() {
    let user = {
        let mut st = lock(&STATE);
        if !st.snap.enabled || st.snap.user.is_empty() || st.loading {
            return;
        }
        if st.next.is_some_and(|t| Instant::now() < t) {
            return;
        }
        st.loading = true;
        st.snap.loading = true;
        st.snap.user.clone()
    };
    let spawned = std::thread::Builder::new().name("widgets-github".into()).spawn(move || {
        let cached = load_cache(&user);
        let now = unix_now();
        let fresh = cached.as_ref().is_some_and(|c| now.saturating_sub(c.fetched) < 30 * 60);
        let result = if fresh {
            cached
        } else {
            http_get(&format!("https://api.github.com/users/{}", pct(&user))).ok().and_then(|t| parse_user(&t))
        };
        let mut st = lock(&STATE);
        st.loading = false;
        st.snap.loading = false;
        match result {
            Some(mut s) if s.login.eq_ignore_ascii_case(&user) || s.login.is_empty() => {
                if s.login.is_empty() {
                    s.login = user.clone();
                }
                if !fresh {
                    save_cache(&user, &s);
                }
                let wait = (s.fetched + 30 * 60).saturating_sub(now).max(60);
                st.snap.data = Some(s);
                st.snap.error = false;
                st.failures = 0;
                st.next = Some(Instant::now() + Duration::from_secs(wait));
            }
            _ => {
                st.snap.error = true;
                st.failures = st.failures.saturating_add(1);
                st.next = Some(Instant::now() + Duration::from_secs(backoff_secs(st.failures)));
            }
        }
        drop(st);
        notify(Kind::GitHub);
    });
    if spawned.is_err() {
        let mut st = lock(&STATE);
        st.loading = false;
        st.snap.loading = false;
        st.next = Some(Instant::now() + Duration::from_secs(60));
    }
}

/// A manual Refresh: drop the schedule and backoff and fetch now.
pub fn refresh() {
    {
        let mut st = lock(&STATE);
        st.next = None;
        st.failures = 0;
    }
    tick();
}

pub fn backoff_secs(failures: u32) -> u64 {
    (60u64 << failures.saturating_sub(1).min(5)).min(30 * 60)
}

fn pct(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn json_string(s: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let i = s.find(&pat)? + pat.len();
    let r = s[i..].trim_start().strip_prefix(':')?.trim_start();
    let r = r.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = r.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => {
                if let Some(n) = chars.next() {
                    match n {
                        'n' | 'r' | 't' => out.push(' '),
                        'u' => {
                            let hex: String = chars.by_ref().take(4).collect();
                            if let Ok(v) = u32::from_str_radix(&hex, 16) {
                                if let Some(ch) = char::from_u32(v) {
                                    out.push(ch);
                                }
                            }
                        }
                        other => out.push(other),
                    }
                }
            }
            c => out.push(c),
        }
    }
    None
}

fn json_u32(s: &str, key: &str) -> Option<u32> {
    let pat = format!("\"{key}\"");
    let i = s.find(&pat)? + pat.len();
    let r = s[i..].trim_start().strip_prefix(':')?.trim_start();
    let digits: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

pub fn parse_user(text: &str) -> Option<Stats> {
    let login = json_string(text, "login")?;
    Some(Stats {
        login,
        name: json_string(text, "name").unwrap_or_default(),
        repos: json_u32(text, "public_repos").unwrap_or(0),
        followers: json_u32(text, "followers").unwrap_or(0),
        following: json_u32(text, "following").unwrap_or(0),
        fetched: unix_now(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_github_user_and_backoff() {
        let j = r#"{"login":"octocat","id":1,"name":"The Octocat","public_repos":8,"followers":123,"following":9}"#;
        let s = parse_user(j).unwrap();
        assert_eq!((s.login.as_str(), s.name.as_str(), s.repos, s.followers, s.following), ("octocat", "The Octocat", 8, 123, 9));
        assert_eq!(pct("a-b c"), "a-b%20c");
        assert_eq!((backoff_secs(1), backoff_secs(3), backoff_secs(20)), (60, 240, 1800));
    }
}
