//! Looking for devices in range: each one is listed as soon as Windows sees it, classic and Low Energy.

use super::{Dev, low_energy_filter, merge, props, read_dev, with};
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

/// What the search knows about `id`: pairing starts from it without asking Windows for the device again.
pub(super) fn found(id: &str) -> Option<DeviceInformation> {
    FOUND.lock().ok()?.iter().find(|d| d.Id().is_ok_and(|i| i == id)).cloned()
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
        with(|s| std::mem::replace(&mut s.nearby, list) != s.nearby) == Some(true)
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
                all.retain(|o| !o.Id().is_ok_and(|o| o == id));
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
                if let Some(d) = all.iter().find(|o| o.Id().is_ok_and(|o| o == id)) {
                    let _ = d.Update(u);
                }
            });
        }
        Ok(())
    }))?;
    w.Removed(&TypedEventHandler::new(move |_, u: Ref<DeviceInformationUpdate>| {
        if let Some(u) = u.as_ref() {
            let id = u.Id()?;
            change(search, done, |all| all.retain(|o| !o.Id().is_ok_and(|o| o == id)));
        }
        Ok(())
    }))?;
    w.Start()?;
    Ok(w)
}

/// A click on "Find devices": unfolds the list and searches, or ends the search and folds the list away.
pub fn unfold(done: fn()) {
    let open = with(|s| {
        s.open = !s.open;
        s.open
    });
    if open == Some(true) {
        scan(done);
    } else {
        fold();
    }
    done();
}

/// Ends the search and folds its list away: also when the page is left or the radio goes off. Pairing, connecting and
/// removing go on to their end, which the bottom bar shows on any page.
pub fn fold() {
    with(|s| s.open = false);
    stop();
    clear();
}

/// Empties the list; a device being paired stays until that ends.
fn clear() {
    if let Ok(mut all) = FOUND.lock() {
        all.clear();
        with(|s| {
            let doing = std::mem::take(&mut s.doing);
            s.nearby.retain(|d| doing.iter().any(|(id, _)| *id == d.id));
            (s.doing, s.scanned) = (doing, false);
        });
    }
}

/// Looks for devices in range until Windows has asked them all, 30 seconds at most.
pub(super) fn scan(done: fn()) {
    if with(|s| std::mem::replace(&mut s.scanning, true)) != Some(false) {
        return;
    }
    let search = CURRENT.fetch_add(1, Relaxed) + 1;
    std::thread::spawn(move || {
        change(search, done, Vec::clear);
        let filters = [BluetoothDevice::GetDeviceSelectorFromPairingState(false), low_energy_filter(false)];
        let watchers: Vec<_> = filters.into_iter().filter_map(|f| watch(&f.ok()?, search, done).ok()).collect();
        let t0 = Instant::now();
        while CURRENT.load(Relaxed) == search && t0.elapsed() < LONGEST {
            if !watchers.iter().any(|w| w.Status().is_ok_and(|s| s == DeviceWatcherStatus::Started)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        for w in &watchers {
            let _ = w.Stop();
        }
        if CURRENT.compare_exchange(search, search + 1, Relaxed, Relaxed).is_ok() {
            with(|s| (s.scanning, s.scanned) = (false, true));
        }
        done();
    });
}

/// Ends the search: while the radio looks for devices, pairing and connecting are slow or fail.
pub fn stop() {
    with(|s| {
        if std::mem::take(&mut s.scanning) {
            CURRENT.fetch_add(1, Relaxed);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bt::{Doing, state};

    #[test]
    fn folding_ends_the_search_and_keeps_only_a_device_being_paired() {
        let dev = |id: &str| Dev { id: id.into(), ..Dev::default() };
        let search = CURRENT.load(Relaxed);
        with(|s| {
            (s.open, s.scanning, s.scanned) = (true, true, true);
            (s.nearby, s.doing) = (vec![dev("a"), dev("b")], vec![("b".into(), Doing::Pairing)]);
        });
        fold();
        let s = state();
        assert_eq!((s.open, s.scanning, s.scanned), (false, false, false));
        assert_eq!((s.nearby, s.doing), (vec![dev("b")], vec![("b".into(), Doing::Pairing)]));
        assert_ne!(CURRENT.load(Relaxed), search, "the thread of the search sees that it ended");
        change(search, || panic!("a late find is dropped"), |_| panic!("a late find is dropped"));
        with(|s| (s.nearby, s.doing) = (vec![], vec![]));
    }
}
