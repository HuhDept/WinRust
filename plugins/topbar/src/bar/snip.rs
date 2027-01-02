//! Screen-capture and recorder (`SNIP`) message dispatch for the main bar window procedure.

use crate::*;

pub(super) unsafe fn on_snip(hwnd: HWND, wp: WPARAM, lp: LPARAM) {
    match wp {
        13 => say(hwnd, clip::color_notice(lp)),
        14 => shot::auto_copy::show_pending(hwnd),
        8 => clip::pin::global(lp as usize),
        9 => say(hwnd, tr!("topbar.no_image_or_text_in_the_clipboard").into()),
        10 => say(hwnd, tr!("topbar.restore_mouse_input_in_screenshots_setti").into()),
        11 => clip::hint::show(hwnd, lp != 0),
        1 if opt(Opt::PrtScWindows) != 0 => snip::windows_capture(),
        12 => unsaved_notice(hwnd, lp != 0),
        1 if !prtsc_region() => screenshot_notice(hwnd, false),
        3 => screenshot_notice(hwnd, true), // Alt: the window in front
        4 => upload_notice(hwnd),
        15 => uploading_notice(hwnd),
        2 => clip_notice(hwnd),
        5 => clip::text_notice(hwnd), // OCR of the selection: copied, or why not
        7 => rec_notice(hwnd),
        6 if rec::running() => rec::stop(), // Win+Shift+R again
        _ => {
            // the screen is copied as it is now: an open menu is in the picture, and the dimmed copy then covers
            // everything of ours (the desktop corner would take the selection's first click)
            mac::corner_hide();
            clip::start(wp == 6, lp as u32);
        }
    }
}
