use super::*;

#[link(name = "user32")]
unsafe extern "system" {
    fn SetLayeredWindowAttributes(hwnd: Handle, key: u32, alpha: u8, flags: u32) -> i32;
}

pub(super) fn layout(hwnd: Handle, refresh: bool) {
    let (position, width, height, newly_shown) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if refresh { s.refresh(accessibility::editable); }
        let d = crate::theme::dpi(hwnd);
        let height = crate::theme::scale(d, crate::theme::BUTTON);
        let full_width = crate::theme::scale(d, crate::theme::EXPANDED);
        let expanded_position = s.focus.as_ref()
            .and_then(|f| accessibility::fit_to_monitor(f, full_width, height));
        let now = Instant::now();
        let expanded = !matches!(s.session, Session::Idle);
        s.motion.aim(expanded && expanded_position.is_some(), now);
        let width = crate::theme::scale(d, s.motion.width(now).round() as i32).max(height);
        // Keep the microphone fixed at the right edge of the fitted panel.
        // Every intermediate rectangle stays inside the safe expanded area.
        let position = if let Some((x, y)) = expanded_position {
            Some(((x + full_width - width, y), width))
        } else {
            s.focus.as_ref().and_then(|f| accessibility::fit_to_monitor(f, height, height))
                .map(|pos| (pos, height))
        };
        let newly_shown = position.is_some() && s.shown_at.is_none();
        if newly_shown { s.shown_at = Some(Instant::now()); s.fade_done = false; }
        if position.is_none() { s.shown_at = None; }
        let (position, width) = position.map_or((None, height), |(p, w)| (Some(p), w));
        (position, width, height, newly_shown)
    });
    unsafe {
        if let Some((x, y)) = position {
            if newly_shown { SetLayeredWindowAttributes(hwnd, 0, 0, 2); }
            let mut old = Rect::default();
            let known = GetWindowRect(hwnd, &mut old) != 0;
            let resized = !known || old.right - old.left != width || old.bottom - old.top != height;
            if resized || newly_shown { crate::theme::overlay_shape(hwnd, width, height); }
            if resized || newly_shown || old.left != x || old.top != y {
                SetWindowPos(hwnd, -1, x, y, width, height, 0x0010 | 0x0040);
            }
            InvalidateRect(hwnd, std::ptr::null(), 0);
        } else {
            ShowWindow(hwnd, 0);
        }
    }
}

pub(super) fn animate(hwnd: Handle) {
    let now = Instant::now();
    let (alpha, active, moving) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let input = match &mut s.session {
            Session::Recording(rec, _) => rec.level(),
            _ => 0.0,
        };
        let gain = if input > s.level { 0.65 } else { 0.22 };
        s.level += (input - s.level) * gain;
        if s.level < 0.005 { s.level = 0.0; }
        let alpha = s.shown_at.and_then(|shown| {
            if s.fade_done { return None; }
            let ms = now.duration_since(shown).as_millis();
            if ms >= 220 {
                s.fade_done = true;
                Some(255)
            } else {
                let t = ms as f32 / 220.0;
                Some((255.0 * (1.0 - (1.0 - t).powi(3))) as u8)
            }
        });
        (alpha, s.shown_at.is_some() && !matches!(s.session, Session::Idle),
            s.shown_at.is_some() && s.motion.running(now))
    });
    if moving { layout(hwnd, false); }
    unsafe {
        if let Some(alpha) = alpha { SetLayeredWindowAttributes(hwnd, 0, alpha, 2); }
        if active { InvalidateRect(hwnd, std::ptr::null(), 0); }
    }
}
pub(super) fn animation_phase() -> f32 {
    static CLOCK: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    CLOCK.get_or_init(Instant::now).elapsed().as_secs_f32() % 10.0
}
