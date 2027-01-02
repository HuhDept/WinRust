    use super::*;
    use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE};

    fn fence_with(items: &[&str]) -> Fence {
        let mut s = Sheet::new("f");
        s.items = items.iter().map(|s| s.to_string()).collect();
        Fence { sheets: vec![s], active: 0, x: 10, y: 20, w: 300, h: 260, locked: false, hwnd: std::cell::Cell::new(0), sel: std::cell::RefCell::new(Selection::default()) }
    }

    fn fence_titles(titles: &[&str]) -> Fence {
        let mut f = fence_with(&[]);
        f.sheets = titles.iter().map(|t| Sheet::new(t)).collect();
        f
    }

    fn titles(f: &Fence) -> Vec<String> { f.sheets.iter().map(|s| s.title.clone()).collect() }

    #[test]
    fn only_a_tab_itself_is_a_drop_tab() {
        ui::set_dpi(96);
        let widths = tab_widths(&fence_titles(&["A", "B"]).sheets, 400);
        assert_eq!(tab_under(sc(TITLE_INSET), &widths), Some(0));
        assert_eq!(tab_under(sc(TITLE_INSET) + widths[0] + sc(TAB_GAP), &widths), Some(1));
        assert_eq!(tab_under(0, &widths), None);
        assert_eq!(tab_under(plus_left(&widths) + 1, &widths), None);
    }

    #[test]
    fn each_fence_remembers_its_active_sheet_and_old_files_keep_the_last() {
        ui::set_dpi(96);
        let mut a = fence_titles(&["A", "B", "C"]);
        a.active = 1;
        let mut b = fence_titles(&["X", "Y"]);
        b.active = 0;
        b.w = 400;
        let text = save_text(&[a, b]);
        assert!(text.contains("fence\t10\t20\t300\t260\nactive\t1\nsheet\tA"));
        assert!(text.contains("fence\t10\t20\t400\t260\nactive\t0\nsheet\tX"));
        let back = load_text(&text);
        assert_eq!(back.len(), 2);
        assert_eq!((back[0].active, titles(&back[0])), (1, vec!["A".to_string(), "B".into(), "C".into()]));
        assert_eq!((back[1].active, titles(&back[1])), (0, vec!["X".to_string(), "Y".into()]));
        // a stale index is clamped to a real tab
        assert_eq!(load_text(&text.replacen("active\t1", "active\t99", 1))[0].active, 2);
        // files written before the active line existed keep the old last-sheet behaviour
        let old = "fence\t10\t20\t400\t300\nsheet\tA\titems\ticons\t100\nsheet\tB\titems\ticons\t100\n";
        assert_eq!(load_text(old)[0].active, 1);
    }

    #[test]
    fn tabs_reorder_within_their_own_fence() {
        ui::set_dpi(96);
        let mut f = fence_titles(&["A", "B", "C", "D"]);
        f.active = 0;
        let mut fences = vec![f];
        let moved = move_sheet(&mut fences, 0, 0, 0, 2).unwrap();
        assert_eq!((moved.target, moved.at, moved.removed_hwnd), (0, 2, 0));
        assert_eq!(titles(&fences[0]), ["B", "C", "A", "D"]);
        assert_eq!(fences[0].active, 2); // selection follows the moved sheet
        let moved = move_sheet(&mut fences, 0, 2, 0, 0).unwrap();
        assert_eq!(moved.at, 0);
        assert_eq!(titles(&fences[0]), ["A", "B", "C", "D"]);
        assert_eq!(fences[0].active, 0);
        assert!(move_sheet(&mut fences, 0, 1, 0, 1).is_none());
        assert!(move_sheet(&mut fences, 0, 1, 0, 4).is_none());
        assert_eq!(titles(&fences[0]), ["A", "B", "C", "D"]);
    }

    #[test]
    fn a_dragged_tab_can_join_another_fence_and_takes_the_focus_there() {
        let mut a = fence_titles(&["A", "B", "C"]);
        a.active = 1;
        a.hwnd.set(11);
        let b = Fence { hwnd: std::cell::Cell::new(22), ..fence_titles(&["X", "Y"]) };
        let mut fences = vec![a, b];
        let moved = move_sheet(&mut fences, 0, 1, 1, 1).unwrap();
        assert_eq!((moved.target, moved.at, moved.removed_hwnd), (1, 1, 0));
        assert_eq!(titles(&fences[0]), ["A", "C"]);
        assert_eq!(fences[0].active, 1); // the next sheet takes the gap left behind
        assert_eq!(titles(&fences[1]), ["X", "B", "Y"]);
        assert_eq!(fences[1].active, 1);
        // moving the last sheet back to the end of the first fence
        let moved = move_sheet(&mut fences, 1, 2, 0, 2).unwrap();
        assert_eq!(moved.target, 0);
        assert_eq!(titles(&fences[0]), ["A", "C", "Y"]);
        assert_eq!(fences[0].active, 2);
        assert_eq!(titles(&fences[1]), ["X", "B"]);
        assert_eq!(fences[1].active, 1);
    }

    #[test]
    fn a_single_sheet_fence_moves_as_a_whole_into_another() {
        let a = Fence { hwnd: std::cell::Cell::new(123), ..fence_titles(&["S"]) };
        let b = Fence { hwnd: std::cell::Cell::new(456), ..fence_titles(&["X", "Y"]) };
        let mut fences = vec![a, b];
        let moved = move_sheet(&mut fences, 0, 0, 1, 2).unwrap();
        assert_eq!((moved.target, moved.at, moved.removed_hwnd), (0, 2, 123));
        assert_eq!(fences.len(), 1);
        assert_eq!(titles(&fences[0]), ["X", "Y", "S"]);
        assert_eq!(fences[0].active, 2);
        assert_eq!(fences[0].hwnd.get(), 456);
    }

    #[test]
    fn a_full_fence_refuses_a_dropped_sheet_without_changing_either() {
        let mut src = fence_titles(&["A", "B"]);
        src.active = 1;
        let mut full = fence_with(&[]);
        full.sheets = (0..MAX_SHEETS).map(|k| Sheet::new(&format!("T{k}"))).collect();
        let mut fences = vec![src, full];
        assert!(move_sheet(&mut fences, 0, 1, 1, 0).is_none());
        assert_eq!(titles(&fences[0]), ["A", "B"]);
        assert_eq!(fences[0].active, 1);
        assert_eq!(fences[1].sheets.len(), MAX_SHEETS);
        // reordering inside a full fence still works
        assert!(move_sheet(&mut fences, 1, 0, 1, MAX_SHEETS - 1).is_some());
        assert_eq!(fences[1].active, MAX_SHEETS - 1);
    }

    #[test]
    fn tearing_a_sheet_off_makes_a_new_fence_and_keeps_the_neighbour_active() {
        let mut f = fence_titles(&["A", "B", "C"]);
        f.active = 1;
        f.w = 500;
        f.h = 400;
        let mut fences = vec![f];
        let idx = detach_sheet_at(&mut fences, 0, 1, 100, 200, 500, 400).unwrap();
        assert_eq!(idx, 1);
        assert_eq!(titles(&fences[0]), ["A", "C"]);
        assert_eq!(fences[0].active, 1);
        assert_eq!(titles(&fences[1]), ["B"]);
        assert_eq!(fences[1].active, 0);
        assert_eq!((fences[1].x, fences[1].y, fences[1].w, fences[1].h), (100, 200, 500, 400));
        // tearing the other draggable sheet leaves [A] alone; a one-sheet fence cannot be torn further
        let idx2 = detach_sheet_at(&mut fences, 0, 1, 10, 20, 500, 400).unwrap();
        assert_eq!(titles(&fences[0]), ["A"]);
        assert_eq!(fences[0].active, 0);
        assert_eq!(titles(&fences[idx2]), ["C"]);
        assert!(detach_sheet_at(&mut fences, 0, 0, 0, 0, 500, 400).is_none());
        assert_eq!(fences.len(), 3);
        assert_eq!(titles(&fences[0]), ["A"]);
        let mut single = vec![fence_titles(&["only"])];
        assert!(detach_sheet_at(&mut single, 0, 0, 0, 0, 320, 260).is_none());
        assert_eq!(single.len(), 1);
    }

    #[test]
    fn drop_slots_use_tab_centres_and_tear_off_fences_stay_on_screen() {
        ui::set_dpi(96);
        let sheets = fence_titles(&["Write Paper", "A", "Notes"]);
        let widths = tab_widths(&sheets.sheets, 600);
        assert!(widths.iter().all(|&w| w >= sc(64)));
        assert!(widths[0] > widths[1]);
        let centre = |k: usize| plus_left(&widths[..k]) + widths[k] / 2;
        assert_eq!(tab_insert_slot(0, &widths), 0);
        assert_eq!(tab_insert_slot(centre(0), &widths), 0);
        assert_eq!(tab_insert_slot(centre(0) + 1, &widths), 1);
        assert_eq!(tab_insert_slot(centre(1) - 1, &widths), 1);
        assert_eq!(tab_insert_slot(centre(2) + 1, &widths), 3);
        assert_eq!(tab_insert_slot(10_000, &widths), 3);
        assert_eq!(reorder_index(0, 0), None);
        assert_eq!(reorder_index(0, 1), None);
        assert_eq!(reorder_index(0, 2), Some(1));
        assert_eq!(reorder_index(2, 0), Some(0));
        assert_eq!(reorder_index(2, 2), None);
        assert_eq!(reorder_index(2, 3), None);
        assert!(tab_marker_x(0, &widths) < tab_marker_x(1, &widths) && tab_marker_x(1, &widths) < tab_marker_x(3, &widths));
        assert!(!drag_passed(4, -4, 4, 4));
        assert!(drag_passed(5, 0, 4, 4));
        assert!(drag_passed(0, -5, 4, 4));
        assert_eq!(detached_position(-100, -50, 400, 300, 0, 0, 1920, 1080), (0, 0));
        assert_eq!(detached_position(1800, 1000, 400, 300, 0, 0, 1920, 1080), (1520, 780));
        assert_eq!(detached_position(500, 400, 2500, 1400, 0, 0, 1920, 1080), (0, 0));
    }

    #[test]
    fn only_the_grip_resizes_and_each_side_uses_its_own_axis() {
        ui::set_dpi(96);
        let (w, h, edge) = (400, 300, 6);
        // a real on-screen window origin: WM_NCHITTEST reports screen coordinates, not client ones
        let origin = POINT { x: 820, y: 224 };
        let hit = |x: i32, y: i32| fence_hit_test(POINT { x: origin.x + x, y: origin.y + y }, origin, w, h, edge);
        assert_eq!(hit(200, 150), HTCLIENT);
        assert_eq!(hit(w / 2, h / 2), HTCLIENT);
        assert_eq!(hit(w - edge - 1, h / 2), HTCLIENT);
        assert_eq!(hit(w - edge, h / 2), HTRIGHT);
        assert_eq!(hit(w - 1, h - edge - 1), HTRIGHT);
        assert_eq!(hit(w / 2, h - edge), HTBOTTOM);
        assert_eq!(hit(w - edge - 1, h - 1), HTBOTTOM);
        assert_eq!(hit(w / 2, 0), HTTOP);
        assert_eq!(hit(0, h / 2), HTLEFT);
        assert_eq!(hit(0, 0), HTTOPLEFT);
        assert_eq!(hit(w - 1, 0), HTTOPRIGHT);
        assert_eq!(hit(0, h - 1), HTBOTTOMLEFT);
        assert_eq!(hit(w - 1, h - 1), HTBOTTOMRIGHT);
        assert_eq!(hit(w - edge, h - edge), HTBOTTOMRIGHT);
        // the blank title bar stays client area: it drags the fence and shows the arrow, never a resize pointer
        assert_eq!(hit(w - 90, 15), HTCLIENT);
        assert_eq!(hit(w - edge - 1, 15), HTCLIENT);
        assert_eq!(hit(10, 15), HTCLIENT);
        assert_eq!(hit(w - edge, 15), HTRIGHT);
    }

    #[test]
    fn minimum_width_fits_every_tab_plus_and_a_trailing_drag_gap() {
        ui::set_dpi(96);
        let (tab, gap) = (sc(64), sc(TAB_GAP));
        let control_inset = sc(PLUS_W) + sc(PLUS_TRAILING_GAP) + sc(24) + sc(EDGE).max(6).max(sc(TITLE_INSET));
        let mut one = fence_titles(&["A"]);
        let mut four = fence_titles(&["A", "B", "C", "D"]);
        let mut five = fence_titles(&["A", "B", "C", "D", "E"]);
        for f in [&mut one, &mut four, &mut five] {
            for s in &mut f.sheets { s.scale = 100; s.view = View::Icons; }
        }
        let pad2 = 2 * sc(PAD);
        let cw = sc(82);
        let snapped = |n: i32| {
            let title = sc(TITLE_INSET) + n * (tab + gap) + control_inset;
            let floor = title.max(pad2 + 2 * cw);
            let cols = ((floor - pad2 + cw - 1) / cw).max(2);
            pad2 + cols * cw
        };
        // one sheet: the title bar minimum and the two-icon-column minimum both apply, rounded up to whole columns
        assert_eq!(min_fence_width(&one.sheets, 0), snapped(1));
        assert_eq!(min_fence_width(&five.sheets, 0), snapped(5));
        // widening the minimum adds exactly one more usable icon column, never a dead right-hand strip
        assert_eq!(min_fence_width(&five.sheets, 0) - min_fence_width(&four.sheets, 0), cw);
        assert_eq!((min_fence_width(&five.sheets, 0) - pad2) % cw, 0);
        // at the minimum width the "+" is followed by one whole "+"-width of blank, grabbable title bar before the grip
        assert_eq!(PLUS_TRAILING_GAP, PLUS_W);
        let min_five = min_fence_width(&five.sheets, 0);
        assert!(plus_left(&[sc(64); 5]) + sc(PLUS_W) + sc(PLUS_TRAILING_GAP) <= min_five - sc(TITLE_INSET) - sc(24));
        assert!(plus_left(&[sc(64); 5]) + sc(PLUS_W) < min_five - sc(TITLE_INSET) - sc(24));
        ui::set_dpi(192);
        assert_eq!(plus_left(&[sc(64); 5]), 696);
        assert_eq!(min_fence_width(&five.sheets, 0), 1016); // title bar rounded up to whole 164 px icon columns
    }

    #[test]
    fn a_narrow_saved_fence_widens_to_its_tab_bar() {
        ui::set_dpi(96);
        let mut s = String::from("fence\t10\t20\t40\t20\n");
        for k in 0..5 { s.push_str(&format!("sheet\t{k}\titems\ticons\t100\n")); }
        let fences = load_text(&s);
        assert_eq!(fences.len(), 1);
        assert_eq!(fences[0].w, min_fence_width(&fences[0].sheets, fences[0].active));
        assert_eq!(fences[0].h, min_fence_height());
        assert!(min_fence_height() >= title_h() + sc(PAD) * 2 + sc(ROW) * 3);
    }

    #[test]
    fn fences_survive_a_save_load_round_trip() {
        ui::set_dpi(96);
        let mut s = Sheet::new("资料");
        s.folder = Some(PathBuf::from(r"D:\docs"));
        s.view = View::List;
        s.scale = 125;
        let mut f = fence_with(&["微信.lnk", "报告.docx"]);
        f.x = 12; f.y = 34; f.w = 400; f.h = 300;
        f.sheets.push(s);
        let expected_w = snap_fence_width(&f.sheets, f.active, 400);
        let back = load_text(&save_text(&[f]));
        assert_eq!(back.len(), 1);
        let f = &back[0];
        assert_eq!((f.x, f.y, f.w, f.h), (12, 34, expected_w, 300));
        assert_eq!(f.sheets.len(), 2);
        assert_eq!(f.sheets[0].items, ["微信.lnk", "报告.docx"]);
        assert_eq!(f.sheets[0].scale, desktop::desktop_scale()); // a new sheet starts at the desktop's size
        assert_eq!(f.sheets[1].folder.as_deref(), Some(Path::new(r"D:\docs")));
        assert_eq!(f.sheets[1].view, View::List);
        assert_eq!(f.sheets[1].scale, 125);
    }

    #[test]
    fn an_empty_file_loads_nothing_and_bad_lines_are_skipped() {
        assert!(load_text("").is_empty());
        assert!(load_text("fence\t1\t2\nsheet\nitem\nrubbish").iter().all(|f| f.sheets.is_empty()));
    }

    #[test]
    fn old_pixel_sizes_map_onto_the_desktop_presets() {
        assert_eq!(parse_scale("16"), 75);
        assert_eq!(parse_scale("32"), 100);
        assert_eq!(parse_scale("48"), 125);
        assert_eq!(parse_scale("85"), 85);
        assert_eq!(parse_scale("junk"), 100);
    }

    #[test]
    fn a_bar_colour_is_dark_or_light_by_its_luminance() {
        assert!(luminance(0x101010) < 0.5);
        assert!(luminance(0xF0F0F0) > 0.5);
    }

    #[test]
    fn a_whole_fence_merge_is_atomic_when_the_combined_tab_count_exceeds_the_limit() {
        let mut src = fence_titles(&["A", "B"]);
        src.active = 1;
        src.sel.borrow_mut().select_only(1);
        let mut dst = fence_titles(&[]);
        dst.sheets = (0..MAX_SHEETS - 1).map(|k| Sheet::new(&format!("T{k}"))).collect(); // 31 sheets: one slot left
        dst.active = MAX_SHEETS - 2;
        let before_dst = titles(&dst);
        let mut fences = vec![src, dst];
        // 31 + 2 = 33 > 32: neither side loses or reorders anything.
        assert!(!merge_all_sheets(&mut fences, 0, 1));
        assert_eq!(titles(&fences[0]), ["A", "B"]);
        assert_eq!((fences[0].active, fences[0].sel.borrow().items.clone()), (1, vec![1]));
        assert_eq!(titles(&fences[1]), before_dst);
        assert_eq!(fences[1].active, MAX_SHEETS - 2);
        assert!(!merge_all_sheets(&mut fences, 1, 1)); // a fence never merges into itself
        assert_eq!(titles(&fences[1]), before_dst);
        // With exactly enough room the whole source is appended, in order, and the target activates its last sheet.
        fences[1].sheets.pop(); // 30 + 2 = 32
        assert!(merge_all_sheets(&mut fences, 0, 1));
        assert!(fences[0].sheets.is_empty());
        assert_eq!(fences[0].active, 0);
        let merged = titles(&fences[1]);
        assert_eq!(merged.len(), MAX_SHEETS);
        assert_eq!(&merged[merged.len() - 2..], ["A", "B"]);
        assert_eq!(fences[1].active, MAX_SHEETS - 1);
    }

    #[test]
    fn fence_item_drops_report_only_a_non_destructive_allowed_copy() {
        use windows::Win32::System::Ole::{DROPEFFECT_LINK, DROPEFFECT_MOVE};
        let all = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
        assert_eq!(fence_drop_effect(all.0, true), DROPEFFECT_COPY);
        assert_eq!(fence_drop_effect(DROPEFFECT_COPY.0, true), DROPEFFECT_COPY);
        assert_eq!(fence_drop_effect(DROPEFFECT_MOVE.0, true), DROPEFFECT_NONE); // MOVE-only source: refuse, never claim MOVE
        assert_eq!(fence_drop_effect(DROPEFFECT_LINK.0, true), DROPEFFECT_NONE);
        assert_eq!(fence_drop_effect(all.0, false), DROPEFFECT_NONE); // duplicate, folder-mirror sheet or ineligible target
        let existing = vec!["A".to_string(), "B".to_string()];
        let incoming = vec!["B".to_string(), "C".to_string(), "C".to_string(), "D".to_string()];
        assert_eq!(new_names(&existing, &incoming), ["C", "D"]);
        let only_duplicates = vec!["B".to_string(), "A".to_string()];
        assert!(new_names(&existing, &only_duplicates).is_empty());
    }

    #[test]
    fn folder_drops_offer_copy_and_move_in_a_floating_menu() {
        use windows::Win32::System::Ole::{DROPEFFECT_COPY, DROPEFFECT_MOVE};
        ui::set_dpi(96);
        let (w, h) = menu_size();
        let rects = choice_rects(w, h);
        assert_eq!(rects.map(|(a, _)| a), [DropAction::Copy, DropAction::Move]);
        let (copy_r, move_r) = (rects[0].1, rects[1].1);
        assert!(copy_r.bottom < move_r.top, "the rows are stacked in the floating window");
        assert!(copy_r.left >= 0 && copy_r.top > 0 && move_r.right <= w && move_r.bottom <= h);
        let c = POINT { x: (copy_r.left + copy_r.right) / 2, y: (copy_r.top + copy_r.bottom) / 2 };
        let m = POINT { x: (move_r.left + move_r.right) / 2, y: (move_r.top + move_r.bottom) / 2 };
        assert_eq!(choice_hit(w, h, c), Some(DropAction::Copy));
        assert_eq!(choice_hit(w, h, m), Some(DropAction::Move));
        assert_eq!(choice_hit(w, h, POINT { x: c.x, y: copy_r.top - 1 }), None);
        assert_eq!(choice_hit(w, h, POINT { x: -1, y: c.y }), None);
        assert!(DropAction::Copy.allowed(DROPEFFECT_COPY.0));
        assert!(!DropAction::Copy.allowed(DROPEFFECT_MOVE.0));
        assert!(DropAction::Copy.allowed(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0));
        assert!(DropAction::Move.allowed(DROPEFFECT_MOVE.0));
        assert!(!DropAction::Move.allowed(DROPEFFECT_COPY.0));
    }

    #[test]
    fn the_menu_goes_right_of_a_list_row_and_meets_an_icon_folder_at_its_center_corner() {
        ui::set_dpi(96);
        let work = RECT { left: 0, top: 0, right: 1000, bottom: 800 };
        let size = menu_size();
        let icon = RECT { left: 15, top: 206, right: 31, bottom: 222 };
        let p = place_menu(View::List, icon, POINT { x: 20, y: 210 }, size, work);
        assert_eq!(p, (icon.right + sc(4), icon.top), "list mode puts the menu directly right of the list icon");
        assert!(p.0 + size.0 <= work.right);
        let center = RECT { left: 500, top: 300, right: 501, bottom: 301 };
        let p = place_menu(View::Icons, center, POINT { x: 500, y: 300 }, size, work);
        assert!(p.0 == 500 || p.0 + size.0 == 500, "a corner meets the icon center's x");
        assert!(p.1 == 300 || p.1 + size.1 == 300, "a corner meets the icon center's y");
        assert!(p.0 >= 0 && p.1 >= 0 && p.0 + size.0 <= 1000 && p.1 + size.1 <= 800);
        assert_eq!(place_menu(View::Icons, center, POINT { x: 480, y: 280 }, size, work), (500, 300), "away from the pointer");
        assert_eq!(place_menu(View::Icons, center, POINT { x: 520, y: 320 }, size, work), (500 - size.0, 300 - size.1));
        let edge = RECT { left: 980, top: 300, right: 981, bottom: 301 };
        let p = place_menu(View::Icons, edge, POINT { x: 979, y: 300 }, size, work);
        assert!(p.0 >= 0 && p.0 + size.0 <= 1000 && p.1 >= 0 && p.1 + size.1 <= 800, "flip to a corner that fits");
        assert!(p.0 == 980 || p.0 + size.0 == 980);
        assert!(p.1 == 300 || p.1 + size.1 == 300);
    }
    #[test]
    fn folder_drops_go_to_a_folder_item_or_the_mapped_folder() {
        ui::set_dpi(96);
        let (w, h) = (400, 300);
        let mut sh = Sheet::new("items");
        sh.items = vec!["docs".into(), "notes.txt".into()];
        let is_dir = |p: &Path| p.ends_with("docs");
        let (x, y, cw, ch) = icon_slot(0, w, sh.scale);
        let on_docs = POINT { x: x + cw / 2, y: y + ch / 2 };
        let got = folder_for_drop(&sh, w, h, on_docs, is_dir).unwrap();
        assert_eq!(got.0, item_path(&sh, "docs"));
        let px = sc(sh.px());
        assert_eq!((got.1.left, got.1.top), (x + (cw - px) / 2 + px / 2, y + sc(6) + px / 2), "the anchor is the icon graphic's centre");
        assert_eq!((got.1.right - got.1.left, got.1.bottom - got.1.top), (1, 1));
        sh.view = View::List;
        let got = folder_for_drop(&sh, w, h, POINT { x: PAD + 2, y: list_slot(0).0 + 2 }, is_dir).unwrap();
        assert_eq!(got.0, item_path(&sh, "docs"));
        let (ly, lh) = list_slot(0);
        let (lx, lpx) = (PAD + sc(3), sc(16));
        assert_eq!((got.1.left, got.1.top, got.1.right, got.1.bottom), (lx, ly + (lh - lpx) / 2, lx + lpx, ly + (lh + lpx) / 2), "list mode anchors on the 16 px list icon, not the whole row");
        sh.view = View::Icons;
        let (x, y, cw, ch) = icon_slot(1, w, sh.scale);
        let on_file = POINT { x: x + cw / 2, y: y + ch / 2 };
        assert!(folder_for_drop(&sh, w, h, on_file, is_dir).is_none());
        assert!(folder_for_drop(&sh, w, h, POINT { x: w - 1, y: h - 1 }, is_dir).is_none());
        let mut mirror = Sheet::new("mirror");
        mirror.items = vec!["leaf".into()];
        mirror.folder = Some(PathBuf::from(r"Z:\mirror"));
        let pt = POINT { x: w - 1, y: h - 1 };
        let got = folder_for_drop(&mirror, w, h, pt, is_dir).unwrap();
        assert_eq!(got.0, mirror.folder.clone().unwrap());
        assert_eq!((got.1.left, got.1.top), (pt.x, pt.y));
        assert!(folder_for_drop(&mirror, w, h, POINT { x: 10, y: title_h() - 1 }, is_dir).is_none());
    }

    #[test]
    fn a_choice_panel_opens_only_for_an_allowed_effect_and_clears_again() {
        drop_choice::close_all();
        let anchor = RECT { left: 20, top: 30, right: 100, bottom: 120 };
        let pointer = POINT { x: 25, y: 60 };
        assert!(!begin(0, PathBuf::from(r"C:\f"), anchor, pointer, windows::Win32::System::Ole::DROPEFFECT_LINK.0));
        assert!(state(0).is_none());
        let allowed = DROPEFFECT_COPY.0 | windows::Win32::System::Ole::DROPEFFECT_MOVE.0;
        assert!(begin(0, PathBuf::from(r"C:\f"), anchor, pointer, allowed));
        assert_eq!(state(0).map(|s| s.hot), Some(None));
        assert!(state(1).is_none());
        assert!(set_hot(0, Some(DropAction::Copy)));
        assert_eq!(state(0).and_then(|s| s.hot), Some(DropAction::Copy));
        assert!(!set_hot(0, Some(DropAction::Copy)));
        // sweeping onto another folder re-targets the same floating menu and clears the old hover
        let anchor2 = RECT { left: 140, top: 30, right: 220, bottom: 120 };
        assert!(begin(0, PathBuf::from(r"C:\g"), anchor2, pointer, allowed));
        let s = state(0).unwrap();
        assert_eq!(s.folder, PathBuf::from(r"C:\g"));
        assert_eq!((s.anchor.left, s.anchor.top), (anchor2.left, anchor2.top));
        assert_eq!(s.hot, None);
        assert!(!close(1));
        assert!(state(0).is_some());
        assert!(close(0));
        assert!(state(0).is_none());
    }

    #[test]
    fn a_drop_never_copies_a_folder_into_itself_or_moves_what_is_already_there() {
        let to = Path::new(r"C:\dest");
        let paths = [PathBuf::from(r"C:\dest\a.txt"), PathBuf::from(r"C:\other\b.txt"), PathBuf::from(r"C:\dest\inner"), PathBuf::from(r"C:\dest")];
        assert_eq!(operable_paths(&paths, to, true), vec![paths[0].clone(), paths[1].clone(), paths[2].clone()]);
        assert_eq!(operable_paths(&paths, to, false), vec![paths[1].clone()]);
        assert!(operable_paths(&[], to, true).is_empty());
    }

    #[test]
    fn item_selection_supports_multiple_toggle_ranges_and_release() {
        let mut s = Selection::default();
        assert!(s.items.is_empty()); // a fresh fence highlights nothing
        s.select_only(2);
        assert_eq!((s.items.as_slice(), s.anchor), (&[2][..], Some(2)));
        s.toggle(4);
        assert_eq!((s.items.as_slice(), s.anchor), (&[2, 4][..], Some(4))); // Ctrl-click adds
        s.toggle(2);
        assert_eq!((s.items.as_slice(), s.anchor), (&[4][..], Some(2))); // Ctrl-click removes again
        s.extend_to(1);
        assert_eq!((s.items.as_slice(), s.anchor), (&[1, 2][..], Some(2))); // Shift replaces the selection with the anchored range
        s.extend_to(3);
        assert_eq!((s.items.as_slice(), s.anchor), (&[2, 3][..], Some(2)));
        s.clear();
        assert!(s.items.is_empty() && s.anchor.is_none());
        s.select_all(4);
        assert_eq!((s.items.as_slice(), s.anchor), (&[0, 1, 2, 3][..], Some(0)));
        s.retain(2);
        assert_eq!((s.items.as_slice(), s.anchor), (&[0, 1][..], Some(0)));

        let mut items: Vec<String> = ["A", "B", "C", "D", "E"].into_iter().map(String::from).collect();
        assert_eq!(release_names(&mut items, &[3, 0, 3, 99]), 2); // unsorted, duplicate and stale indexes are safe
        assert_eq!(items, ["B", "C", "E"]);
        assert_eq!(release_names(&mut items, &[]), 0);
    }

    #[test]
    fn marquee_selects_items_whose_cells_intersect_the_dragged_rectangle() {
        ui::set_dpi(96);
        let mut sh = Sheet::new("range");
        sh.view = View::List;
        sh.items = (0..5).map(|k| format!("item{k}")).collect();
        let w = 400;
        let y0 = list_slot(0).0;
        let start = POINT { x: 100, y: y0 + 2 };
        let end = POINT { x: 150, y: list_slot(2).0 + 2 };
        assert_eq!(marquee_hits(&sh, w, start, end), [0, 1, 2]);
        assert_eq!(marquee_hits(&sh, w, end, start), [0, 1, 2], "dragging up-left selects the same range");
        assert!(marquee_hits(&sh, w, start, start).is_empty(), "a plain click is not a band");
        assert!(marquee_hits(&sh, w, POINT { x: 100, y: y0 + 2 }, POINT { x: 150, y: y0 + 2 }).is_empty());
        assert!(marquee_hits(&sh, w, POINT { x: 100, y: list_slot(4).0 + 30 }, POINT { x: 150, y: list_slot(4).0 + 60 }).is_empty());
    }

    #[test]
    fn mirrored_folder_populates_and_refreshes_its_sheet_from_disk() {
        let base = std::env::temp_dir().join(format!("winrust-fence-mirror-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("子目录")).unwrap();
        fs::write(base.join("Desktop.INI"), b"hidden").unwrap();
        fs::write(base.join("Beta.txt"), b"b").unwrap();
        fs::write(base.join("alpha.txt"), b"a").unwrap();
        fs::write(base.join("中文.txt"), b"zh").unwrap();
        let mut sh = Sheet::new("资料");
        sh.folder = Some(base.clone());
        assert!(refresh_sheet_folder(&mut sh));
        assert_eq!(sh.items, ["alpha.txt", "Beta.txt", "中文.txt", "子目录"]);
        assert!(!refresh_sheet_folder(&mut sh), "unchanged folder contents do not churn the sheet or selection");
        fs::write(base.join("new.txt"), b"n").unwrap();
        assert!(refresh_sheet_folder(&mut sh));
        assert!(sh.items.iter().any(|n| n == "new.txt"));
        fs::remove_file(base.join("new.txt")).unwrap();
        assert!(refresh_sheet_folder(&mut sh));
        assert!(!sh.items.iter().any(|n| n == "new.txt"));
        // An unavailable folder keeps the last good listing rather than blanking it on a transient error.
        let before = sh.items.clone();
        sh.folder = Some(base.join("missing"));
        assert!(!refresh_sheet_folder(&mut sh));
        assert_eq!(sh.items, before);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn mouse_packets_decode_signed_x_and_y_independently() {
        let pack = |x: i16, y: i16| (((y as u16 as u32) << 16) | x as u16 as u32) as isize;
        let p = mouse_point(pack(123, 456));
        assert_eq!((p.x, p.y), (123, 456)); // the old marquee bug reused x for y
        let p = mouse_point(pack(-20, -30)); // captured drags outside the window have negative client coordinates
        assert_eq!((p.x, p.y), (-20, -30));
        let p = mouse_point(pack(-20, 456));
        assert_eq!((p.x, p.y), (-20, 456));
    }

    #[test]
    fn cached_rgba_shell_icon_is_copied_to_the_scratch_surface_without_losing_color() {
        crate::ui::gdiplus_start();
        unsafe {
            use windows_sys::Win32::Graphics::GdiPlus::{GdipCreateBitmapFromScan0, GdipDisposeImage, GpBitmap, GpImage};
            let px = 32;
            let mut bits = vec![0xFF09_94DDu32; (px * px) as usize]; // premultiplied opaque Notepad-- blue, like the Shell cache
            let mut bitmap: *mut GpBitmap = ptr::null_mut();
            assert_eq!(GdipCreateBitmapFromScan0(px, px, px * 4, 0x000E_200Bu32 as i32, bits.as_mut_ptr() as *mut u8, &mut bitmap), 0);
            assert!(!bitmap.is_null());
            let scratch = Scratch::new(px, px).unwrap();
            draw_cached_icon_gp(scratch.dc, bitmap, px);
            let out = scratch.pixels();
            drop(scratch);
            assert_eq!(out[(px * px / 2) as usize], 0xFF09_94DD, "direct cached draw keeps the icon's fill and RGBA color");
            GdipDisposeImage(bitmap as *mut GpImage);
        }
    }

    #[test]
    fn premultiplied_text_is_unpremultiplied_once_before_source_over() {
        let mut surf = Surface::new(1, 1);
        surf.fill_round(RECT { left: 0, top: 0, right: 1, bottom: 1 }, 0xFFFF_FFFF, 0);
        // 50 % coverage of a white brush in a premultiplied scratch buffer: RGB already equals the coverage.
        surf.over_premultiplied(&[0x8080_8080], 1, 1, 0, 0);
        assert_eq!(surf.px[0], 0xFFFF_FFFF, "multiplying by alpha twice would turn this into a dark gray edge");
    }

    #[test]
    fn icon_captions_wrap_like_desktop_labels_and_expand_without_truncation_when_selected() {
        crate::ui::set_dpi(96);
        assert_eq!(desk_alpha::label_max_width(48, 78), 66); // 100 % desktop Medium tile, inside its 4 px side padding
        assert_eq!(desk_alpha::label_max_width(32, 76), 58); // 75 % Small preset
        unsafe {
            let scratch = Scratch::new(320, 64).unwrap();
            let w = 102; // a two-column-width caption area: wide enough to show realistic word breaks
            for label in ["示例应用", "SampleTool Alpha.bat", "SampleTool 示例.bat", "SampleProject_TechnicalSpecification_TestFixture_Revision_2026.docx"] {
                let lines = wrapped_icon_label(scratch.dc, label, w, MAX_ICON_LABEL_LINES);
                assert!((1..=MAX_ICON_LABEL_LINES).contains(&lines.len()));
                assert!(lines.iter().all(|line| measure_fence_text(scratch.dc, line).0 <= w), "{lines:?} overflows {w}");
                if !lines.last().is_some_and(|l| l.ends_with('\u{2026}')) {
                    let rejoined = lines.join(" ");
                    assert!(rejoined == label || rejoined.replace(' ', "") == label.replace(' ', ""), "text lost without an ellipsis: {label:?} => {lines:?}");
                }
            }
            let short = wrapped_icon_label(scratch.dc, "示例应用", w, MAX_ICON_LABEL_LINES);
            assert_eq!(short, ["示例应用"], "a short caption uses one line and is not padded or truncated");
            // Long mixed names must spell the desktop's single Unicode ellipsis on the final line, never a third line.
            let full_name = "SampleProject_TechnicalSpecification_TestFixture_Revision_2026.docx";
            let long = wrapped_icon_label(scratch.dc, full_name, w, MAX_ICON_LABEL_LINES);
            assert_eq!(long.len(), 2);
            assert!(long[1].ends_with('\u{2026}') && long[1].matches('\u{2026}').count() == 1, "{long:?}");
            // A selected icon expands the same wrap to every line, with no ellipsis and no character lost.
            let all = wrapped_icon_label(scratch.dc, full_name, w, usize::MAX);
            assert!(all.len() > MAX_ICON_LABEL_LINES, "{all:?}");
            assert_eq!(all.concat(), full_name);
            assert!(all.iter().all(|line| !line.contains('\u{2026}')), "{all:?}");
            assert!(all.iter().all(|line| measure_fence_text(scratch.dc, line).0 <= w), "{all:?}");
            let spaced_name = "SampleTool 示例.bat";
            let spaced = wrapped_icon_label(scratch.dc, spaced_name, w, usize::MAX);
            // A line may break at the space, which then ends neither line.
            assert_eq!(spaced.concat().replace(' ', ""), spaced_name.replace(' ', ""), "expanded wrapping keeps the complete caption at any font width: {spaced:?}");
            assert!(spaced.iter().all(|line| !line.contains('\u{2026}')), "{spaced:?}");
        }
    }

    #[test]
    fn directwrite_renders_native_grayscale_coverage_for_fence_text() {
        crate::ui::set_dpi(96);
        unsafe {
            let scratch = Scratch::new(160, 48).unwrap();
            let r = RECT { left: 4, top: 4, right: 156, bottom: 44 };
            assert!(draw_text_native(scratch.dc, "13:34 Sample Text", r, 0x001A_1A1A, false));
            let px = scratch.pixels();
            let covered: Vec<u32> = px.iter().copied().filter(|p| p >> 24 != 0).collect();
            assert!(covered.len() > 20, "the native renderer must produce visible glyph coverage");
            assert!(covered.iter().all(|p| { let a = p >> 24; let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255); r == g && g == b && r <= a + 1 }), "grayscale premultiplied coverage, not ClearType color fringes");
            assert!(covered.iter().any(|p| { let a = p >> 24; a > 32 && a < 240 }), "antialiased edge coverage must be present");
        }
    }

    #[test]
    fn light_mode_icon_shadows_are_low_alpha_neutral_gray_while_dark_mode_keeps_black() {
        let source = [0xFF26_2626u32, 0x8012_3456, 0x0000_0000];
        let light = icon_shadow_pixels(&source, false);
        assert_eq!((light[0] >> 24, light[0] & 0x00FF_FFFF), (64, 0x0080_8080)); // quarter strength, neutral gray
        assert_eq!((light[1] >> 24, light[1] & 0x00FF_FFFF), (32, 0x0080_8080)); // scales with antialiased coverage
        assert_eq!(light[2], 0);
        assert!(light[0] >> 24 < source[0] >> 24, "the shadow must stay much lighter than its glyph");
        let dark = icon_shadow_pixels(&source, true);
        assert_eq!(dark[0], 127 << 24); // existing near-black half-alpha halo for white-on-dark text
        assert_eq!(dark[1], 64 << 24);
        assert_eq!(dark[2], 0);
    }

    #[test]
    fn a_mapped_sheet_defaults_its_title_to_the_folder_name() {
        assert_eq!(folder_sheet_title(Path::new(r"D:\Example\示例资料")).as_deref(), Some("示例资料"));
        assert_eq!(folder_sheet_title(Path::new(r"D:\Example\示例资料\")).as_deref(), Some("示例资料"));
        assert_eq!(folder_sheet_title(Path::new(r"C:\")), None); // drive roots have no final component
        assert!(looks_auto_sheet_title("Fence 6") && looks_auto_sheet_title("Вкладка 6") && looks_auto_sheet_title("Фенс 6"));
        assert!(looks_auto_sheet_title("收纳格 12") && looks_auto_sheet_title(&default_sheet_title(3)));
        assert!(!looks_auto_sheet_title("Fence Project"));
        assert!(!looks_auto_sheet_title("我的示例资料"));
        // Mirrors saved before default naming migrate from an auto title; deliberate custom titles survive reload.
        let old = "fence\t10\t20\t400\t300\nsheet\tFence 6\tfolder\tD:\\Example\\示例资料\ticons\t75\n";
        assert_eq!(load_text(old)[0].sheets[0].title, "示例资料");
        let custom = "fence\t10\t20\t400\t300\nsheet\t我的示例\tfolder\tD:\\Example\\示例资料\ticons\t75\n";
        assert_eq!(load_text(custom)[0].sheets[0].title, "我的示例");
    }

    #[test]
    fn manual_item_reorder_moves_single_or_group_and_updates_selection() {
        let base = || ["A", "B", "C", "D", "E"].into_iter().map(String::from).collect::<Vec<_>>();
        let mut items = base();
        assert_eq!(reorder_selected_items(&mut items, &[1], 3), Some(vec![3]));
        assert_eq!(items, ["A", "C", "D", "B", "E"]);
        assert_eq!(reorder_selected_items(&mut items, &[3], 4), Some(vec![4]));
        assert_eq!(items, ["A", "C", "D", "E", "B"]); // empty trailing cell clamps to the last visible position
        let mut items = base();
        assert_eq!(reorder_selected_items(&mut items, &[3, 1], 4), Some(vec![3, 4]));
        assert_eq!(items, ["A", "C", "E", "B", "D"]); // a dragged multi-selection keeps its relative order
        let mut items = base();
        assert_eq!(reorder_selected_items(&mut items, &[1, 3], 3), None); // dropped on itself: no-op
        assert_eq!(items, base());
        assert_eq!(reorder_selected_items(&mut items, &[], 2), None);
        assert_eq!(reorder_selected_items(&mut items, &[1], 99), None);
    }

    #[test]
    fn drop_index_maps_icon_grid_and_list_rows() {
        ui::set_dpi(96);
        let mut sh = Sheet::new("drag");
        sh.view = View::Icons;
        sh.scale = 100;
        sh.items = (0..30).map(|k| format!("I{k}")).collect();
        let w = 800;
        let (_, cw, ch) = fence_metrics(sh.scale);
        let (cw, ch) = (sc(cw).max(1), sc(ch).max(1));
        let cols = ((w - PAD * 2) / cw).max(1) as usize;
        let top = PAD + title_h();
        assert!(cols >= 2);
        assert_eq!(item_drop_index(&sh, w, POINT { x: PAD + 1, y: top + 1 }, 30), Some(0));
        assert_eq!(item_drop_index(&sh, w, POINT { x: PAD + cw + 1, y: top + 1 }, 30), Some(1));
        assert_eq!(item_drop_index(&sh, w, POINT { x: PAD + 1, y: top + ch + 1 }, 30), Some(cols));
        assert_eq!(item_drop_index(&sh, w, POINT { x: w + 500, y: top + ch * 50 }, 30), Some(29)); // empty trailing cell -> end
        assert_eq!(item_drop_index(&sh, w, POINT { x: 20, y: top - 1 }, 30), None); // title bar is not a drop target
        sh.view = View::List;
        assert_eq!(item_drop_index(&sh, w, POINT { x: 200, y: top + 2 }, 30), Some(0));
        assert_eq!(item_drop_index(&sh, w, POINT { x: 200, y: top + sc(ROW) * 2 + 2 }, 30), Some(2));
        assert_eq!(item_drop_index(&sh, w, POINT { x: 200, y: top + sc(ROW) * 99 }, 30), Some(29));
    }

    #[test]
    fn the_open_hit_test_needs_the_paint_width_not_a_stale_saved_one() {
        ui::set_dpi(192);
        let mut sh = Sheet::new("工作");
        sh.scale = 125;
        sh.items = (0..9).map(|k| format!("I{k}")).collect();
        // a fence widened to 1200 px (6 columns) whose saved width lagged at the 640 px new-fence default (3 columns)
        let (live, stale) = (1200, 640);
        let (x, y, cw, ch) = icon_slot(8, live, sh.scale);
        let tail = POINT { x: x + cw / 2, y: y + ch / 2 };
        assert_eq!(item_at(tail, &sh, live, 9), Some(8), "the paint width resolves the tail icon to itself");
        assert_eq!(item_at(tail, &sh, stale, 9), Some(5), "a stale saved width opens another file: the double click must hit-test the live client width");
        // sorting "healed" the drift through fit_min_width, snapping the fence to its 6-tab minimum: exactly 992 px at 192 DPI
        let mut six = fence_titles(&["A", "B", "C", "D", "E", "F"]);
        for s in &mut six.sheets { s.scale = 125; s.view = View::Icons; }
        assert_eq!(min_fence_width(&six.sheets, 0), 992);
        assert!(stale < min_fence_width(&six.sheets, 0) && min_fence_width(&six.sheets, 0) < live, "the minimum sits between the stale and the live width, so the sort both healed the click and resized the fence");
    }

    #[test]
    fn sheet_sort_matches_desktop_rules_and_mirror_order_round_trips() {
        let base = std::env::temp_dir().join(format!("winrust-fence-sort-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("zeta_dir")).unwrap();
        fs::create_dir_all(base.join("alpha_dir")).unwrap();
        for (name, size, stamp) in [("Alpha.txt", 1, 300u64), ("beta.txt", 3, 100), ("gamma.txt", 2, 200)] {
            let p = base.join(name);
            fs::write(&p, vec![b'x'; size]).unwrap();
            let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + stamp);
            fs::OpenOptions::new().write(true).open(&p).unwrap().set_modified(t).unwrap();
        }
        let mut sh = Sheet::new("资料");
        sh.folder = Some(base.clone());
        assert!(refresh_sheet_folder(&mut sh));
        assert!(sort_sheet_items(&mut sh, 0));
        assert_eq!(sh.items, ["alpha_dir", "zeta_dir", "Alpha.txt", "beta.txt", "gamma.txt"]);
        assert!(sort_sheet_items(&mut sh, 3));
        assert_eq!(sh.items, ["alpha_dir", "zeta_dir", "Alpha.txt", "gamma.txt", "beta.txt"]);
        assert!(sort_sheet_items(&mut sh, 1));
        assert_eq!(&sh.items[sh.items.len() - 3..], ["beta.txt", "gamma.txt", "Alpha.txt"]);
        let order = sh.items.clone();
        let mut f = fence_titles(&["placeholder"]);
        f.sheets[0] = sh;
        let back = load_text(&save_text(&[f]));
        assert_eq!(back[0].sheets[0].folder.as_deref(), Some(base.as_path()));
        assert_eq!(back[0].sheets[0].items, order, "a mirror's manual/sorted order survives save and load");
        let mut back_sh = back.into_iter().next().unwrap().sheets.into_iter().next().unwrap();
        assert!(!refresh_sheet_folder(&mut back_sh), "folder polling preserves the saved manual order");
        assert_eq!(back_sh.items, order);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn item_hit_testing_ignores_blank_space_in_icon_and_list_views() {
        ui::set_dpi(96);
        let mut sh = Sheet::new("Fence 1");
        sh.items = vec!["a.txt".into()];
        let w = 340;
        let (x, y, cw, ch) = icon_slot(0, w, sh.scale);
        let ipx = sc(sh.px());
        // Icon view: center of the icon hits, far side/corner blank space misses
        assert_eq!(item_at(POINT { x: x + cw / 2, y: y + sc(6) + ipx / 2 }, &sh, w, 1), Some(0));
        assert_eq!(item_at(POINT { x: x + 1, y: y + 1 }, &sh, w, 1), None);
        assert_eq!(item_at(POINT { x: x + cw - 1, y: y + ch - 1 }, &sh, w, 1), None);
        assert_eq!(item_at(POINT { x: w - 20, y: y + sc(6) + ipx / 2 }, &sh, w, 1), None);

        // List view: clicking on the icon/label hits, clicking trailing blank space on the right misses
        sh.view = View::List;
        let (ly, lh) = list_slot(0);
        assert_eq!(item_at(POINT { x: PAD + sc(28), y: ly + lh / 2 }, &sh, w, 1), Some(0));
        assert_eq!(item_at(POINT { x: w - PAD - 4, y: ly + lh / 2 }, &sh, w, 1), None);
    }

    #[test]
    fn active_tab_visual_helpers_distinguish_multi_sheet_tabs() {
        let c = Colors {
            body: 0x001E_1816,
            tab: 0x002B_2523,
            tab_active: 0x0052_4D4B,
            accent: 0x00FA_A560,
            text: 0x00FF_FFFF,
            dim: 0x0090_9090,
            line: 0x0040_4040,
            dark: true,
        };
        let active_multi = tab_fill_argb(&c, 96, None, true, true, false);
        let inactive_multi = tab_fill_argb(&c, 96, None, false, true, false);
        assert!(
            (active_multi >> 24) > (inactive_multi >> 24),
            "active tab pill should have stronger opacity than inactive tabs in multi-sheet fences"
        );
        assert_eq!(tab_text_color(&c, true, true, false), c.text);
        assert_ne!(tab_text_color(&c, false, true, false), c.text);
        assert_eq!(tab_text_color(&c, true, false, false), c.text);

        let tab = RECT { left: 10, top: 4, right: 90, bottom: 28 };
        let ind = tab_indicator_rect(tab, true, true, false).expect("multi-sheet active tab gets an accent indicator");
        assert!(ind.left > tab.left && ind.right < tab.right);
        assert_eq!(ind.bottom, tab.bottom);
        assert!(ind.bottom > ind.top);
        assert!(tab_indicator_rect(tab, false, true, false).is_none());
        assert!(tab_indicator_rect(tab, true, false, false).is_none());
        assert!(tab_indicator_rect(tab, true, true, true).is_none());
    }

    #[test]
    fn fence_zero_independent_removes_every_tab_tint_but_follow_keeps_the_lift() {
        let c = Colors { body: 0x001E_1816, tab: 0x002B_2523, tab_active: 0x0052_4D4B, accent: 0x00FA_A560, text: 0x00FF_FFFF, dim: 0x0090_9090, line: 0x0040_4040, dark: true };
        let alpha = |setting: Option<u8>, bar: u8, active: bool, picked: bool| -> u32 {
            let body_a = fence_body_alpha(effective_fence_opacity_for(setting, bar));
            tab_fill_argb(&c, body_a, setting, active, true, picked) >> 24
        };
        assert_eq!(alpha(None, 100, true, false), 235);
        assert_eq!(alpha(None, 100, false, false), 170);
        assert_eq!(alpha(None, 0, true, false), 140);
        assert_eq!(alpha(None, 0, false, false), 0);
        assert_eq!(alpha(Some(0), 100, true, false), 0);
        assert_eq!(alpha(Some(0), 100, false, false), 0);
        assert_eq!(alpha(Some(0), 0, true, false), 0);
        assert_eq!(alpha(Some(0), 0, false, false), 0);
        assert_eq!(alpha(Some(50), 100, true, false), 217);
        assert_eq!(alpha(Some(50), 100, false, false), 84);
        assert_eq!(alpha(Some(0), 100, true, true), fence_drag_alpha(0) as u32);
        let tab = RECT { left: 10, top: 4, right: 90, bottom: 28 };
        assert!(tab_indicator_rect(tab, true, true, false).is_some());
    }

    #[test]
    fn move_snapping_aligns_edges_within_threshold_and_preserves_size() {
        let r = RECT { left: 206, top: 95, right: 506, bottom: 295 };
        let snapped = snap_move_rect(r, &[0, 200, 1920], &[0, 100, 1040], 10);
        assert_eq!((snapped.left, snapped.top, snapped.right, snapped.bottom), (200, 100, 500, 300));

        // Right/bottom edges snap too while keeping width and height intact.
        let r2 = RECT { left: 1612, top: 834, right: 1912, bottom: 1034 };
        let snapped2 = snap_move_rect(r2, &[0, 1920], &[0, 1040], 10);
        assert_eq!((snapped2.left, snapped2.top, snapped2.right, snapped2.bottom), (1620, 840, 1920, 1040));

        // Beyond threshold: untouched.
        let far = RECT { left: 250, top: 250, right: 550, bottom: 450 };
        let same = snap_move_rect(far, &[0, 200, 1920], &[0, 100, 1040], 10);
        assert_eq!((same.left, same.top, same.right, same.bottom), (250, 250, 550, 450));
    }

    #[test]
    fn sizing_snapping_only_moves_dragged_edges_and_respects_minimums() {
        // Dragging bottom-right corner snaps right & bottom only, leaving left & top untouched.
        let mut r = RECT { left: 105, top: 104, right: 394, bottom: 293 };
        snap_sizing_rect(&mut r, WMSZ_BOTTOMRIGHT, &[100, 400], &[100, 300], 10, 120, 80);
        assert_eq!((r.left, r.top, r.right, r.bottom), (105, 104, 400, 300));

        // Never shrinks below min_w/min_h even when a snap target lies inside the minimum.
        let mut tight = RECT { left: 100, top: 100, right: 222, bottom: 182 };
        snap_sizing_rect(&mut tight, WMSZ_BOTTOMRIGHT, &[215], &[175], 10, 120, 80);
        assert_eq!((tight.right, tight.bottom), (222, 182));
    }

    #[test]
    fn fence_opacity_defaults_to_the_bar_and_overrides_it_independently() {
        // absent, empty and "follow" all mean: the fence takes the bar's opacity, as before this setting existed
        assert_eq!(parse_fence_opacity(""), None);
        assert_eq!(parse_fence_opacity("follow\n"), None);
        assert_eq!(parse_fence_opacity("junk"), None);
        assert_eq!(effective_fence_opacity_for(None, 70), 70);
        assert_eq!(effective_fence_opacity_for(None, 0), 0);
        // an explicit value stands on its own whatever the bar does: 0% fences over a solid bar, and the reverse
        assert_eq!(parse_fence_opacity("0\n"), Some(0));
        assert_eq!(parse_fence_opacity("150"), Some(100));
        assert_eq!(parse_fence_opacity("-5"), Some(0));
        assert_eq!(effective_fence_opacity_for(Some(0), 100), 0);
        assert_eq!(effective_fence_opacity_for(Some(100), 0), 100);
        assert_eq!(effective_fence_opacity_for(Some(40), 90), 40);
        assert_eq!(format_fence_opacity(None), "follow\n");
        assert_eq!(format_fence_opacity(Some(0)), "0\n");
        assert_eq!(format_fence_opacity(Some(250)), "100\n");
        assert_eq!(FENCE_OPACITY_STEPS, [0, 25, 50, 75, 100]);
        assert_eq!(fence_body_alpha(0), 0);
        assert_eq!(fence_body_alpha(50), 127);
        assert_eq!(fence_body_alpha(100), 255);
        assert_eq!(fence_hit_alpha(0), 1); // a fully transparent body must still take the mouse
        assert_eq!(fence_hit_alpha(9), 9);
        assert!(fence_selection_alpha(0) > 0); // a selection stays visible on a transparent body
        assert!(fence_active_cue(0) && !fence_active_cue(255));
    }

    #[test]
    fn fence_opacity_persists_in_its_own_file_and_reports_write_errors() {
        let dir = std::env::temp_dir().join(format!("winrust-fence-opacity-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join(FENCE_OPACITY_FILE);
        assert_eq!(load_fence_opacity_in(&path), None); // a missing file is the follow-the-bar default
        save_fence_opacity_in(&path, Some(0)).unwrap();
        assert_eq!(load_fence_opacity_in(&path), Some(0));
        assert_eq!(fs::read_to_string(&path).unwrap(), "0\n");
        save_fence_opacity_in(&path, None).unwrap();
        assert_eq!(load_fence_opacity_in(&path), None);
        assert_eq!(fs::read_to_string(&path).unwrap(), "follow\n");
        // the atomic write renames its temp file over the target: nothing but the choice itself is left behind
        let mut names: Vec<String> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, vec![FENCE_OPACITY_FILE.to_string()]);
        // a parent that is a plain file makes the write fail, and the caller hears about it instead of losing the choice silently
        let blocked = dir.join("blocked");
        fs::write(&blocked, b"x").unwrap();
        assert!(save_fence_opacity_in(&blocked.join(FENCE_OPACITY_FILE), Some(25)).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fence_opacity_zero_shows_the_wallpaper_but_keeps_the_cues() {
        ui::set_dpi(96);
        let (body, tab, tab_active, accent, sel) = (0x0020_2020u32, 0x0030_3030u32, 0x0040_4040u32, 0x00E0_7000u32, 0x0050_5050u32);
        let wallpaper = (200i32, 100i32, 50i32); // (r, g, b) behind the fence
        let pct = effective_fence_opacity_for(Some(0), 100); // fence at 0% while the bar is solid: the reported case
        assert_eq!(pct, 0);
        let body_a = fence_body_alpha(pct);
        let mut surf = Surface::new(80, 40);
        surf.fill_round(RECT { left: 0, top: 0, right: 80, bottom: 40 }, desk_icons::argb(fence_hit_alpha(body_a), body), 0);
        let inactive = RECT { left: 4, top: 4, right: 36, bottom: 20 };
        let active = RECT { left: 40, top: 4, right: 72, bottom: 20 };
        surf.fill_round(inactive, desk_icons::argb(body_a, tab), 4);
        surf.fill_round(active, desk_icons::argb(body_a, tab_active), 4);
        if fence_active_cue(body_a) {
            let cue = RECT { left: active.left + 4, top: active.bottom - 2, right: active.right - 4, bottom: active.bottom };
            surf.fill_round(cue, desk_icons::argb(255, accent), 0);
        }
        let selected = RECT { left: 4, top: 24, right: 36, bottom: 38 };
        surf.fill_round(selected, desk_icons::argb(fence_selection_alpha(body_a), sel), 4);
        surf.premultiply();
        // what the compositor shows: the premultiplied pixel over the wallpaper
        let over = |x: i32, y: i32| -> (i32, (i32, i32, i32)) {
            let p = surf.px[(y * surf.w + x) as usize];
            let a = ((p >> 24) & 255) as i32;
            let ch = |c: u32, wp: i32| c as i32 + (wp * (255 - a) + 127) / 255;
            (a, (ch(p & 255, wallpaper.0), ch((p >> 8) & 255, wallpaper.1), ch((p >> 16) & 255, wallpaper.2)))
        };
        let near_wallpaper = |rgb: (i32, i32, i32)| (rgb.0 - wallpaper.0).abs() <= 2 && (rgb.1 - wallpaper.1).abs() <= 2 && (rgb.2 - wallpaper.2).abs() <= 2;
        let (a, rgb) = over(38, 10); // bare body between the tabs
        assert_eq!(a, 1);
        assert!(near_wallpaper(rgb), "the body shows the wallpaper, got {rgb:?}");
        let (_, rgb) = over(20, 12); // an inactive tab: no tint either
        assert!(near_wallpaper(rgb), "an inactive tab shows the wallpaper, got {rgb:?}");
        let (_, rgb) = over(56, 10); // the active tab's own fill is transparent too
        assert!(near_wallpaper(rgb), "the active tab's fill shows the wallpaper, got {rgb:?}");
        let (_, rgb) = over(56, 19); // ...but its cue line marks it out
        assert!(!near_wallpaper(rgb) && [(rgb.0 - wallpaper.0).abs(), (rgb.1 - wallpaper.1).abs(), (rgb.2 - wallpaper.2).abs()].iter().max().copied().unwrap_or(0) > 40, "the active tab cue stays visible, got {rgb:?}");
        let (_, rgb) = over(20, 31); // and a selected item keeps its wash
        assert!((rgb.0 - wallpaper.0).abs() > 10, "the selection stays visible, got {rgb:?}");
        // the reverse independence: a solid fence over a transparent bar paints its own colour
        let mut solid = Surface::new(4, 4);
        solid.fill_round(RECT { left: 0, top: 0, right: 4, bottom: 4 }, desk_icons::argb(fence_hit_alpha(fence_body_alpha(effective_fence_opacity_for(Some(100), 0))), body), 0);
        solid.premultiply();
        let p = solid.px[0];
        assert_eq!((p >> 24) & 255, 255);
        assert_eq!((p & 255, (p >> 8) & 255, (p >> 16) & 255), (0x20, 0x20, 0x20));
    }

    #[test]
    fn fence_blur_drag_and_shadow_decisions() {
        // following the bar keeps the upstream blur rule exactly: on whenever the bar is under 100 %
        assert!(fence_blur_enabled(None, 0));
        assert!(fence_blur_enabled(None, 99));
        assert!(!fence_blur_enabled(None, 100));
        assert!(!fence_blur_enabled(None, 250));
        // an independent fence: no blur fully transparent (the wallpaper itself, not a frosted copy) or solid
        assert!(!fence_blur_enabled(Some(0), 0));
        assert!(!fence_blur_enabled(Some(0), 100));
        assert!(fence_blur_enabled(Some(25), 0));
        assert!(fence_blur_enabled(Some(75), 100));
        assert!(!fence_blur_enabled(Some(100), 0));
        // the dragging cues keep a visible floor instead of quartering away to nothing at 0 %
        assert_eq!(fence_drag_alpha(0), 48);
        assert_eq!(fence_drag_alpha(128), 48);
        assert_eq!(fence_drag_alpha(192), 48);
        assert_eq!(fence_drag_alpha(200), 50);
        assert_eq!(fence_drag_alpha(255), 63);
        // the text halo is a translucent-body device only
        assert!(fence_text_shadow(0) && fence_text_shadow(127) && !fence_text_shadow(128) && !fence_text_shadow(255));
    }

    #[test]
    fn fence_drag_cues_stay_visible_on_a_transparent_body() {
        ui::set_dpi(96);
        let wallpaper = (200i32, 100i32, 50i32);
        let body_a = fence_body_alpha(effective_fence_opacity_for(Some(0), 100));
        assert_eq!(body_a, 0);
        let mut surf = Surface::new(80, 40);
        surf.fill_round(RECT { left: 0, top: 0, right: 80, bottom: 40 }, desk_icons::argb(fence_hit_alpha(body_a), 0x0020_2020), 0);
        // the picked tab's placeholder and the selection being dragged, at their drag alphas
        surf.fill_round(RECT { left: 4, top: 4, right: 36, bottom: 20 }, desk_icons::argb(fence_drag_alpha(body_a), 0x0040_4040), 4);
        surf.fill_round(RECT { left: 4, top: 24, right: 36, bottom: 38 }, desk_icons::argb(fence_drag_alpha(body_a), 0x0050_5050), 4);
        surf.premultiply();
        let over = |x: i32, y: i32| -> (i32, i32, i32) {
            let p = surf.px[(y * surf.w + x) as usize];
            let a = ((p >> 24) & 255) as i32;
            let ch = |c: u32, wp: i32| c as i32 + (wp * (255 - a) + 127) / 255;
            (ch(p & 255, wallpaper.0), ch((p >> 8) & 255, wallpaper.1), ch((p >> 16) & 255, wallpaper.2))
        };
        for (x, y, what) in [(20, 12, "the picked tab placeholder"), (20, 31, "the dragged selection")] {
            let rgb = over(x, y);
            let diff = [(rgb.0 - wallpaper.0).abs(), (rgb.1 - wallpaper.1).abs(), (rgb.2 - wallpaper.2).abs()].iter().max().copied().unwrap_or(0);
            assert!(diff > 8, "{what} stays visible at 0%, got {rgb:?}");
        }
    }

    #[test]
    fn fence_text_halo_contrasts_on_bright_and_dark_wallpaper() {
        ui::set_dpi(96);
        // the mask itself: coverage kept, colour flipped to the opposite shade, empty pixels stay empty
        assert_eq!(text_shadow_pixels(&[0xFFFF_FFFF], true), vec![0xFF00_0000]);
        assert_eq!(text_shadow_pixels(&[0xFF00_0000], false), vec![0xFFFF_FFFF]);
        assert_eq!(text_shadow_pixels(&[0x0000_0000], true), vec![0]);
        assert_eq!(text_shadow_pixels(&[0x8040_4040], true), vec![0x8000_0000]);
        // a solid glyph block stamped the painter's way (halo one pixel to every side, glyph on top) over a
        // transparent body: the outline pixel beside the glyph must read against either wallpaper shade, where
        // the glyph's own colour matches it
        let render = |wallpaper: (i32, i32, i32), text: u32| -> ((i32, i32, i32), (i32, i32, i32)) {
            let mut glyph = vec![0u32; 40 * 40];
            for y in 10..20 { for x in 10..20 { glyph[(y * 40 + x) as usize] = desk_icons::argb(255, text); } }
            let shadow = text_shadow_pixels(&glyph, luminance(text) >= 0.5);
            let mut surf = Surface::new(40, 40);
            surf.fill_round(RECT { left: 0, top: 0, right: 40, bottom: 40 }, desk_icons::argb(fence_hit_alpha(0), 0x0020_2020), 0);
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] { surf.over(&shadow, 40, 40, dx, dy); }
            surf.over(&glyph, 40, 40, 0, 0);
            surf.premultiply();
            let over = |x: i32, y: i32| -> (i32, i32, i32) {
                let p = surf.px[(y * surf.w + x) as usize];
                let a = ((p >> 24) & 255) as i32;
                let ch = |c: u32, wp: i32| c as i32 + (wp * (255 - a) + 127) / 255;
                (ch(p & 255, wallpaper.0), ch((p >> 8) & 255, wallpaper.1), ch((p >> 16) & 255, wallpaper.2))
            };
            (over(15, 15), over(15, 9)) // inside the glyph, and the halo pixel just above it
        };
        let (inside, halo) = render((240, 240, 240), 0x00FF_FFFF); // light text on a bright wallpaper
        assert!(inside.0 > 230 && inside.1 > 230, "the light glyph itself paints, got {inside:?}");
        assert!(halo.0 < 80 && halo.1 < 80 && halo.2 < 80, "its black halo reads on the bright wallpaper, got {halo:?}");
        let (inside, halo) = render((15, 15, 15), 0x0000_0000); // dark text on a dark wallpaper
        assert!(inside.0 < 40 && inside.1 < 40, "the dark glyph itself paints, got {inside:?}");
        assert!(halo.0 > 170 && halo.1 > 170 && halo.2 > 170, "its white halo reads on the dark wallpaper, got {halo:?}");
    }

    #[test]
    fn shell_window_class_filter_skips_desktop_and_taskbar_only() {
        let to_u16 = |s: &str| -> Vec<u16> { s.encode_utf16().collect() };
        for shell_cls in ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
            assert!(is_shell_window_class(&to_u16(shell_cls)), "{shell_cls} should be skipped");
        }
        for app_cls in ["Notepad", "CabinetWClass", "Chrome_WidgetWin_1", ""] {
            assert!(!is_shell_window_class(&to_u16(app_cls)), "{app_cls} should not be skipped");
        }
    }

    #[test]
    fn locked_flag_survives_save_load_round_trip() {
        let mut a = fence_titles(&["Work"]);
        a.locked = true;
        let b = fence_titles(&["Home"]);
        let back = load_text(&save_text(&[a, b]));
        assert_eq!(back.len(), 2);
        assert!(back[0].locked);
        assert!(!back[1].locked);
    }

    #[test]
    fn lock_button_rect_sits_at_right_edge_of_title_bar() {
        let rc = lock_button_rect(340);
        assert!(rc.left > 0 && rc.right < 340);
        assert!(rc.right > rc.left && rc.bottom > rc.top);
    }

    #[test]
    fn scrolled_fence_keeps_hit_testing_and_drop_positions_aligned() {
        ui::set_dpi(144);
        let mut sheet = Sheet::new("Write Paper");
        sheet.scale = 100;
        sheet.items = (0..10).map(|k| format!("Folder {k}")).collect();
        let w = 510;
        let (x, y, cw, ch) = icon_slot(0, w, sheet.scale);
        assert_eq!(icon_slot(3, w, sheet.scale).1, y + ch);
        sheet.first_row = 1;
        let pt = POINT { x: x + cw / 2, y: y + sc(16) };
        assert_eq!(item_at(pt, &sheet, w, 10), Some(3));
        assert_eq!(item_drop_index(&sheet, w, pt, 10), Some(3));
        sheet.clamp_scroll(w, y + 4 * ch);
        assert_eq!(sheet.first_row, 0);
        ui::set_dpi(96);
    }
