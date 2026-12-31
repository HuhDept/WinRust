//! Background snapshots for the Power & storage page: keeps Win32 power and drive queries off the UI thread.
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering::{Acquire, SeqCst}},
};
use crate::{disk, power, power_mode};

#[derive(Clone)]
pub(crate) struct PowerSnap {
    pub battery: String,
    pub plan: String,
    pub screen: String,
    pub sleep: String,
    pub mode_text: String,
    pub mode_choosable: bool,
    pub saver_at: Option<u32>,
    pub saver_text: String,
    pub lid_actions: Option<power::LidActions>,
    pub lid_battery_text: String,
    pub lid_ac_text: String,
}

pub(crate) type DriveEntry = (char, u64, u64, Option<String>);

static POWER_BUSY: AtomicBool = AtomicBool::new(false);
static DRIVES_BUSY: AtomicBool = AtomicBool::new(false);
static POWER_GEN: AtomicU64 = AtomicU64::new(0);
static POWER_SNAP: Mutex<Option<PowerSnap>> = Mutex::new(None);
static DRIVES_SNAP: Mutex<Option<Vec<DriveEntry>>> = Mutex::new(None);

struct BusyGuard(&'static AtomicBool);

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.store(false, SeqCst);
    }
}

fn try_begin(flag: &'static AtomicBool) -> Option<BusyGuard> {
    if flag.swap(true, SeqCst) {
        return None;
    }
    Some(BusyGuard(flag))
}

fn read_power() -> PowerSnap {
    let (mode_text, mode_choosable) = power_mode::snapshot();
    let saver_at = power::saver_at();
    let lid_actions = power::lid_actions();
    PowerSnap {
        battery: power::battery_text(),
        plan: power::plan_text(),
        screen: power::timeout_text(power::Timeout::Screen),
        sleep: power::timeout_text(power::Timeout::Sleep),
        mode_text,
        mode_choosable,
        saver_at,
        saver_text: saver_at.map_or_else(|| "?".into(), |_| power::saver_text()),
        lid_actions,
        lid_battery_text: if lid_actions.is_some() { power::lid_text(true) } else { "?".into() },
        lid_ac_text: if lid_actions.is_some() { power::lid_text(false) } else { "?".into() },
    }
}

fn read_drives() -> Vec<DriveEntry> {
    power::drives()
        .into_iter()
        .map(|(l, free, total)| {
            let label = disk::text(l, total);
            (l, free, total, label)
        })
        .collect()
}

fn bump_gen(slot: &Mutex<Option<PowerSnap>>, power_gen: &AtomicU64) -> u64 {
    // Hold the cache lock while advancing generation so a racing commit cannot land after invalidation returns.
    let _guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    power_gen.fetch_add(1, SeqCst) + 1
}

fn commit_power(slot: &Mutex<Option<PowerSnap>>, power_gen: &AtomicU64, read_gen: u64, snap: PowerSnap) -> bool {
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    if power_gen.load(Acquire) != read_gen {
        return false;
    }
    *guard = Some(snap);
    true
}

fn run_power_loop(
    slot: &Mutex<Option<PowerSnap>>,
    power_gen: &AtomicU64,
    guard: &mut Option<BusyGuard>,
    busy: &'static AtomicBool,
    mut read: impl FnMut() -> PowerSnap,
    done: impl Fn(),
) {
    loop {
        let read_gen = power_gen.load(SeqCst);
        let snap = read();
        if commit_power(slot, power_gen, read_gen, snap) {
            done();
            // Drop the guard before re-checking so a returning worker cannot clear another worker's flag.
            drop(guard.take());
            if power_gen.load(SeqCst) == read_gen {
                return;
            }
            let Some(next) = try_begin(busy) else {
                return;
            };
            *guard = Some(next);
        }
    }
}

/// Starts a background refresh of Windows power settings if one is not already running.
pub(crate) fn refresh_power(done: impl Fn() + Send + 'static) {
    let Some(guard) = try_begin(&POWER_BUSY) else { return };
    if std::thread::Builder::new().name("power-refresh".into()).spawn(move || {
        let mut guard = Some(guard);
        run_power_loop(&POWER_SNAP, &POWER_GEN, &mut guard, &POWER_BUSY, read_power, done);
    }).is_err() {
        // Guard drops on error and clears POWER_BUSY.
    }
}

/// Starts a background refresh of fixed drives and disk model names if one is not already running.
pub(crate) fn refresh_drives(done: impl FnOnce() + Send + 'static) {
    let Some(guard) = try_begin(&DRIVES_BUSY) else { return };
    if std::thread::Builder::new().name("drives-refresh".into()).spawn(move || {
        let _guard = guard;
        let drives = read_drives();
        *DRIVES_SNAP.lock().unwrap_or_else(|e| e.into_inner()) = Some(drives);
        done();
    }).is_err() {
        // Guard drops on error and clears DRIVES_BUSY.
    }
}

