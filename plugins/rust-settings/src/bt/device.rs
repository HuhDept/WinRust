//! Bluetooth device pairing, audio endpoint connection/disconnection via Kernel Streaming, and unpairing.

use super::{Dev, Doing, PIN_SHOWN, State, linked, open, refresh, scan, with};
use std::{
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::{Duration, Instant},
};
use winrust_common::bt::{ConnectOutcome, active_audio_endpoints, bt_dev_connected, format_mac, toggle_audio_connection};
use windows::{
    Devices::{
        Enumeration::{DeviceInformation, DevicePairingKinds, DevicePairingResultStatus, DeviceUnpairingResultStatus},
    },
    Foundation::TypedEventHandler,
    core::HSTRING,
};

/// Notes on the row of `id` that `what` runs; false when something runs for it already.
fn begin(id: &str, what: Doing, done: fn()) -> bool {
    scan::stop();
    let free = with(|s| {
        let free = s.doing(id).is_none();
        if free {
            s.doing.push((id.into(), what));
        }
        free
    }) == Some(true);
    if free {
        done();
    }
    free
}

/// It ended: `change` puts the outcome in the lists at once, then they are read again.
fn end(id: &str, note: Option<String>, done: fn(), change: impl FnOnce(&mut State)) {
    with(|s| {
        s.doing.retain(|(d, _)| d != id);
        if let Some(n) = note {
            s.note = n;
        }
        change(s);
        s.changes += 1;
    });
    done();
    refresh(done);
}

fn pairing_text(code: i32) -> String {
    match DevicePairingResultStatus(code) {
        DevicePairingResultStatus::Paired => tr!("rust_settings.device_paired").into(),
        DevicePairingResultStatus::AlreadyPaired => tr!("rust_settings.already_paired").into(),
        DevicePairingResultStatus::AuthenticationFailure | DevicePairingResultStatus::AuthenticationNotAllowed => tr!("rust_settings.the_device_refused_to_pair").into(),
        DevicePairingResultStatus::RequiredHandlerNotRegistered | DevicePairingResultStatus::RejectedByHandler => tr!("rust_settings.this_device_needs_a_pin_pair_it_in_windo").into(),
        _ => trf!("rust_settings.could_not_pair_code", code),
    }
}

/// Asks whether the code the device shows is this one. Without the answer anyone's device in range could pose as it.
fn pin_matches(pin: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MessageBoxW};
    let text = trf!("rust_settings.pin_does_the_device_show_the_same_code", pin);
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let flags = MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST;
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(&text).as_ptr(), wide("Bluetooth").as_ptr(), winrust_common::message_flags() | flags) == IDYES }
}

/// Pairs a device from `nearby`: a matching code is confirmed by the user, a PIN to type on the device is shown in the note;
/// a device that wants a PIN typed in here is reported.
pub fn pair(id: String, done: fn()) {
    if !begin(&id, Doing::Pairing, done) {
        return;
    }
    std::thread::spawn(move || {
        let mut paired = false;
        let msg = (|| -> windows::core::Result<String> {
            if !crate::com::hold_mta() { return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::CO_E_NOTINITIALIZED)); }
            let info = match scan::found(&id) {
                Some(d) => d,
                None => DeviceInformation::CreateFromIdAsync(&HSTRING::from(&id))?.join()?,
            };
            let custom = info.Pairing()?.Custom()?;
            let declined = std::sync::Arc::new(AtomicBool::new(false));
            let no = declined.clone();
            custom.PairingRequested(&TypedEventHandler::new(move |_, args: windows::core::Ref<windows::Devices::Enumeration::DevicePairingRequestedEventArgs>| {
                if let Some(a) = args.as_ref() {
                    let kind = a.PairingKind()?;
                    if kind == DevicePairingKinds::ConfirmPinMatch {
                        if !pin_matches(&a.Pin().map(|p| p.to_string()).unwrap_or_default()) {
                            no.store(true, Relaxed);
                            return Ok(()); // not accepted: the pairing fails
                        }
                    } else if kind == DevicePairingKinds::DisplayPin {
                        let pin = a.Pin().map(|p| p.to_string()).unwrap_or_default();
                        with(|s| s.note = trf!("rust_settings.type_pin_on_the_device_then_press_enter", pin));
                        PIN_SHOWN.store(true, Relaxed);
                        crate::ping(); // now: the device waits for it
                    }
                    a.Accept()?;
                }
                Ok(())
            }))?;
            let kinds = DevicePairingKinds::ConfirmOnly | DevicePairingKinds::DisplayPin | DevicePairingKinds::ConfirmPinMatch;
            let r = custom.PairAsync(kinds)?.join()?;
            if declined.load(Relaxed) {
                return Ok(tr!("rust_settings.pairing_cancelled").into());
            }
            let status = r.Status()?;
            paired = matches!(status, DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired);
            Ok(pairing_text(status.0))
        })()
        .unwrap_or_else(|e| trf!("rust_settings.could_not_pair", e.message()));
        PIN_SHOWN.store(false, Relaxed);
        if paired { scan::fold(); }
        end(&id, Some(msg), done, |s| {
            if paired && let Some(i) = s.nearby.iter().position(|d| d.id == id) {
                let d = s.nearby.remove(i);
                s.paired.push(d);
            }
        });
    });
}

