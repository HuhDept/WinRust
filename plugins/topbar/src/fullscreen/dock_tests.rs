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

