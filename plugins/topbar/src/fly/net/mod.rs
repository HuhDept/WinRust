//! The panel of the top bar's network speed: the last minute as a graph, the apps that use the network, how much went
//! through today and this month, and the connection itself.

use super::*;
use std::sync::Mutex;

mod apps;
mod link;
mod usage;
pub(in crate::fly) use apps::AppRate;
pub(in crate::fly) use link::LinkInfo;

pub(super) const W: i32 = 340; // logical px
pub(super) const GRAPH: (i32, i32) = (66, 146); // its top and bottom
pub(super) const APPS_Y: i32 = 158;
pub(super) const ROW: i32 = 30;
pub(super) const APPS: usize = 5;
pub(super) const POINTS: usize = 60; // seconds in the graph

/// The seconds kept for the graph: (down, up) in bytes a second, the newest last.
static PAST: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

/// What the panel draws.
pub(in crate::fly) struct View {
    pub(in crate::fly) past: Vec<(u64, u64)>,
    pub(in crate::fly) apps: Option<Vec<AppRate>>, // None: Windows does not tell this program
    pub(in crate::fly) today: (u64, u64),
    pub(in crate::fly) month: (u64, u64),
    pub(in crate::fly) link: LinkInfo,
}

fn push(past: &mut Vec<(u64, u64)>, now: (u64, u64)) {
    if past.len() >= POINTS { past.drain(..=past.len() - POINTS); }
    past.push(now);
}

/// Once a second from the top bar: the traffic counted so far and the speed now.
pub(crate) fn sample(total: (u64, u64), now: (u64, u64)) {
    push(&mut PAST.lock().unwrap(), now);
    usage::add(total);
    if !is_open(Kind::Net) { closed(); }
}

/// The panel opens: the apps are watched and the connection is looked up while it is there.
pub(super) fn opened() {
    if PREVIEW.load(Relaxed) { return sample_all(); }
    apps::watch(true);
    link::ask();
}

pub(super) fn closed() { apps::watch(false); }

/// Once a second while it is open.
pub(super) fn tick() {
    if PREVIEW.load(Relaxed) { return; }
    apps::read();
    link::ask();
}

pub(in crate::fly) fn view() -> View {
    let (today, month) = usage::now();
    View { past: PAST.lock().unwrap().clone(), apps: apps::list(), today, month, link: link::last() }
}

/// The y of what stands below the apps: the traffic's card, the connection's rows and the panel's height.
pub(in crate::fly) fn below(apps: bool) -> (i32, i32, i32) {
    let y = if apps { APPS_Y + 24 + ROW * APPS as i32 + 8 } else { APPS_Y };
    (y, y + 72, y + 72 + 4 * 22 + 10 + 44)
}

pub(super) fn size() -> (i32, i32) { (W, below(apps::allowed()).2) }

/// "1.2 MB/s".
pub(in crate::fly) fn speed(b: u64) -> String { format!("{}/s", amount(b)) }

/// "640 KB", "1.2 GB".
pub(in crate::fly) fn amount(b: u64) -> String {
    let (mut v, mut u) = (b as f64, 0);
    while v >= 1000.0 && u < 4 { v /= 1024.0; u += 1; }
    let unit = ["B", "KB", "MB", "GB", "TB"][u];
    if u >= 2 && v < 9.95 { format!("{v:.1} {unit}") } else { format!("{v:.0} {unit}") }
}

/// Made-up numbers for a picture.
fn sample_all() {
    let wave = |i: usize, k: f64, top: f64| ((((i as f64 * k).sin() + (i as f64 * k * 2.7).cos()) * 0.25 + 0.5) * top) as u64;
    *PAST.lock().unwrap() = (0..POINTS).map(|i| (wave(i, 0.21, 6_200_000.0), wave(i, 0.33, 900_000.0))).collect();
    apps::sample();
    usage::sample();
    link::sample();
}

#[test]
fn the_graph_keeps_one_minute() {
    let mut v = Vec::new();
    for i in 0..100 { push(&mut v, (i, 0)); }
    assert_eq!((v.len(), v[0].0, v[59].0), (POINTS, 40, 99));
}

#[test]
fn amounts_are_short() {
    assert_eq!([0, 999, 1000, 640 * 1024, 1_300_000, 52_428_800, 3 << 30].map(amount), ["0 B", "999 B", "1 KB", "640 KB", "1.2 MB", "50 MB", "3.0 GB"]);
}
