//! The bar comes from a Windows task of its own, so it is there even when the program Windows starts as the shell is not. It
//! then gets Explorer: without it the user would sit before a black screen.

use super::*;
use winrust_common::settings::{explorer_ready, own_shell};

const AFTER: std::time::Duration = std::time::Duration::from_secs(15);

pub(super) fn watch(bar: HWND) {
    let bar = bar as isize;
    shared::spawn(move || {
        thread::sleep(AFTER);
        if !own_shell::needs_rescue() { return; }
        super::mark("no shell and no desktop: Explorer is the shell again");
        unsafe {
            SendMessageW(bar as HWND, CLOSE_HOST, 0, 0); // with our tray up Explorer would be the shell only in part
            own_shell::rescue();
            for _ in 0..60 {
                if explorer_ready() { break; }
                thread::sleep(std::time::Duration::from_millis(250));
            }
            SendMessageW(bar as HWND, CLOSE_HOST, 1, 0);
        }
    });
}
