use super::*;

#[test]
fn bar_reveal_overrides_fullscreen_until_cleared() {
    clear_bar_reveal();
    assert!(!bar_revealed());
    assert!(hide_for_fullscreen(true, bar_revealed()));
    BAR_REVEAL.set(true);
    assert!(bar_revealed());
    assert!(!hide_for_fullscreen(true, bar_revealed()));
    assert!(!hide_for_fullscreen(false, bar_revealed()));
    clear_bar_reveal();
    assert!(!bar_revealed());
    assert!(hide_for_fullscreen(true, bar_revealed()));
    assert_eq!(fullscreen_bar_fix(false, 1.0, false, true), FullscreenBarFix::None);
    assert_eq!(fullscreen_bar_fix(true, 0.95, true, true), FullscreenBarFix::Slide);
    assert_eq!(fullscreen_bar_fix(true, 1.0, false, true), FullscreenBarFix::Slide);
    assert_eq!(fullscreen_bar_fix(true, 0.0, false, true), FullscreenBarFix::Hide);
    assert_eq!(fullscreen_bar_fix(true, 0.0, true, true), FullscreenBarFix::None);
    assert_eq!(fullscreen_bar_fix(true, 0.0, false, false), FullscreenBarFix::None);
}

#[test]
fn a_covered_bar_stays_hidden_while_another_monitor_has_the_focus() {
    let bar = [1920, 1032, 3840, 1080]; // on monitor 2, right of monitor 1
    let win = |monitor, zoomed, rect| Front { monitor, class: "Notepad".into(), zoomed, rect };
    let left = || win(1, true, [-8, -8, 1928, 1040]);
    let full = || win(2, true, [1912, -8, 3848, 1088]);
    let small = || win(2, false, [2000, 100, 2600, 700]);
    let desktop = || Front { class: "Progman".into(), ..win(1, false, [0, 0, 3840, 1080]) };
    let hides = |focused, windows: Vec<Front>| covered(2, bar, focused, windows.into_iter());
    assert!(hides(Some(left()), vec![left(), full()]), "the focus is on monitor 1");
    assert!(hides(Some(desktop()), vec![full()]), "the desktop has the focus");
    assert!(hides(None, vec![full()]), "nothing has it");
    assert!(!hides(Some(left()), vec![left(), small(), full()]), "a small window is in front on monitor 2");
    assert!(!hides(Some(left()), vec![left()]), "monitor 2 is empty");
    // with the focus on monitor 2 its window decides, as on a single monitor
    assert!(hides(Some(full()), vec![small()]));
    assert!(!hides(Some(small()), vec![full()]));
}

#[test]
fn a_pointer_rounded_to_the_far_edge_is_still_on_the_screen() {
    assert!(on_monitor((1365, 300), [0, 0, 1365, 768], &[])); // 2047 of 2048 pixels seen at 150 %
    assert!(on_monitor((600, 768), [0, 0, 1365, 768], &[]));
    assert!(!on_monitor((1366, 300), [0, 0, 1365, 768], &[]));
    assert!(!on_monitor((-1, 300), [0, 0, 1365, 768], &[]));
}

