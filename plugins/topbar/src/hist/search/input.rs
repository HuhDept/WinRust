//! Routes keyboard input between the search field and the history entries.
use super::*;
use super::edit::{focus, retype};
use crate::hist::layout::*;
use crate::hist::panel::{close_panel, ensure_visible, paste_index, resize_and_repaint};
use crate::hist::store::remove;

pub(in crate::hist) unsafe fn on_key(hw: HWND, vk: u16, lp: isize) {
    let Some((target, focused, has_query)) = PANEL.with_borrow(|p| {
        p.as_ref().filter(|st| st.hwnd == hw).map(|st| (st.target, st.search_focus, !st.query.text.is_empty()))
    }) else { return };
    if GetForegroundWindow() != target || IN_MENU.load(Ordering::SeqCst) { return }
    let (_, ctrl, shift, _) = unpack(lp);
    match key(vk, ctrl, shift, focused) {
        Key::Edit => {
            focus(hw, true);
            retype(hw, |q| { q.input(hw, vk, ctrl, shift, MAX_QUERY); });
            return;
        }
        Key::Type => {
            let chars = chars(target, vk, lp);
            if chars.is_empty() || !has_query && !focused && chars == [' '] { return }
            focus(hw, true);
            retype(hw, |q| {
                for ch in chars.into_iter().filter(|c| !c.is_control()) {
                    for unit in ch.encode_utf16(&mut [0; 2]).iter().copied() {
                        q.character(unit, MAX_QUERY);
                    }
                }
            });
            return;
        }
        Key::Menu => {
            context(hw, None);
            return;
        }
        Key::Toggle => {
            focus(hw, !focused);
            return;
        }
        Key::List => {}
    }

    let len = with_view(|v| v.len());
    match vk {
        VK_ESCAPE if has_query => {
            retype(hw, |q| {
                q.input(hw, VK_A, true, false, MAX_QUERY);
                q.input(hw, VK_DELETE, false, false, MAX_QUERY);
            });
            focus(hw, false);
        }
        VK_ESCAPE => close_panel(),
        VK_UP if len > 0 => {
            focus(hw, false);
            let next = PANEL.with_borrow_mut(|p| {
                let st = p.as_mut()?;
                st.sel = st.sel.saturating_sub(1);
                Some(st.sel)
            });
            if let Some(s) = next {
                ensure_visible(s);
                InvalidateRect(hw, null(), 0);
            }
        }
        VK_DOWN if len > 0 => {
            focus(hw, false);
            let next = PANEL.with_borrow_mut(|p| {
                let st = p.as_mut()?;
                st.sel = (st.sel + 1).min(len - 1);
                Some(st.sel)
            });
            if let Some(s) = next {
                ensure_visible(s);
                InvalidateRect(hw, null(), 0);
            }
        }
        VK_HOME | VK_END | VK_PRIOR | VK_NEXT if len > 0 => {
            focus(hw, false);
            let Some(sel) = PANEL.with_borrow(|p| p.as_ref().map(|st| st.sel)) else { return };
            let to = with_view(|v| jump(&card_spans(v), content_and_panel_h(v).1 - HEAD_H, sel, vk));
            PANEL.with_borrow_mut(|p| if let Some(st) = p.as_mut() { st.sel = to });
            ensure_visible(to);
            InvalidateRect(hw, null(), 0);
        }
        VK_RETURN if len > 0 => {
            if let Some(s) = PANEL.with_borrow(|p| p.as_ref().map(|st| st.sel)).and_then(real) {
                paste_index(s);
            }
        }
        VK_DELETE if len > 0 => {
            if let Some(s) = PANEL.with_borrow(|p| p.as_ref().map(|st| st.sel)).and_then(real) {
                HIST.with_borrow_mut(|v| remove(v, s));
                resize_and_repaint(hw);
            }
        }
        _ => {} // nothing on show to go to
    }
}
