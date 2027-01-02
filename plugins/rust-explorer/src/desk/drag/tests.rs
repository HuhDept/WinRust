use super::*;

#[test]
fn claimed_menu_drop_never_falls_back_to_wallpaper() {
    drag_start((10, 20));
    finish_ole(false);
    assert!(!dragging());
    drag_start((10, 20));
    claim_drop(); // an optimized move reports NONE to the source
    finish_ole(true);
    assert!(!dragging());
    drag_start((10, 20));
    dropped_here((80, 90));
    finish_ole(true);
    assert_eq!(DROP_AT.take(), Some((80, 90)));
    assert_eq!(DRAG_FROM.take(), Some((10, 20)));
}