fn cached_identity(id: &str) -> (String, Option<u128>) {
    let from_state = with(|s| s.paired.iter().find(|d| d.id == id).map(|d| (d.mac.clone(), d.container_id))).flatten();
    let cid = from_state.as_ref().and_then(|(_, cid)| *cid);
    if let Some((mac, cid)) = from_state && (!mac.is_empty() || cid.is_some()) {
        return (mac, cid);
    }
    let mac = open(id).and_then(|b| b.BluetoothAddress()).map(format_mac).unwrap_or_default();
    (mac, cid)
}

/// Waits until the device is connected (or not), as the list shows it; false when it takes too long.
fn settled(id: &str, dev: &Dev, want: bool) -> bool {
    let link = open(id).ok();
    let t0 = Instant::now();
    loop {
        // the audio devices are listed only while the link is down: that is the slow part
        let on = link.as_ref().is_some_and(linked) || bt_dev_connected(false, &dev.mac, &dev.name, dev.container_id, &active_audio_endpoints());
        if on == want {
            return true;
        }
        if t0.elapsed() > Duration::from_secs(12) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Connects a paired device, or disconnects it.
pub fn connect(id: String, name: String, connect: bool, done: fn()) {
    if !begin(&id, if connect { Doing::Connecting } else { Doing::Disconnecting }, done) {
        return;
    }
    std::thread::spawn(move || {
        let (mac, container_id) = cached_identity(&id);
        let dev = Dev { name, mac, container_id, ..Dev::default() };
        let mut outcome = toggle_audio_connection(&dev.mac, &dev.name, container_id, connect);
        if outcome == ConnectOutcome::Initiated && !settled(&id, &dev, connect) {
            outcome = ConnectOutcome::Failed;
        }
        let name = &dev.name;
        let msg = match outcome {
            ConnectOutcome::Initiated => None, // the row says it
            ConnectOutcome::NotAudio if connect => {
                Some(trf!("rust_settings.connects_by_itself_when_it_is_on", name))
            }
            ConnectOutcome::Failed if connect => {
                Some(trf!("rust_settings.could_not_connect", name))
            }
            ConnectOutcome::NotAudio | ConnectOutcome::Failed => {
                Some(trf!("rust_settings.could_not_disconnect", name))
            }
        };
        end(&id, msg, done, |s| {
            if outcome == ConnectOutcome::Initiated && let Some(d) = s.paired.iter_mut().find(|d| d.id == id) {
                d.connected = connect;
            }
        });
    });
}

/// Removes one of the entries Windows has for a device; None when it is gone, or else the code.
fn unpair_one(id: &str) -> windows::core::Result<Option<i32>> {
    let info = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id))?.join()?;
    let status = info.Pairing()?.UnpairAsync()?.join()?.Status()?;
    Ok((!matches!(status, DeviceUnpairingResultStatus::Unpaired | DeviceUnpairingResultStatus::AlreadyUnpaired)).then_some(status.0))
}

/// Removes a paired device: its classic and its Low Energy half.
pub fn unpair(id: String, done: fn()) {
    if !begin(&id, Doing::Removing, done) {
        return;
    }
    std::thread::spawn(move || {
        let also = with(|s| s.paired.iter().find(|d| d.id == id).map(|d| d.also.clone())).flatten().unwrap_or_default();
        let mut result = unpair_one(&id);
        for half in &also {
            // an error means that Windows removed it together with the first one
            if let (Ok(None), Ok(left @ Some(_))) = (&result, unpair_one(half)) {
                result = Ok(left);
            }
        }
        let gone = matches!(result, Ok(None));
        let msg = match result {
            Ok(None) => tr!("rust_settings.device_removed").into(),
            Ok(Some(code)) => trf!("rust_settings.could_not_remove_code", code),
            Err(e) => trf!("rust_settings.could_not_remove", e.message()),
        };
        end(&id, Some(msg), done, |s| {
            if gone {
                s.paired.retain(|d| d.id != id);
            }
        });
    });
}
