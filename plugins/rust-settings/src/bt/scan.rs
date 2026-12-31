//! Looking for devices in range: each one is listed as soon as Windows sees it, classic and Low Energy.

use super::{Dev, Search, State, low_energy_filter, merge, props, read_dev, with};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use windows::{
    Devices::{
        Bluetooth::BluetoothDevice,
        Enumeration::{DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DeviceWatcher, DeviceWatcherStatus},
    },
    Foundation::TypedEventHandler,
    core::{HSTRING, Ref, Result},
};

const LONGEST: Duration = Duration::from_secs(30);

static FOUND: Mutex<Vec<DeviceInformation>> = Mutex::new(vec![]);
/// The number of the search that runs; another number ends it.
static CURRENT: AtomicU32 = AtomicU32::new(0);

fn is(d: &DeviceInformation, id: &HSTRING) -> bool {
    d.Id().is_ok_and(|i| i == *id)
}

/// What the search knows about `id`: pairing starts from it without asking Windows for the device again.
pub(super) fn found(id: &str) -> Option<DeviceInformation> {
    FOUND.lock().ok()?.iter().find(|d| is(d, &HSTRING::from(id))).cloned()
}

/// Changes the devices found and shows the list when a visible part of it is different.
fn change(search: u32, done: fn(), f: impl FnOnce(&mut Vec<DeviceInformation>)) {
    let changed = FOUND.lock().is_ok_and(|mut all| {
        if CURRENT.load(Relaxed) != search {
            return false;
        }
        f(&mut all);
        let mut list: Vec<Dev> = vec![];
        // in the order they were found: a row does not move away from the pointer
        for d in all.iter().filter_map(|d| read_dev(d, false)) {
            merge(&mut list, d);
        }
        with(|s| CURRENT.load(Relaxed) == search && std::mem::replace(&mut s.nearby, list) != s.nearby) == Some(true)
    });
    if changed {
        done();
    }
}

fn watch(filter: &HSTRING, search: u32, done: fn()) -> Result<DeviceWatcher> {
    let w = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(filter, &props(), DeviceInformationKind::AssociationEndpoint)?;
    w.Added(&TypedEventHandler::new(move |_, d: Ref<DeviceInformation>| {
        if let Some(d) = d.as_ref() {
            let id = d.Id()?;
            change(search, done, |all| {
                all.retain(|o| !is(o, &id));
                all.push(d.clone());
            });
        }
        Ok(())
    }))?;
    // the name often comes after the device
    w.Updated(&TypedEventHandler::new(move |_, u: Ref<DeviceInformationUpdate>| {
        if let Some(u) = u.as_ref() {
            let id = u.Id()?;
            change(search, done, |all| {
                if let Some(d) = all.iter().find(|o| is(o, &id)) {
                    let _ = d.Update(u);
                }
            });
        }
        Ok(())
    }))?;
    w.Removed(&TypedEventHandler::new(move |_, u: Ref<DeviceInformationUpdate>| {
        if let Some(u) = u.as_ref() {
            let id = u.Id()?;
            change(search, done, |all| all.retain(|o| !is(o, &id)));
        }
        Ok(())
    }))?;
    w.Start()?;
    Ok(w)
}

pub fn picker_open() -> bool {
    with(|s| s.search != Search::Folded) == Some(true)
}

/// Both the dock and Settings open this picker. Reopening a live search must not cancel it.
pub fn find(done: fn()) {
    with(|s| {
        if s.search != Search::Running && !s.doing.iter().any(|&(_, what)| what == super::Doing::Pairing) {
            wait_for_radio(s);
        }
    });
    start_if_ready(done);
    done();
}

pub(super) fn wait_for_radio(s: &mut State) {
    end(s);
    s.search = Search::Waiting;
    s.nearby.retain(|d| s.doing.iter().any(|(id, _)| *id == d.id));
}

