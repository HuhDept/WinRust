//! Reads and dismisses the notifications Windows' notification center keeps (UserNotificationListener), as topbar does
//! for its calendar flyout. The calls wait, so they run on a thread; the bar and the flyout read the last answer.

use crate::notes::{Note, one_line};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

/// The state after the last read.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Notes {
    /// Not read yet: the pill stays hidden.
    #[default]
    Unread,
    /// Windows does not let veloce read them ("Notification access" is off in the privacy settings).
    Denied,
    /// Newest first.
    Read(Vec<Note>),
}

static STATE: Mutex<Notes> = Mutex::new(Notes::Unread);
static BUSY: AtomicBool = AtomicBool::new(false);
/// When the last read started, in ms since the bar started (0: never).
static LAST: AtomicU64 = AtomicU64::new(0);
/// Windows gives its change event only to packaged apps, so the list is asked for this often.
const EVERY_MS: u64 = 4000;

pub fn state() -> Notes {
    STATE.lock().map(|s| s.clone()).unwrap_or_default()
}

fn note(n: &UserNotification) -> windows::core::Result<Note> {
    let texts = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?.GetTextElements()?;
    let parts: Vec<String> = texts.into_iter().filter_map(|t| t.Text().ok().map(|s| s.to_string())).collect();
    let app = n.AppInfo().and_then(|a| a.DisplayInfo()).and_then(|d| d.DisplayName()).map(|s| s.to_string()).unwrap_or_default();
    Ok(Note { id: n.Id()?, app, text: one_line(&parts) })
}

fn read() -> Notes {
    let go = || -> windows::core::Result<Notes> {
        let l = UserNotificationListener::Current()?;
        if l.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
            // The first time Windows asks the user; afterwards the answer stands.
            if l.RequestAccessAsync()?.join()? != UserNotificationListenerAccessStatus::Allowed {
                return Ok(Notes::Denied);
            }
        }
        let all = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
        let mut v: Vec<Note> = all.into_iter().filter_map(|n| note(&n).ok()).collect();
        v.reverse(); // newest first
        Ok(Notes::Read(v))
    };
    go().unwrap_or(Notes::Denied)
}

/// Runs `f` on the listener (if given), then reads the list again, on a thread. A plain read is skipped while another
/// runs.
fn run(f: Option<Box<dyn FnOnce(&UserNotificationListener) + Send>>) {
    if BUSY.swap(true, Relaxed) && f.is_none() {
        return;
    }
    let _ = std::thread::Builder::new().name("notifications".into()).spawn(move || {
        // SAFETY: this worker thread's own apartment; WinRT calls fail without one.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if let (Some(f), Ok(l)) = (f, UserNotificationListener::Current()) {
            f(&l);
        }
        let now = read();
        if let Ok(mut s) = STATE.lock() {
            *s = now;
        }
        BUSY.store(false, Relaxed);
    });
}

/// Reads the list again when the last read is `EVERY_MS` old (called every tick); `now_ms` is the bar's clock.
pub fn poll(now_ms: u64) {
    let last = LAST.load(Relaxed);
    if last != 0 && now_ms.saturating_sub(last) < EVERY_MS {
        return;
    }
    LAST.store(now_ms.max(1), Relaxed);
    run(None);
}

/// Reads at once (the flyout opened).
pub fn refresh() {
    run(None);
}

/// The full text of a note in a message box: a row has room for one line.
pub fn open(n: Note) {
    let _ = std::thread::Builder::new().name("notification".into()).spawn(move || {
        use windows::Win32::UI::WindowsAndMessaging::{MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW};
        use windows::core::HSTRING;
        // SAFETY: strings that outlive the call.
        unsafe { MessageBoxW(None, &HSTRING::from(n.text), &HSTRING::from(n.app), MB_TOPMOST | MB_SETFOREGROUND) };
    });
}

pub fn dismiss(id: u32) {
    if let Ok(mut s) = STATE.lock() {
        if let Notes::Read(v) = &mut *s {
            v.retain(|n| n.id != id); // the row goes at once; the read after corrects it
        }
    }
    run(Some(Box::new(move |l| {
        let _ = l.RemoveNotification(id);
    })));
}

pub fn clear() {
    let ids: Vec<u32> = match STATE.lock().as_deref_mut() {
        Ok(Notes::Read(v)) => v.drain(..).map(|n| n.id).collect(),
        _ => Vec::new(),
    };
    run(Some(Box::new(move |l| {
        // ClearNotifications fails for an unpackaged app: each is removed by id (topbar #315).
        let _ = l.ClearNotifications();
        for id in ids {
            let _ = l.RemoveNotification(id);
        }
    })));
}
