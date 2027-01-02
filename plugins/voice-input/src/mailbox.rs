use crate::native::{Handle, PostMessageW};
use std::collections::VecDeque;
use std::sync::Mutex;

// Window messages only wake the UI. Payloads never cross the Win32 boundary.
pub struct Mailbox<T>(Mutex<VecDeque<T>>);

impl<T> Mailbox<T> {
    pub const fn new() -> Self { Self(Mutex::new(VecDeque::new())) }

    pub fn post(&self, hwnd: Handle, msg: u32, value: T) {
        let mut queue = self.0.lock().unwrap();
        queue.push_back(value);
        if unsafe { PostMessageW(hwnd, msg, 0, 0) } == 0 {
            queue.pop_back();
        }
    }

    pub fn take(&self) -> Option<T> {
        self.0.lock().unwrap().pop_front()
    }
}

#[test]
fn empty_and_duplicate_notifications_are_harmless() {
    let events = Mailbox::new();
    assert_eq!(events.take(), None);
    events.0.lock().unwrap().extend([1, 2]);
    assert_eq!(events.take(), Some(1));
    assert_eq!(events.take(), Some(2));
    assert_eq!(events.take(), None);
}
