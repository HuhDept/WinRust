use super::*;

#[test]
fn drag_payload_is_an_existing_shortcut_or_a_new_link_to_an_app() {
    assert_eq!(payload(r"C:\Apps\Editor.LNK", |_| true), Some(Payload::Link));
    assert_eq!(payload(r"C:\Apps\Editor.exe", |_| true), Some(Payload::File));
    assert_eq!(payload(r"C:\Apps\Management.msc", |_| true), Some(Payload::File));
    assert_eq!(payload(r"shell:AppsFolder\Package!App", |_| false), Some(Payload::AppsFolder));
    assert_eq!(payload(r"shell:AppsFolder\manual.txt", |_| true), None);
    assert_eq!(payload(r"C:\Apps\Missing.lnk", |_| false), None);
    assert_eq!(payload(r"C:\Apps\manual.txt", |_| true), None);
    assert_eq!(payload("group:Windows Tools", |_| true), None);
    assert!(entry(Act::PinGroupMember(0)).is_none());
}

#[test]
fn shortcut_name_is_a_safe_windows_component() {
    assert_eq!(shortcut_name(r#" A/B: "C"? Inc. "#), "A_B_ _C__ Inc.lnk");
    assert_eq!(shortcut_name("CON.txt"), "_CON.txt.lnk");
    assert_eq!(shortcut_name("LPT² "), "_LPT².lnk");
    assert_eq!(shortcut_name(" . "), "App.lnk");
    assert_eq!(shortcut_name(&"😀".repeat(70)).encode_utf16().count(), 124);
}

#[test]
fn click_can_become_a_drag_and_pins_wait_for_the_window_edge() {
    let mut p = Press { act: Act::App(0), path: String::new(), name: String::new(), payload: Payload::File,
        down: (10, 10), limit: (4, 5), moved: false, original_pin: None };
    assert!(!p.ready((13, 14), false));
    assert!(!p.crossed((10, 10)));
    assert!(p.ready((14, 10), false));
    assert!(p.crossed((10, 10)));

    for (act, original_pin) in [(Act::PinItem(0), Some(0)), (Act::Fav(4), Some(1))] {
        p.act = act;
        p.original_pin = original_pin;
        p.moved = false;
        assert!(!p.ready((10, 12), true));
        assert!(!p.ready((10, 15), false));
        assert!(p.ready((10, 12), true));
    }

    p.limit = (4, 4);
    p.moved = false;
    let scale = SCALE.replace(1.0);
    let small_move = (15, 10);
    let drag_started = p.ready(small_move, false);
    let crossed = p.crossed(small_move);
    SCALE.set(scale);
    assert!(!drag_started && !crossed);

    p.act = Act::Fav(7);
    p.original_pin = None;
    p.moved = false;
    assert!(p.ready(small_move, false));
}

#[test]
fn win7_pins_and_pinned_mac_favorites_start_an_internal_drag() {
    assert!(matches!(pin_drag_source(Act::PinItem(2), |_| None), Some((PinDragSrc::Top(2), 2))));
    assert!(matches!(pin_drag_source(Act::Fav(7), |ai| (ai == 7).then_some(2)),
        Some((PinDragSrc::MacFav { ai: 7, pin_idx: 2 }, 2))));
    assert!(pin_drag_source(Act::Fav(7), |_| None).is_none());
}

#[test]
fn mac_favorite_reorder_restores_the_original_pin_index() {
    let before = PinLayout::parse("Editor.exe\nTerminal.exe\nBrowser.exe");
    let mut layout = before.clone();
    assert!(layout.reorder_top(0, 2));
    assert!(restore_pin_order(&mut layout, PinDragSrc::MacFav { ai: 7, pin_idx: 2 }, 0, "editor.exe"));
    assert_eq!(layout, before);
}
