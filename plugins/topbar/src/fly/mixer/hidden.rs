//! Sound devices left out of the lists. They stay switched on: only their rows are gone, here, in Quick Settings and for
//! the island's switch. Their Windows endpoint IDs, one per line, are in `%APPDATA%\topbar-hidden-sound-devices.txt`.
//! The device in use is listed whatever the file says. The right-click menu and WinRust Settings hide devices and bring the
//! hidden ones back.
use super::*;
use winrust_common::audio::{Dev, Endpoint, hidden::{self as ids_of, FILE}};

/// None: the file has not been read yet.
static IDS: Mutex<Option<Vec<String>>> = Mutex::new(None);

thread_local! { static TURNED: Cell<bool> = const { Cell::new(false) }; } // the other way than the option, until the panel closes

fn with<T>(f: impl FnOnce(&mut Vec<String>) -> T) -> T {
    f(IDS.lock().unwrap().get_or_insert_with(|| std::fs::read_to_string(appdata_file(FILE)).map_or_else(|_| Vec::new(), |s| ids_of::parse(&s))))
}

fn has(id: &str) -> bool {
    with(|ids| ids_of::has(ids, id))
}

/// The device's row is left out, or stands at the end while the hidden ones are shown.
pub(in crate::fly) fn is(d: &Endpoint) -> bool {
    !d.default && !d.id.is_empty() && has(&d.id)
}

pub(super) fn set(id: &str, hide: bool) {
    let text = with(|ids| {
        ids_of::set(ids, id, hide);
        ids.join("\n")
    });
    let file = appdata_file(FILE);
    let _ = if text.is_empty() { winrust_common::user_fs::remove_file(file) } else { winrust_common::user_fs::write(file, text) };
}

/// The settings are reset: every device is listed again.
pub(crate) fn forget() {
    let _ = winrust_common::user_fs::remove_file(appdata_file(FILE));
    *IDS.lock().unwrap() = Some(Vec::new());
}

/// WinRust Settings may have written the file: read it again.
pub(crate) fn reload() {
    *IDS.lock().unwrap() = None;
}

/// The outputs to offer where there is no way to show the hidden ones.
pub(crate) fn offered(mut list: Vec<Dev>) -> Vec<Dev> {
    list.retain(|d| d.default || !has(&d.id));
    list
}

pub(super) fn reset() { TURNED.set(false); }
pub(super) fn reveal() { TURNED.set(!TURNED.get()); }
/// The hidden devices are shown: by the option, or for now by the menu.
pub(super) fn revealed() -> bool { TURNED.get() != (crate::opt(Opt::MixerShowHidden) != 0) }

fn arrange(list: Vec<Endpoint>, revealed: bool, hidden: impl Fn(&Endpoint) -> bool) -> Vec<Endpoint> {
    let (gone, mut rows): (Vec<_>, Vec<_>) = list.into_iter().partition(|d| hidden(d));
    if revealed { rows.extend(gone); }
    rows
}

/// The rows for the devices that were read: the hidden ones are left out, or last while they are shown.
pub(super) fn listed(list: Vec<Endpoint>) -> Vec<Endpoint> {
    arrange(list, revealed(), is)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, default: bool) -> Endpoint {
        Endpoint { id: id.into(), name: id.into(), default, state: winrust_common::audio::EndpointState::Active }
    }

    #[test]
    fn hidden_devices_are_left_out_and_come_last_while_they_are_shown() {
        let list = || vec![dev("speakers", true), dev("headset", false), dev("tv", false), dev("monitor", false)];
        let ids = |rows: Vec<Endpoint>| rows.into_iter().map(|d| d.id).collect::<Vec<_>>();
        let hidden = |d: &Endpoint| !d.default && matches!(&*d.id, "speakers" | "tv" | "monitor");
        assert_eq!(ids(arrange(list(), false, |_| false)), ["speakers", "headset", "tv", "monitor"]);
        assert_eq!(ids(arrange(list(), false, hidden)), ["speakers", "headset"]); // the device in use stays
        assert_eq!(ids(arrange(list(), true, hidden)), ["speakers", "headset", "tv", "monitor"]);
    }
}
