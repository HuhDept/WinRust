//! Keep confirm buttons within the work area. Long terms stay available in a native read-only edit.
use super::*;
use tokens::dialog as size;

pub(super) unsafe fn free(fonts: [isize; 7]) {
    for f in fonts { if f != 0 { unsafe { DeleteObject(f as _); } } }
}

fn stack(spec: &DialogSpec, widths: &[i32], gap: i32, available: i32) -> bool {
    spec.layout == ButtonLayout::Stacked || widths.iter().sum::<i32>() + gap * (widths.len() as i32 - 1) > available
}

unsafe fn height(dc: HDC, font: isize, text: &str, width: i32) -> i32 {
    if text.is_empty() { return 0; }
    unsafe {
        SelectObject(dc, font as _);
        let mut rect = RECT { right: width, ..Default::default() };
        DrawTextW(dc, wide(text).as_ptr(), -1, &mut rect, DT_CALCRECT | DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL);
        rect.bottom
    }
}

pub(super) unsafe fn place(h: HWND, d: &Data, suggested: Option<(RECT, i32)>) {
    unsafe {
        let mut win = RECT::default();
        let mut client = RECT::default();
        GetWindowRect(h, &mut win);
        GetClientRect(h, &mut client);
        let (dx, dy) = (win.right-win.left-client.right, win.bottom-win.top-client.bottom);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as _, ..Default::default() };
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
        let area = mi.rcWork;
        let (center, base) = suggested.unwrap_or((win, GetDpiForWindow(h) as i32));
        let (maxw, maxh) = (area.right-area.left-dx, area.bottom-area.top-dy);
        let limit = (maxw*96 / size::WIDTH).min(maxh*96 / (ROW_H * 8));
        let dpi = ((base as f64 * accessibility::text_scale()).round() as i32).clamp(base, limit.max(base));
        d.dpi.set(dpi);
        let p = |v: i32| v * dpi / 96;
        let (pad, gap, inner) = (p(space::PAGE), p(space::COMPACT), p(space::CONTROL));
        let width = p(size::WIDTH).min(maxw);
        let content = width - 2*pad;
        let fonts = winrust_common::ui::fonts(dpi, winrust_common::style::ui_face());
        let old = d.fonts.replace(fonts);
        let dc = GetDC(h);
        let saved = SaveDC(dc);
        let move_control = |id, x, y, w, height, font| {
            let child = GetDlgItem(h, id);
            SendMessageW(child, WM_SETFONT, font as usize, 0);
            MoveWindow(child, x, y, w, height, 1);
        };
        let heading = height(dc, fonts[4], &d.spec.heading, content).max(p(space::PAGE));
        move_control(10, pad, pad, content, heading, fonts[4]);
        let mut y = pad + heading;
        let widths: Vec<_> = d.spec.buttons.iter().map(|b| (text_width(dc, fonts[0], &b.label) + 2*inner).max(p(size::BUTTON))).collect();
        let stacked = stack(d.spec, &widths, gap, content);
        d.stacked.set(stacked);
        let heights: Vec<_> = d.spec.buttons.iter().map(|b| {
            let label_h = height(dc, fonts[0], &b.label, content-2*inner);
            let sub_h = height(dc, fonts[3], &b.subtitle, content-2*inner);
            if stacked { (label_h + sub_h + 2*gap).max(p(FIELD_H)) } else { p(FIELD_H) }
        }).collect();
        let spaces = gap * (widths.len() as i32 - 1);
        let footer = if stacked { heights.iter().sum::<i32>()+spaces } else { p(FIELD_H) };
        let margin = p(space::PANEL);
        if !d.body.is_empty() {
            y += gap;
            let body = GetDlgItem(h, 11);
            SendMessageW(body, EM_SETMARGINS, 3, 0);
            move_control(11, pad, y, content, p(FIELD_H), fonts[0]);
            let lines = SendMessageW(body, EM_GETLINECOUNT, 0, 0) as i32;
            let mut metrics = TEXTMETRICW::default();
            SelectObject(dc, fonts[0] as _);
            GetTextMetricsW(dc, &mut metrics);
            let total = lines.saturating_mul(metrics.tmHeight).saturating_add(p(space::TIGHT));
            let available = (maxh - y - margin - footer - pad).min(p(ROW_H * 6)).max(p(FIELD_H));
            let body_h = total.min(available);
            let reserve = if total > body_h { p(scrollbar::HIT_WIDTH) } else { 0 };
            MoveWindow(body, pad, y, content - reserve, body_h, 1);
            d.scroll.set((reserve > 0).then(|| scroll::Track {
                rect: RECT { left: width-pad-reserve, right: width-pad, top: y, bottom: y+body_h },
                visible: (body_h / metrics.tmHeight.max(1)).max(1),
                lines: SendMessageW(body, EM_GETLINECOUNT, 0, 0) as i32,
            }));
            y += body_h;
        }
        y += margin;
        let height = y + footer + pad;
        let mut x = width - pad - spaces - widths.iter().sum::<i32>();
        for ((b, w), bh) in d.spec.buttons.iter().zip(widths).zip(heights) {
            if stacked {
                move_control(b.id, pad, y, content, bh, fonts[0]);
                y += bh+gap;
            } else {
                move_control(b.id, x, y, w, bh, fonts[0]);
                x += w+gap;
            }
        }
        RestoreDC(dc, saved);
        ReleaseDC(h, dc);
        free(old);
        let (w, height) = (width+dx, height+dy);
        let x = ((center.left + center.right - w)/2).clamp(area.left, (area.right-w).max(area.left));
        let y = ((center.top + center.bottom - height)/2).clamp(area.top, (area.bottom-height).max(area.top));
        SetWindowPos(h, null_mut(), x, y, w, height, SWP_NOZORDER | SWP_NOACTIVATE);
        InvalidateRect(h, null(), 1);
    }
}