/// Leaving the picker cancels discovery, not a pairing already in progress.
pub fn fold() {
    if let Ok(mut all) = FOUND.lock() {
        all.clear();
        with(|s| {
            end(s);
            s.search = Search::Folded;
            s.nearby.retain(|d| s.doing.iter().any(|(id, _)| *id == d.id));
        });
    }
}

/// Ends the search: while the radio looks for devices, pairing and connecting are slow or fail.
pub fn stop() {
    with(end);
}

fn end(s: &mut State) {
    if matches!(s.search, Search::Running | Search::Waiting) {
        s.search = Search::Stopped;
        CURRENT.fetch_add(1, Relaxed);
    }
}

/// EnumerationCompleted ends the initial snapshot, not discovery. Devices entering pairing mode still raise Added.
fn listening(status: DeviceWatcherStatus) -> bool {
    status == DeviceWatcherStatus::Started || status == DeviceWatcherStatus::EnumerationCompleted
}

fn discover(search: u32, done: fn()) -> Search {
    if !crate::com::hold_mta() { return Search::Incomplete; }
    change(search, done, Vec::clear);
    let filters = [BluetoothDevice::GetDeviceSelectorFromPairingState(false), low_energy_filter(false)];
    let mut watchers = filters.map(|filter| {
        if CURRENT.load(Relaxed) != search { return None; }
        watch(&filter.ok()?, search, done).ok()
    });
    let t0 = Instant::now();
    while CURRENT.load(Relaxed) == search && t0.elapsed() < LONGEST {
        for w in &mut watchers {
            if w.as_ref().is_some_and(|w| !w.Status().is_ok_and(listening)) {
                *w = None;
            }
        }
        if watchers.iter().all(Option::is_none) { break; }
        std::thread::sleep(Duration::from_millis(100));
    }
    for w in watchers.iter().flatten() {
        let _ = w.Stop();
    }
    if watchers.iter().all(Option::is_some) { Search::Ended } else { Search::Incomplete }
}

/// Claim a pending request once, whether the click or the first radio reading arrived first.
pub(super) fn start_if_ready(done: fn()) {
    let Some(Some(search)) = with(|s| {
        if s.search != Search::Waiting || s.bt != Some(true) { return None; }
        s.search = Search::Running;
        Some(CURRENT.fetch_add(1, Relaxed).wrapping_add(1))
    }) else { return };
    std::thread::spawn(move || {
        let outcome = discover(search, done);
        with(|s| {
            if CURRENT.load(Relaxed) == search {
                CURRENT.fetch_add(1, Relaxed);
                s.search = outcome;
            }
        });
        done();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bt::{Doing, state};

    #[test]
    fn devices_can_arrive_after_initial_enumeration_but_not_after_abort() {
        assert!(listening(DeviceWatcherStatus::Started));
        assert!(listening(DeviceWatcherStatus::EnumerationCompleted));
        assert!(!listening(DeviceWatcherStatus::Aborted));
        assert!(!listening(DeviceWatcherStatus::Stopped));
    }

    #[test]
    fn folding_ends_the_search_and_keeps_only_a_device_being_paired() {
        let dev = |id: &str| Dev { id: id.into(), ..Dev::default() };
        let search = CURRENT.load(Relaxed);
        with(|s| {
            s.search = Search::Running;
            (s.nearby, s.doing) = (vec![dev("a"), dev("b")], vec![("b".into(), Doing::Pairing)]);
        });
        fold();
        let s = state();
        assert_eq!((s.search, s.nearby, s.doing), (Search::Folded, vec![dev("b")], vec![("b".into(), Doing::Pairing)]));
        assert_ne!(CURRENT.load(Relaxed), search, "the thread of the search sees that it ended");
        change(search, || panic!("a late find is dropped"), |_| panic!("a late find is dropped"));
        with(|s| (s.nearby, s.doing) = (vec![], vec![]));
    }
}
