//! Painting of the zone editor: the zones with their widths, the lines between them, the buttons.
use super::*;

const BACK: u32 = rgb(18, 20, 26);
const ZONE: u32 = rgb(48, 53, 66);
const EDGE: u32 = rgb(120, 128, 148);
const BUTTON: u32 = rgb(72, 79, 98);
const WHITE: u32 = rgb(255, 255, 255);
const DIM: u32 = rgb(190, 196, 210);

unsafe fn rounded(dc: HDC, r: Rt, fill: u32, edge: u32, rad: i32) {
    let (brush, pen) = (CreateSolidBrush(fill), CreatePen(PS_INSIDEFRAME, 1, edge));
    let (ob, op) = (SelectObject(dc, brush as _), SelectObject(dc, pen as _));
    RoundRect(dc, r.0, r.1, r.2, r.3, rad, rad);
    SelectObject(dc, ob);
    SelectObject(dc, op);
    DeleteObject(brush as _);
    DeleteObject(pen as _);
}

unsafe fn text(dc: HDC, s: &str, r: Rt, px: i32, color: u32) {
    let f = CreateFontW(-px, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
    let old = SelectObject(dc, f as _);
    SetTextColor(dc, color);
    SetBkMode(dc, TRANSPARENT as _);
    let mut rc = RECT { left: r.0, top: r.1, right: r.2, bottom: r.3 };
    DrawTextW(dc, wide(s).as_ptr(), -1, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_NOCLIP);
    SelectObject(dc, old);
    DeleteObject(f as _);
}

pub(super) unsafe fn paint(h: HWND, s: &St) {
    let mut ps: PAINTSTRUCT = zeroed();
    let screen = BeginPaint(h, &mut ps);
    let mut cr: RECT = zeroed();
    GetClientRect(h, &mut cr);
    let dc = CreateCompatibleDC(screen);
    let bmp = CreateCompatibleBitmap(screen, cr.right, cr.bottom);
    if !dc.is_null() && !bmp.is_null() {
        let old = SelectObject(dc, bmp as _);
        draw(dc, cr, s);
        BitBlt(screen, 0, 0, cr.right, cr.bottom, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
    }
    DeleteObject(bmp as _);
    DeleteDC(dc);
    EndPaint(h, &ps);
}

unsafe fn draw(dc: HDC, cr: RECT, s: &St) {
    let px = |v: i32| v * s.dpi / 96;
    let back = CreateSolidBrush(BACK);
    FillRect(dc, &cr, back);
    DeleteObject(back as _);
    let Some(plan) = s.plan() else { return };
    let accent = pal().accent;
    for z in plan.zones() {
        rounded(dc, z, ZONE, EDGE, px(16));
    }
    let top = plan.ys()[0];
    let mid = (top.0 + top.1) / 2;
    for (c, x) in s.edit.cols.iter().zip(plan.xs()) {
        text(dc, &format!("{c:.0} %"), (x.0, mid - px(56), x.1, mid), px(40), WHITE);
        text(dc, &format!("{} px", x.1 - x.0), (x.0, mid, x.1, mid + px(32)), px(16), DIM);
    }
    let all = s.handles();
    let hot = |h: Hit| s.hover == Some(h);
    for &(h, r) in &all {
        let label = match h {
            Hit::Line(i) => {
                // a grip in the middle of the line, wider while it is held
                let on = hot(h) || s.drag == Some(i);
                let (cx, cy, w) = ((r.0 + r.2) / 2, (top.0 + top.1) / 2, px(if on { 6 } else { 3 }));
                if on {
                    rounded(dc, (cx - px(1), r.1, cx + px(1) + 1, r.3), accent, accent, 0);
                }
                rounded(dc, (cx - w, cy - px(48), cx + w, cy + px(48)), if on { accent } else { WHITE }, if on { accent } else { WHITE }, w * 2);
                continue;
            }
            Hit::Split(_) | Hit::MoreRows | Hit::MoreGap => "+",
            Hit::Remove(_) => "×",
            Hit::FewerRows | Hit::LessGap => "−",
            Hit::Cancel => t!("Отмена", "Cancel", tw: "取消", uk: "Скасувати", pl: "Anuluj", de: "Abbrechen", fr: "Annuler", es: "Cancelar"),
            Hit::Save => t!("Сохранить", "Save", tw: "儲存", uk: "Зберегти", pl: "Zapisz", de: "Speichern", fr: "Enregistrer", es: "Guardar"),
        };
        let fill = if h == Hit::Save { accent } else { BUTTON };
        rounded(dc, r, if hot(h) { mix(fill, WHITE, 0.2) } else { fill }, EDGE, px(12));
        let small = matches!(h, Hit::Save | Hit::Cancel);
        text(dc, label, r, px(if small { 15 } else { 22 }), if h == Hit::Save { on_accent() } else { WHITE });
    }
    // what the two pairs of buttons set, between them
    let at = |h: Hit| all.iter().find(|x| x.0 == h).map_or((0, 0, 0, 0), |x| x.1);
    let between = |a: Hit, b: Hit| (at(a).2, at(a).1, at(b).0, at(b).3);
    let rows = t!("Ряды", "Rows", tw: "列", uk: "Ряди", pl: "Rzędy", de: "Zeilen", fr: "Lignes", es: "Filas");
    let gap = t!("Отступ", "Gap", tw: "間距", uk: "Відступ", pl: "Margines", de: "Abstand", fr: "Marge", es: "Margen");
    for (r, name, value) in [(between(Hit::FewerRows, Hit::MoreRows), rows, s.edit.rows.to_string()), (between(Hit::LessGap, Hit::MoreGap), gap, format!("{} px", s.edit.gap))] {
        let half = (r.1 + r.3) / 2;
        text(dc, name, (r.0, r.1, r.2, half), px(12), DIM);
        text(dc, &value, (r.0, half, r.2, r.3), px(15), WHITE);
    }
}

/// `cargo test -p topbar look_at_the_editor -- --ignored` paints it into a file, with no window on the screen.
#[test]
#[ignore = "writes zone-editor.bmp to the temp folder"]
fn look_at_the_editor() {
    let m = (0, 0, 5120, 1440);
    let mut s = St { edit: Edit::new(&store::Zones::default(), store::Class::SuperUltrawide), monitor: m, work: m, dpi: 120, drag: None, hover: Some(Hit::Line(0)) };
    s.change(|e| e.move_line(0, 28.0));
    unsafe {
        let mut bi: BITMAPINFO = zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: m.2, biHeight: -m.3, biPlanes: 1, biBitCount: 32, ..zeroed() };
        let (dc, mut bits) = (CreateCompatibleDC(null_mut()), null_mut());
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let old = SelectObject(dc, bmp as _);
        draw(dc, RECT { left: 0, top: 0, right: m.2, bottom: m.3 }, &s);
        GdiFlush();
        let data = std::slice::from_raw_parts(bits as *const u8, (m.2 * m.3 * 4) as usize);
        let head = std::slice::from_raw_parts(&bi.bmiHeader as *const _ as *const u8, 40);
        let mut out = b"BM".to_vec();
        out.extend((54 + data.len() as u32).to_le_bytes());
        out.extend([0; 4]);
        out.extend(54u32.to_le_bytes());
        out.extend(head);
        out.extend(data);
        std::fs::write(std::env::temp_dir().join("zone-editor.bmp"), out).unwrap();
        SelectObject(dc, old);
        DeleteObject(bmp as _);
        DeleteDC(dc);
    }
}