pub(super) unsafe fn draw(d: &Data, item: &DRAWITEMSTRUCT) {
    let Some(b) = d.spec.buttons.iter().find(|b| b.id == item.CtlID as i32) else { return };
    let (dc, r, t) = (item.hDC, item.rcItem, d.theme);
    let p = |v: i32| v * d.dpi.get() / 96;
    let fonts = d.fonts.get();
    let (bg, fg) = match b.tone {
        Some(Tone::Accent) => (t.accent, t.on_accent),
        Some(Tone::Danger | Tone::Warn) => (t.field(), t.bad),
        None => (t.field(), t.fg),
    };
    let bg = if item.itemState & ODS_SELECTED != 0 { mix(bg, fg, surface::OPTION_HOVER) } else { bg };
    let fg = winrust_common::ui::legible(fg, bg, surface::TEXT_TARGET);
    unsafe {
        let saved = SaveDC(dc);
        FillRect(dc, &r, d.brush);
        shape(dc, r, bg, if t.square { 0 } else { p(diameter::CONTROL) });
        if d.stacked.get() {
            let pad = p(space::CONTROL);
            let mut a = RECT { left: r.left+pad, right: r.right-pad, ..r };
            let w = a.right-a.left;
            let lh = height(dc, fonts[0], &b.label, w);
            let sh = height(dc, fonts[3], &b.subtitle, w);
            a.top += (r.bottom-r.top-lh-sh)/2;
            SetBkMode(dc, TRANSPARENT as _);
            SetTextColor(dc, fg);
            let flags = DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL;
            SelectObject(dc, fonts[0] as _);
            DrawTextW(dc, wide(&b.label).as_ptr(), -1, &mut a, flags);
            if sh > 0 {
                a.top += lh;
                SelectObject(dc, fonts[3] as _);
                DrawTextW(dc, wide(&b.subtitle).as_ptr(), -1, &mut a, flags);
            }
        } else {
            text(dc, fonts[0], &b.label, r, fg, DT_CENTER);
        }
        button_focus(item,&t,d.dpi.get(),fg);
        RestoreDC(dc, saved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_labels_and_subtitles_stack_but_short_actions_share_a_row() {
        let spec = winrust_common::dev_updates::enable_dev_spec();
        assert!(!stack(&spec, &[160, 96], 8, 264));
        assert!(stack(&spec, &[160, 96], 8, 263));
        assert!(stack(&winrust_common::dev_updates::stable_restore_spec("1"), &[1, 1, 1], 1, 500));
    }
}