/// Marks any in-flight power read stale and triggers a fresh background read.
pub(crate) fn changed(done: impl Fn() + Send + 'static) {
    bump_gen(&POWER_SNAP, &POWER_GEN);
    refresh_power(done);
}

pub(crate) fn power_snapshot() -> Option<PowerSnap> {
    POWER_SNAP.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub(crate) fn drives_snapshot() -> Option<Vec<DriveEntry>> {
    DRIVES_SNAP.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn loading_text() -> String {
    tr!("rust_settings.measuring").into()
}

fn field_from(snap: Option<&PowerSnap>, fallback: impl FnOnce() -> String, get: impl FnOnce(&PowerSnap) -> &str) -> String {
    snap.map_or_else(fallback, |s| get(s).to_string())
}

fn field(get: impl FnOnce(&PowerSnap) -> &str) -> String {
    let guard = POWER_SNAP.lock().unwrap_or_else(|e| e.into_inner());
    field_from(guard.as_ref(), loading_text, get)
}

pub(crate) fn battery_text() -> String {
    field(|s| &s.battery)
}

pub(crate) fn plan_text() -> String {
    field(|s| &s.plan)
}

pub(crate) fn mode_text() -> String {
    field(|s| &s.mode_text)
}

pub(crate) fn screen_text() -> String {
    field(|s| &s.screen)
}

pub(crate) fn sleep_text() -> String {
    field(|s| &s.sleep)
}

pub(crate) fn saver_text() -> String {
    field(|s| &s.saver_text)
}

pub(crate) fn lid_battery_text() -> String {
    field(|s| &s.lid_battery_text)
}

pub(crate) fn lid_ac_text() -> String {
    field(|s| &s.lid_ac_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier, atomic::{AtomicUsize, Ordering::AcqRel}};

    fn fake_snap(plan: &str) -> PowerSnap {
        PowerSnap {
            battery: "100%".into(),
            plan: plan.into(),
            screen: "5 min".into(),
            sleep: "15 min".into(),
            mode_text: "Balanced".into(),
            mode_choosable: true,
            saver_at: Some(20),
            saver_text: "20%".into(),
            lid_actions: None,
            lid_battery_text: "?".into(),
            lid_ac_text: "?".into(),
        }
    }

    #[test]
    fn single_flight_guard_blocks_overlap_and_resets_on_drop() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        let first = try_begin(&FLAG);
        assert!(first.is_some());
        assert!(try_begin(&FLAG).is_none());
        drop(first);
        assert!(!FLAG.load(SeqCst));
        assert!(try_begin(&FLAG).is_some());
    }

    #[test]
    fn stale_power_read_is_discarded_and_refreshed_when_gen_changes_mid_read() {
        static BUSY: AtomicBool = AtomicBool::new(false);
        let slot = Arc::new(Mutex::new(Some(fake_snap("Initial"))));
        let power_gen = Arc::new(AtomicU64::new(0));
        let entered = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));
        let calls = Arc::new(AtomicUsize::new(0));
        let notified = Arc::new(AtomicUsize::new(0));

        let (s, g, e, r, c, n_done) = (
            Arc::clone(&slot),
            Arc::clone(&power_gen),
            Arc::clone(&entered),
            Arc::clone(&release),
            Arc::clone(&calls),
            Arc::clone(&notified),
        );
        let mut guard = try_begin(&BUSY);
        assert!(guard.is_some());
        let worker = std::thread::spawn(move || {
            run_power_loop(
                &s,
                &g,
                &mut guard,
                &BUSY,
                || {
                    let n = c.fetch_add(1, AcqRel);
                    if n == 0 {
                        e.wait();
                        r.wait();
                        fake_snap("Stale")
                    } else {
                        fake_snap("Fresh")
                    }
                },
                || { n_done.fetch_add(1, AcqRel); },
            );
        });

        entered.wait();
        bump_gen(&slot, &power_gen);
        release.wait();

        worker.join().unwrap();
        assert_eq!(notified.load(Acquire), 1);
        assert_eq!(calls.load(Acquire), 2);
        assert_eq!(slot.lock().unwrap().as_ref().unwrap().plan, "Fresh");
        assert!(!BUSY.load(SeqCst));
    }

    #[test]
    fn commit_power_rejects_mismatched_generation() {
        let slot = Mutex::new(Some(fake_snap("Current")));
        let power_gen = AtomicU64::new(3);
        assert!(!commit_power(&slot, &power_gen, 2, fake_snap("Old")));
        assert_eq!(slot.lock().unwrap().as_ref().unwrap().plan, "Current");
        assert!(commit_power(&slot, &power_gen, 3, fake_snap("New")));
        assert_eq!(slot.lock().unwrap().as_ref().unwrap().plan, "New");
    }

    #[test]
    fn field_from_returns_fallback_when_cache_is_empty() {
        assert_eq!(field_from(None, || "Loading".into(), |s| &s.plan), "Loading");
        let snap = fake_snap("Balanced");
        assert_eq!(field_from(Some(&snap), || "Loading".into(), |s| &s.plan), "Balanced");
    }
}
