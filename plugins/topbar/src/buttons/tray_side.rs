//! Move the horizontal system groups as blocks: text stays readable and the clock stays outside.
use super::*;

pub(crate) fn enabled() -> bool { opt(Opt::TrayLeft) != 0 && !vert() && !mac_dock() }

pub(crate) fn mirror(width: i32, span: (i32, i32)) -> (i32, i32) { (width - span.1, width - span.0) }

pub(crate) fn tray_cell(l: &Layout, slot: usize) -> i32 {
    if enabled() { l.apps.1 - (slot as i32 + 1) * sc(24) } else { l.apps.0 + slot as i32 * sc(24) }
}

pub(super) fn arrange(mut l: Layout, width: i32) -> Layout {
    if !enabled() { return l; }
    let end = (0..primary_n() as i32).filter(|&i| i != 0 || !i18n::style::start_left())
        .map(|i| l.btn_pos(i) + l.btn_width(i)).chain(lead_keys().iter().filter_map(|&k| l.lead_pos(k).map(|x| x + l.bw)))
        .max().unwrap_or(l.x0);
    let shift = width - end - l.x0;
    l.x0 += shift;
    l.start_x = if i18n::style::start_left() { width - l.start_x - l.bw } else { l.start_x + shift };
    for x in &mut l.btn_x { *x += shift; }
    if let Some(x) = l.btn_x.first_mut() { *x = l.start_x; }
    l.gear_x = width - l.gear_x - sc(GEAR_X.1);
    l.apps = mirror(width, l.apps); l.wid = mirror(width, l.wid); l.sys = mirror(width, l.sys);
    l.power = mirror(width, l.power); l.clock = mirror(width, l.clock);
    l.edge = false;
    l
}

pub(crate) fn row_limit(l: &Layout, width: i32) -> i32 {
    if !enabled() { return l.apps.0.min(l.wid.0); }
    let width = width - soda_music::width(width);
    let gear = if gear_on_bar() { l.gear_x } else { width };
    let start = if i18n::style::start_left() { l.start_x } else { width };
    gear.min(start) - sc(6)
}

pub(super) fn hit(l: &Layout, x: i32) -> Option<i32> {
    let inside = |s: (i32, i32)| x >= s.0 && x < s.1;
    if inside(l.clock) { return Some(CLOCK); }
    if inside(l.power) { return Some(power_keys().get(((x - l.power.0) / sc(32).max(1)) as usize).copied().unwrap_or(NONE)); }
    if inside(l.sys) { return Some(system_hit(x - l.sys.0)); }
    if inside(l.wid) { return Some(if x < l.wid.0 + widgets::meter_width() { CPU_METER } else { NONE }); }
    if inside(l.apps) { return Some(TAPP + (l.apps.1 - 1 - x) / sc(24).max(1) + i32::from(!tray::chevron_shown())); }
    if x >= 0 && x < l.clock.0 { return Some(SHOWDESK); }
    None
}

#[cfg(test)]
mod tests {
    use super::mirror;

    #[test]
    fn tray_side_layout_and_hit_targets_follow_the_clock_at_each_scale() {
        const CHILD: &str = "WINRUST_TRAY_SIDE_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let profile = std::env::temp_dir().join(format!("wr-tray-side-{}", std::process::id()));
            std::fs::create_dir_all(&profile).unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "buttons::tray_side::tests::tray_side_layout_and_hit_targets_follow_the_clock_at_each_scale", "--nocapture"])
                .env(CHILD, "1").env("APPDATA", &profile).env("ProgramData", &profile).env_remove("WINRUST_STYLE").output().unwrap();
            let _ = std::fs::remove_dir_all(profile);
            assert!(result.status.success(), "{}\n{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
            return;
        }
        use crate::*;
        i18n::style::set_own_style(i18n::style::OwnStyle::Fixed(Style::Win11Light));
        BTNS.set((0..4).map(|_| Btn { pin: None, wins: Vec::new(), icon: null_mut(), mon: 0, title: String::new() }).collect());
        set_opt(Opt::TrayLeft, 1);
        for scale in [1, 2, 3] {
            SCALE.set(scale as f32);
            let (width, height) = (1600 * scale, 48 * scale);
            unsafe {
                let hwnd = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), WS_POPUP, 0, 0, width, height, null_mut(), null_mut(), GetModuleHandleW(null()), null());
                assert!(!hwnd.is_null());
                let l = layout_with_inset(width, 0);
                assert!(l.clock.0 < l.power.0 && l.power.1 <= l.sys.0 && l.sys.1 <= l.apps.0);
                assert_eq!(hit(hwnd, (l.clock.0 + l.clock.1) / 2, height / 2), CLOCK);
                assert_eq!(hit(hwnd, l.gear_x + sc(10), height / 2), GEAR);
                for i in 0..4 { assert_eq!(hit(hwnd, l.btn_pos(i) + l.btn_width(i) / 2, height / 2), i); }
                set_opt(Opt::ShowDeskButton, 1);
                for left in [false, true] {
                    set_opt(Opt::TrayLeft, u32::from(left));
                    let l = layout_with_inset(width, 0);
                    let x = if left { l.clock.0 / 2 } else { l.showdesk_x + sc(showdesk_w() / 2) };
                    assert_eq!(hit(hwnd, x, height / 2), SHOWDESK);
                    assert_eq!(tip_cx(&l, SHOWDESK), x);
                    if !left {
                        let mut reserved = layout_with_inset(width, 0);
                        reserved.wid.0 = reserved.apps.0 - sc(40);
                        assert_eq!(super::row_limit(&reserved, width), reserved.wid.0, "dragging must stop before reserved widget space");
                    }
                }
                set_opt(Opt::ShowDeskButton, 0);
                set_opt(Opt::TrayLeft, 1);
                DestroyWindow(hwnd);
            }
        }
        set_opt(Opt::Segments, 1);
        set_opt(Opt::FitContent, 1);
        assert_eq!(opt(Opt::Segments), 0);
        set_opt(Opt::Segments, 1);
        assert_eq!(opt(Opt::FitContent), 0);
    }
    #[test]
    fn clock_and_tray_groups_reverse_with_the_clock_at_the_outer_edge() {
        for scale in [1, 2, 3] {
            let w = 1200 * scale;
            let clock = mirror(w, (1100 * scale, 1194 * scale));
            let tray = mirror(w, (900 * scale, 960 * scale));
            assert_eq!(clock, (6 * scale, 100 * scale));
            assert!(clock.1 < tray.0);
            assert_eq!(mirror(w, tray), (900 * scale, 960 * scale));
        }
    }
}
