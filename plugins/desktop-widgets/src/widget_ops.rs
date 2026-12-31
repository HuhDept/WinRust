//! Click handling, drag snapping across monitors and the cleanup confirmation.

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_MENU};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winrust_common::trf;
use winrust_common::widgets::Kind;
use crate::geom;
use crate::monitors;
use crate::providers::{
    apps, apps_view, calendar, cleanup, cleanup_view, focus, focus_view, github_view, media, media_view, notes, notes_view, screentime_view,
    weather, weather_view,
};
use crate::theme::Ui;
use crate::window::{self, Drag, WidgetWin};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub unsafe fn finish_drag(hwnd: HWND, kind: Kind, drag: Drag) {
    unsafe {
        let (w, h) = window::client_size(hwnd);
        let cur_dpi = window::dpi_of(hwnd);
        let card = geom::card_in_window(w, h, cur_dpi);
        let (card_w, card_h) = ((card.right - card.left).max(1), (card.bottom - card.top).max(1));
        let cursor = window::cursor_pt();
        let dx = cursor.x - drag.start_cursor.x;
        let dy = cursor.y - drag.start_cursor.y;
        let raw_x = drag.card_start.0 + dx;
        let raw_y = drag.card_start.1 + dy;
        let mon = monitors::at_point(raw_x + card_w / 2, raw_y + card_h / 2).unwrap_or_else(monitors::primary_fallback);
        let (cx, cy) = geom::clamp(raw_x, raw_y, card_w, card_h + geom::label_px(cur_dpi), mon.work);
        let mut cfg = crate::app::cfg();
        if GetKeyState(VK_MENU as i32) < 0 {
            let st = cfg.get_mut(kind);
            st.free = true;
            st.fx = cx;
            st.fy = cy;
        } else {
            let (col, row) = geom::snap(cx, cy, mon.dpi, mon.work);
            let st = cfg.get_mut(kind);
            st.free = false;
            st.col = col;
            st.row = row;
        }
        cfg.monitor_keys[kind.index()] = mon.key;
        // On success the broadcast re-applies the snapped cell; on failure this reloads the old state.
        let _ = cfg.save();
        crate::app::apply_soon();
    }
}

/// Asks before cleaning the user's temp folder (only files older than an hour are eligible).
pub fn confirm_clean(hwnd: HWND) {
    let snap = cleanup::snapshot();
    if snap.scanning {
        return;
    }
    if snap.files == 0 {
        let msg = wide(winrust_common::tr!("desktop_widgets.there_are_no_eligible_temp_files_older_than_an"));
        let title = wide("WinRust Cleanup");
        unsafe { MessageBoxW(hwnd, msg.as_ptr(), title.as_ptr(), MB_OK | MB_ICONINFORMATION) };
        return;
    }
    let msg = trf!("desktop_widgets.delete_0_temp_files_1_from_the_temp_folder_files", cleanup::fmt_count(snap.files), cleanup::fmt_bytes(snap.size));
    let (m, title) = (wide(&msg), wide("WinRust Cleanup"));
    let answer = unsafe { MessageBoxW(hwnd, m.as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) };
    if answer == IDYES {
        cleanup::clean();
    }
}

pub unsafe fn click(hwnd: HWND, win: &WidgetWin) {
    unsafe {
        let st = crate::app::widget_state(win.kind);
        let (w, h) = window::client_size(hwnd);
        let ui = Ui::new(win.kind, st.size, window::dpi_of(hwnd), w, h);
        let mut pt = window::cursor_pt();
        ScreenToClient(hwnd, &mut pt);
        let x = (pt.x - ui.card.left) as f32 / ui.s;
        let y = (pt.y - ui.card.top) as f32 / ui.s;
        match win.kind {
            Kind::Media => match media_view::hit(&ui, x, y) {
                Some(media_view::Hit::Button(cmd)) => media::command(cmd),
                Some(media_view::Hit::Seek(part)) => media::seek(part),
                None => {}
            },
            Kind::Focus => {
                if let Some(hit) = focus_view::hit(&ui, x, y) {
                    match hit {
                        focus_view::Hit::Reset => focus::reset(),
                        focus_view::Hit::Toggle => focus::toggle(),
                        focus_view::Hit::Mode => focus::cycle_mode(),
                    }
                }
            }
            Kind::Notes => {
                let lines = notes::snapshot();
                if let Some(i) = notes_view::hit(&ui, x, y, &lines) {
                    let _ = notes::toggle(i);
                } else {
                    crate::notes_editor::open(hwnd);
                }
            }
            Kind::Apps => {
                let snap = apps::snapshot();
                match apps_view::hit(&ui, x, y, snap.entries.len()) {
                    Some(apps_view::Hit::App(i)) => apps::launch(i),
                    Some(apps_view::Hit::Add) => apps::pick_and_add(hwnd),
                    None => {}
                }
            }
            Kind::GitHub => {
                if github_view::hit(&ui, x, y) {
                    crate::menu::open_settings();
                }
            }
            Kind::ScreenTime => {
                if screentime_view::hit(&ui, x, y) {
                    crate::menu::open_settings();
                }
            }
            Kind::Cleanup => {
                if let Some(hit) = cleanup_view::hit(&ui, x, y) {
                    match hit {
                        cleanup_view::Hit::Scan => cleanup::scan(),
                        cleanup_view::Hit::Clean => {
                            if crate::app::boost_config().3 {
                                confirm_clean(hwnd);
                            } else {
                                cleanup::clean();
                            }
                        }
                        cleanup_view::Hit::Settings => crate::boost_dialog::open(hwnd),
                    }
                }
            }
            Kind::Calendar => {
                if let Some(hit) = calendar::hit(&ui, x, y) {
                    calendar::apply(hit);
                }
            }
            Kind::Weather => {
                if weather_view::hit(&ui, x, y) {
                    weather::refresh();
                }
            }
            _ => {}
        }
    }
}

pub unsafe fn drag_move(hwnd: HWND, drag: &mut Drag) {
    unsafe {
        let pt = window::cursor_pt();
        let dx = pt.x - drag.start_cursor.x;
        let dy = pt.y - drag.start_cursor.y;
        if !drag.moved && dx * dx + dy * dy >= 9 {
            drag.moved = true;
        }
        if drag.moved {
            let (w, h) = window::client_size(hwnd);
            let dpi = window::dpi_of(hwnd);
            let m = geom::shadow_px(dpi);
            let card = geom::card_in_window(w, h, dpi);
            let (card_w, card_h) = ((card.right - card.left).max(1), (card.bottom - card.top).max(1));
            let raw_x = drag.card_start.0 + dx;
            let raw_y = drag.card_start.1 + dy;
            let mon = monitors::at_point(raw_x + card_w / 2, raw_y + card_h / 2).unwrap_or_else(monitors::primary_fallback);
            let (cx, cy) = geom::clamp(raw_x, raw_y, card_w, card_h + geom::label_px(dpi), mon.work);
            SetWindowPos(hwnd, crate::zorder::anchor(hwnd), cx - m, cy - m, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}
