use super::*;
use crate::dot_scope;
use crate::theme::art::Mode;

pub(super) fn layout(hwnd: Handle, refresh: bool) {
    let now = Instant::now();
    let render_args = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if refresh {
            s.refresh(accessibility::editable);
        }
        let d = crate::theme::dpi(hwnd);
        let scale_f = d as f32 / 96.0;
        let pad = crate::theme::scale(d, crate::theme::SHADOW_PAD);

        let phase = match s.session {
            Session::Idle => dot_scope::Phase::Idle,
            Session::Recording(..) => dot_scope::Phase::Recording,
            Session::Processing | Session::Exiting => dot_scope::Phase::Processing,
        };
        s.scope.set_phase(phase);
        let dt = s
            .last_tick
            .replace(now)
            .map_or(1.0 / 60.0, |prev| now.duration_since(prev).as_secs_f32());
        let level = s.level;
        let frame = s.scope.step(dt, level);

        let (mode, pill_w, pill_h) = match phase {
            dot_scope::Phase::Idle => (Mode::Idle, crate::theme::BUTTON as f32, crate::theme::BUTTON as f32),
            dot_scope::Phase::Recording => (Mode::Recording, frame.width, crate::theme::PILL_H as f32),
            dot_scope::Phase::Processing => (Mode::Processing, frame.width, crate::theme::PILL_H as f32),
        };

        let content_w = (pill_w * scale_f).round() as i32;
        let content_h = (pill_h * scale_f).round() as i32;
        let full_w = crate::theme::scale(d, crate::theme::PILL_W);
        let full_h = crate::theme::scale(d, crate::theme::BUTTON.max(crate::theme::PILL_H));

        let pos = s.focus.as_ref().and_then(|f| {
            if let Some((fx, fy)) = accessibility::fit_to_monitor(f, full_w, full_h) {
                Some((fx + full_w - content_w, fy + (full_h - content_h) / 2))
            } else {
                accessibility::fit_to_monitor(f, content_w, content_h)
            }
        });

        let newly_shown = pos.is_some() && s.shown_at.is_none();
        if newly_shown {
            s.shown_at = Some(now);
            s.fade_done = false;
        }
        if pos.is_none() {
            s.shown_at = None;
            s.fade_done = false;
        }
        let opacity = s.shown_at.map_or(0u8, |shown| {
            if s.fade_done {
                255
            } else {
                let ms = now.duration_since(shown).as_millis();
                if ms >= 180 {
                    s.fade_done = true;
                    255
                } else {
                    let t = ms as f32 / 180.0;
                    (255.0 * (1.0 - (1.0 - t).powi(3))) as u8
                }
            }
        });

        pos.map(|(x, y)| {
            (
                x - pad,
                y - pad,
                content_w + pad * 2,
                content_h + pad * 2,
                scale_f,
                mode,
                pill_w,
                pill_h,
                frame,
                s.scope.dots,
                opacity,
                newly_shown,
            )
        })
    });

    unsafe {
        if let Some((x, y, w, h, scale_f, mode, pill_w, pill_h, frame, dots, opacity, newly_shown)) = render_args {
            crate::theme::present_overlay(hwnd, x, y, w, h, scale_f, mode, pill_w, pill_h, frame, &dots, opacity);
            if newly_shown {
                SetWindowPos(hwnd, -1, x, y, w, h, 0x0010 | 0x0040 | 0x0001 | 0x0002);
            }
        } else {
            ShowWindow(hwnd, 0);
        }
    }
}

pub(super) fn animate(hwnd: Handle) {
    let should_draw = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.shown_at.is_none() {
            return false;
        }
        let input = match &mut s.session {
            Session::Recording(rec, _) => rec.level(),
            _ => -120.0,
        };
        s.level = input;
        !matches!(s.session, Session::Idle) || !s.fade_done
    });
    if should_draw {
        layout(hwnd, false);
    }
}
