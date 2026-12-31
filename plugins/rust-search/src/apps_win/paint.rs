use super::*;

pub(super) unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc0 = BeginPaint(h, &mut ps);
    winrust_common::backbuf::keep_pictures(dc0);
    let mut rc: RECT = zeroed();
    GetClientRect(h, &mut rc);
    let dc = FRAME.with(|f| f.get(dc0, rc.right, rc.bottom));
    if dc.is_null() {
        EndPaint(h, &ps);
        return;
    }
    let sc = ss(|s| s.scale);
    let p = |v: i32| (v as f32 * sc).round() as i32;
    let (bg, txt, dim, acc) = (c_bg(), c_text(), c_dim(), c_accent());
    fill(dc, 0, 0, rc.right, rc.bottom, bg);
    fill(dc, 0, 0, rc.right, p(TITLE_H), HEAD);
    // title
    draw_text(dc, tr!("rust_search.winrust_app_store"), p(24), p(12), HEAD_TEXT, 14, 700, sc);
    let hover = ss(|s| s.hover);
    if hover == Some(Hit::Close) { fill(dc, p(AW - 46), 0, rc.right, p(TITLE_H), (0xE8, 0x11, 0x23)); }
    if hover == Some(Hit::Min) { fill(dc, p(AW - 92), 0, p(AW - 46), p(TITLE_H), (60, 60, 60)); }
    title_glyph(dc, "\u{E921}", AW - 92, sc);
    title_glyph(dc, "\u{E8BB}", AW - 46, sc);
    // search box
    let sb = (p(SIDE), p(62), p(AW - SIDE), p(102));
    let br = CreateSolidBrush(rgb(c_menu_bg())); let rr = RECT { left: sb.0, top: sb.1, right: sb.2, bottom: sb.3 }; FillRect(dc, &rr, br); DeleteObject(br);
    let filt = ss(|s| s.filter.clone());
    let placeholder = if filt.is_empty() { tr!("rust_search.search_projects").to_string() } else { filt };
    let col = if ss(|s| s.filter.is_empty()) { dim } else { txt };
    draw_text(dc, &placeholder, sb.0 + p(12), sb.1 + p(4), col, 12, 400, sc);
    // cards
    let rows = shown();
    let scroll = ss(|s| s.scroll);
    for k in 0..rows.len() {
        let r = card_rect(k, scroll);
        if r.3 < GRID_TOP || r.1 > AH - FOOT_H { continue; }
        let i = rows[k];
        let e = match ss(|s| s.list.as_ref().and_then(|l| l.as_ref()).and_then(|l| l.get(i).cloned())) { Some(e) => e, None => continue };
        // card bg
        let cb = CreateSolidBrush(rgb(c_menu_bg())); let cr_ = RECT { left: p(r.0), top: p(r.1), right: p(r.2), bottom: p(r.3) }; FillRect(dc, &cr_, cb); DeleteObject(cb);
        let tx = p(r.0) + p(12);
        let ty = p(r.1) + p(10);
        draw_text(dc, &e.name, tx, ty, txt, 13, 700, sc);
        draw_text(dc, &trf!("rust_search.by", e.author), tx, ty + p(20), dim, 11, 400, sc);
        draw_text(dc, &e.category, tx, ty + p(38), dim, 11, 400, sc);
        // Reviewed badge
        let badge = tr!("rust_search.reviewed");
        draw_text(dc, badge, tx, ty + p(56), acc, 10, 700, sc);
        // button
        let br = button_rect(r);
        let installed = store::is_installed(&e.name);
        let label = if installed { tr!("rust_search.remove").to_string() } else { tr!("rust_search.install").to_string() };
        let bb = CreateSolidBrush(rgb(if installed { (0x80,0x40,0x40) } else { acc })); let brr = RECT { left: p(br.0), top: p(br.1), right: p(br.2), bottom: p(br.3) }; FillRect(dc, &brr, bb); DeleteObject(bb);
        let fg = if installed { txt } else { bg };
        draw_text(dc, &label, p(br.0) + p(8), p(br.1) + p(4), fg, 11, 700, sc);
    }
    if let Some((t, b)) = view(rows.len()).thumb() {
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * 0.25) as u8;
        fill(dc, p(AW - 12), p(t), p(AW - 7), p(b), (mix(bg.0, txt.0), mix(bg.1, txt.1), mix(bg.2, txt.2)));
    }
    // status line
    let n = match &ss(|s| s.list.clone()) { Some(Some(v)) => v.len(), Some(None) => 0, None => 0 };
    let loading = ss(|s| s.list.is_none());
    let noconn = ss(|s| matches!(s.list, Some(None)));
    let busy = ss(|s| s.busy);
    let status = ss(|s| s.status.clone());
    let msg = if !status.is_empty() { status }
             else if busy { tr!("rust_search.installing").to_string() }
             else if loading { tr!("rust_search.loading").to_string() }
             else if noconn { tr!("rust_search.no_connection").to_string() }
             else if n == 0 { tr!("rust_search.no_approved_projects_yet").to_string() }
             else { trf!("rust_search.approved_projects", n = n) };
    draw_text(dc, &msg, p(SIDE), p(AH - FOOT_H - 24), dim, 11, 400, sc);
    // footer report link
    draw_text(dc, tr!("rust_search.report_an_issue"), p(SIDE), p(AH - FOOT_H + 12), acc, 11, 600, sc);
    FRAME.with(|f| f.show(dc0, &rc));
    EndPaint(h, &ps);
}

thread_local!(static FRAME: winrust_common::backbuf::BackBuffer = const { winrust_common::backbuf::BackBuffer::new() });

fn draw_text(dc: HDC, s: &str, x: i32, y: i32, fg: Rgb, size: i32, weight: i32, sc: f32) {
    unsafe {
        let f = ss(|st| {
            *st.fonts.entry((size, weight)).or_insert_with(|| {
                CreateFontW(-((size as f32 * sc).round() as i32), 0,0,0, weight,0,0,0, DEFAULT_CHARSET as _,0,0,CLEARTYPE_QUALITY as _,0, wide(winrust_common::style::sans_face()).as_ptr()) as isize
            })
        });
        let of = SelectObject(dc, f as *mut _);
        SetTextColor(dc, rgb(fg));
        SetBkMode(dc, 1);
        let mut r = RECT { left: x, top: y, right: x + 600, bottom: y + 40 };
        DrawTextW(dc, wide(s).as_ptr(), -1, &mut r, DT_LEFT | DT_SINGLELINE | DT_VCENTER | winrust_common::reading_order(dc, s));
        SelectObject(dc, of);
    }
}

/// A title bar button's glyph; the bar is dark in every theme.
unsafe fn title_glyph(dc: HDC, s: &str, x: i32, sc: f32) {
    let p = |v: i32| (v as f32 * sc).round() as i32;
    let f = CreateFontW(-p(13), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, CLEARTYPE_QUALITY as _, 0, wide(winrust_common::style::icon_face()).as_ptr());
    let of = SelectObject(dc, f);
    SetTextColor(dc, rgb(HEAD_TEXT));
    SetBkMode(dc, 1);
    let mut r = RECT { left: p(x), top: 0, right: p(x + 46), bottom: p(TITLE_H) };
    DrawTextW(dc, wide(s).as_ptr(), -1, &mut r, DT_CENTER | DT_SINGLELINE | DT_VCENTER | winrust_common::reading_order(dc, s));
    SelectObject(dc, of);
    DeleteObject(f);
}

const HEAD: Rgb = (16, 16, 16);
const HEAD_TEXT: Rgb = (255, 255, 255);