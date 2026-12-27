//! Clipboard history popup WndProc.

use super::*;
use super::clipboard::*;
use super::draw::paint;
use super::layout::*;
use super::panel::*;
use super::store::*;

/// What is under the pointer. A card is named by its place in the panel, which a search makes another than its place
/// in the history: `search::real` has that one.
unsafe fn current_hit(x: i32, y: i32) -> Option<Hit> {
    search::with_view(|v| {
        let (_, ph) = content_and_panel_h(v);
        let scroll = PANEL.with_borrow(|p| p.as_ref().map_or(0, |s| s.scroll));
        hit_test(v, scroll, ph, x, y)
    })
}

/// The same for what is done to a card: with its place in the history.
unsafe fn acted_hit(x: i32, y: i32) -> Option<Hit> {
    Some(match current_hit(x, y)? {
        Hit::Card(i) => Hit::Card(search::real(i)?),
        Hit::Remove(i) => Hit::Remove(search::real(i)?),
        Hit::Protect(i) => Hit::Protect(search::real(i)?),
        Hit::Pin(i) => Hit::Pin(search::real(i)?),
        other => other,
    })
}

pub(super) unsafe extern "system" fn proc(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let x = (lp & 0xffff) as i16 as i32;
    let y = ((lp >> 16) & 0xffff) as i16 as i32;
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint(hw);
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT, // a click (or hover activation) must never focus us
        WM_TIMER if wp == CLOSE_TIMER => {
            if search::IN_MENU.load(Ordering::SeqCst) { return 0 }
            // A no-activate panel never gets WA_INACTIVE, so light-dismiss by polling for a click
            // outside our rect. Skip while dragging: the pointer legitimately leaves the rect then.
            let (dragging, target) = PANEL.with_borrow(|p| {
                p.as_ref().map_or((false, null_mut()), |s| (s.dragging || s.search_drag, s.target))
            });
            let fg = GetForegroundWindow();
            if !fg.is_null() && fg != target && !target.is_null() && crate::layout_state::pid_of(target) != std::process::id() {
                close_panel(); // Alt+Tab, or a window that opened: the keys and the paste belong to it now
                return 0;
            }
            if clicked() && !dragging {
                let mut pt: POINT = zeroed();
                let mut rc: RECT = zeroed();
                if GetCursorPos(&mut pt) != 0 && GetWindowRect(hw, &mut rc) != 0 && PtInRect(&rc, pt) == 0 {
                    close_panel();
                }
            }
            0
        }
        KEY => {
            search::on_key(hw, wp as u16, lp);
            0
        }
        WM_SETCURSOR if lp as u16 == HTCLIENT as u16 => {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt) != 0 && ScreenToClient(hw, &mut pt) != 0
                && current_hit(pt.x, pt.y) == Some(Hit::Search) {
                SetCursor(LoadCursorW(null_mut(), IDC_IBEAM));
                return 1;
            }
            DefWindowProcW(hw, msg, wp, lp)
        }
        WM_MOUSEMOVE => {
            if wp & 1 != 0 && search::drag(hw, x) { return 0 } // MK_LBUTTON
            let hit = current_hit(x, y);
            let mut need_paint = false;
            PANEL.with_borrow_mut(|p| {
                if let Some(st) = p.as_mut() {
                    if !st.tracking {
                        let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hw, dwHoverTime: 0 };
                        TrackMouseEvent(&mut tme);
                        st.tracking = true;
                    }
                    if st.hover != hit {
                        st.hover = hit;
                        need_paint = true;
                    }
                }
            });
            if need_paint {
                InvalidateRect(hw, null(), 0);
            }
            0
        }
        crate::WM_MOUSELEAVE => {
            PANEL.with_borrow_mut(|p| {
                if let Some(st) = p.as_mut() {
                    st.tracking = false;
                    st.hover = None;
                }
            });
            InvalidateRect(hw, null(), 0);
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            PANEL.with_borrow_mut(|p| {
                if let Some(st) = p.as_mut() { st.search_pressed = false; }
            });
            let hit = current_hit(x, y);
            if hit == Some(Hit::Search) {
                search::press(hw, x, wp & 4 != 0, msg == WM_LBUTTONDBLCLK); // MK_SHIFT
                return 0;
            }
            // Clicking empty space in the header lets the user drag the panel smoothly.
            if hit.is_none() && y < crate::sc(HEAD_H) {
                ReleaseCapture();
                PANEL.with_borrow_mut(|p| {
                    if let Some(st) = p.as_mut() {
                        st.dragging = true;
                    }
                });
                SendMessageW(hw, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0); // modal until the drag ends
                PANEL.with_borrow_mut(|p| {
                    if let Some(st) = p.as_mut() {
                        st.dragging = false;
                    }
                });
            }
            0
        }
        WM_LBUTTONUP => {
            search::finish_drag(hw);
            let search_pressed = PANEL.with_borrow_mut(|p| {
                p.as_mut().is_some_and(|st| std::mem::take(&mut st.search_pressed))
            });
            if search_pressed { return 0 }
            match acted_hit(x, y) {
                Some(Hit::Close) => close_panel(),
                Some(Hit::Clear) => {
                    HIST.with_borrow_mut(clear);
                    resize_and_repaint(hw);
                }
                Some(Hit::Remove(i)) => {
                    HIST.with_borrow_mut(|v| remove(v, i));
                    resize_and_repaint(hw);
                }
                Some(Hit::Protect(i)) => {
                    HIST.with_borrow_mut(|v| toggle_protection(v, i));
                    resize_and_repaint(hw);
                }
                Some(Hit::Pin(i)) => {
                    HIST.with_borrow_mut(|v| toggle_pin(v, i));
                    resize_and_repaint(hw);
                }
                Some(Hit::Card(i)) => paste_index(i),
                Some(Hit::Search) | None => {}
            }
            0
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            search::finish_drag(hw);
            0
        }
        WM_RBUTTONUP => {
            let hit = acted_hit(x, y);
            if hit == Some(Hit::Search) {
                search::context(hw, Some(POINT { x, y }));
            } else if let Some(Hit::Protect(i)) = hit {
                HIST.with_borrow_mut(|v| toggle_protection(v, i));
                resize_and_repaint(hw);
            } else if let Some(Hit::Card(i) | Hit::Pin(i) | Hit::Remove(i)) = hit {
                HIST.with_borrow_mut(|v| toggle_pin(v, i));
                resize_and_repaint(hw);
            }
            0
        }
        WM_MBUTTONUP => {
            if let Some(Hit::Card(i) | Hit::Pin(i) | Hit::Remove(i) | Hit::Protect(i)) = acted_hit(x, y) {
                HIST.with_borrow_mut(|v| remove(v, i));
                resize_and_repaint(hw);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = (wp >> 16) as i16 as i32;
            search::with_view(|v| {
                let (_, ph) = content_and_panel_h(v);
                let ms = max_scroll(v, ph);
                PANEL.with_borrow_mut(|p| {
                    if let Some(st) = p.as_mut() {
                        st.scroll = (st.scroll - delta / 3).clamp(0, ms);
                    }
                });
            });
            InvalidateRect(hw, null(), 0);
            0
        }
        winrust_common::touch::WM_GESTURENOTIFY => {
            winrust_common::touch::allow_vertical_pan(hw);
            DefWindowProcW(hw, msg, wp, lp)
        }
        winrust_common::touch::WM_GESTURE => {
            if let Some(dy) = winrust_common::touch::vertical_pan_logical(hw, lp, crate::sc(96).max(96) as u32) {
                if dy != 0 {
                    search::with_view(|v| {
                        let (_, ph) = content_and_panel_h(v);
                        let ms = max_scroll(v, ph);
                        PANEL.with_borrow_mut(|p| {
                            if let Some(st) = p.as_mut() {
                                st.scroll = st.scroll.saturating_add(dy).clamp(0, ms);
                            }
                        });
                    });
                    InvalidateRect(hw, null(), 0);
                }
                0
            } else {
                DefWindowProcW(hw, msg, wp, lp)
            }
        }
        WM_KEYDOWN => {
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let shift = GetKeyState(VK_SHIFT as i32) < 0;
            search::on_key(hw, wp as u16, search::pack((lp >> 16) as u8 as u16, ctrl, shift, false));
            0
        }
        WM_DESTROY => {
            PANEL.with_borrow_mut(|p| {
                if p.as_ref().is_some_and(|s| s.hwnd == hw) {
                    *p = None;
                    PANEL_HW.store(0, Ordering::SeqCst);
                }
            });
            0
        }
        _ => DefWindowProcW(hw, msg, wp, lp),
    }
}

