//! The ACL and Previous Versions controls paint their own white backgrounds.
//! Apply the palette to Windows' client rendering, leaving the live controls
//! responsible for the text, checks, focus, selection, input and accessibility.
use super::*;
mod lists;

// Hardware is hosted in a second dialog. Avoid touching arbitrary nested
// dialogs contributed by other property sheet extensions.
pub(super) unsafe fn hardware(h: HWND, sheet: HWND) -> bool {
    let page = GetParent(h);
    GetParent(page) == sheet && GetClassLongW(page, GCW_ATOM) == 32770
        && GetClassLongW(h, GCW_ATOM) == 32770
        && class(GetDlgItem(h, 1412)) == "SysListView32"
        && class(GetDlgItem(h, 1413)) == "Button"
}

pub(super) unsafe fn attach(h: HWND, sheet: HWND, kind: &str, restore: bool) {
    if kind == "SysListView32" {
        lists::attach(h, sheet, restore);
        return;
    }
    let parent = GetParent(h);
    if matches!(kind, "SysTreeView32" | "ListBox" | "ComboBox" | "Button") {
        if restore {
            crate::properties_style::focus::detach(h);
        } else if (parent == sheet || (GetParent(parent) == sheet && GetClassLongW(parent, GCW_ATOM) == 32770)
            || hardware(parent, sheet)) && (kind != "Button" || !controls::custom_button(h, parent != sheet))
        {
            crate::properties_style::focus::attach(h);
        }
        return;
    }
    let (page, proc): (HWND, SUBCLASSPROC) = match kind {
        "CHECKLIST_ACLUI" => (parent, Some(checklist)),
        "DirectUIHWND" if class(parent) == "SHELLDLL_DefView" => (GetParent(parent), Some(native)),
        "Static" if GetWindowLongW(h, GWL_STYLE) & 31 == 3 && class(parent) == "CHECKLIST_ACLUI" =>
            (GetParent(parent), Some(native)),
        _ => return,
    };
    if GetParent(page) != sheet || GetClassLongW(page, GCW_ATOM) != 32770 { return; }
    if restore { RemoveWindowSubclass(h, proc, THEME_ID); }
    else { SetWindowSubclass(h, proc, THEME_ID, 0); }
    if kind == "CHECKLIST_ACLUI" {
        RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_FRAME | RDW_INVALIDATE);
    }
}

mod permissions;

// Each permission name and its Allow/Deny marks are separate static windows.
// Let the shell choose their contents as the selected principal changes.
unsafe extern "system" fn checklist(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    if m == WM_NCDESTROY { RemoveWindowSubclass(h, Some(checklist), id); }
    if matches!(m, WM_ERASEBKGND | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN) {
        if let Some(t) = atmos::current() {
            let dc = wp as HDC;
            SetDCBrushColor(dc, t.pal.bg);
            if m == WM_ERASEBKGND {
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                FillRect(dc, &r, GetStockObject(DC_BRUSH));
                return 1;
            }
            SetTextColor(dc, t.pal.text);
            SetBkColor(dc, t.pal.bg);
            return GetStockObject(DC_BRUSH) as isize;
        }
    }
    let result = DefSubclassProc(h, m, wp, lp);
    match m {
        WM_PRINT if wp != 0 && lp & PRF_NONCLIENT as isize != 0 => permissions::rail(h, wp as HDC),
        WM_NCPAINT | WM_PAINT | WM_VSCROLL | WM_MOUSEWHEEL | WM_KEYDOWN | WM_NCMOUSELEAVE
        | WM_NCLBUTTONDOWN | WM_NCLBUTTONUP | WM_CAPTURECHANGED => permissions::rail(h, ptr::null_mut()),
        WM_NCMOUSEMOVE if wp == HTVSCROLL as usize => permissions::rail(h, ptr::null_mut()),
        _ => {}
    }
    result
}

unsafe extern "system" fn native(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    if m == WM_NCDESTROY { RemoveWindowSubclass(h, Some(native), id); }
    if m == WM_PRINTCLIENT || (m == WM_PAINT && GetUpdateRect(h, ptr::null_mut(), 0) != 0) {
        if let Some(t) = atmos::current() {
            let target = if m == WM_PAINT { GetDC(h) } else { wp as HDC };
            if !target.is_null() {
                let ok = paint(h, target, m == WM_PAINT, t);
                if m == WM_PAINT { ReleaseDC(h, target); }
                if ok { return 0; }
            }
        }
    }
    DefSubclassProc(h, m, wp, lp)
}

// DirectUI draws its own headers and rows. The ACL marks are opaque icons.
// Ask the controls for their current client images, even for partial repaints.
unsafe fn paint(h: HWND, target: HDC, screen: bool, t: &atmos::Theme) -> bool {
    let mut r = RECT::default();
    if GetClientRect(h, &mut r) == 0 || !(1..=4096).contains(&r.right) || !(1..=4096).contains(&r.bottom) {
        return false;
    }
    let params = BP_PAINTPARAMS { cbSize: size_of::<BP_PAINTPARAMS>() as u32, dwFlags: BPPF_NOCLIP | BPPF_ERASE, ..Default::default() };
    let mut dc = ptr::null_mut();
    if BufferedPaintInit() < 0 { return false; }
    let buffer = BeginBufferedPaint(target, &r, BPBF_TOPDOWNDIB, &params, &mut dc);
    let mut ok = false;
    if buffer != 0 {
        let mut bits = ptr::null_mut();
        let mut stride = 0;
        if !dc.is_null() && GetBufferedPaintBits(buffer, &mut bits, &mut stride) >= 0
            && !bits.is_null() && (r.right..=8192).contains(&stride) {
            DefSubclassProc(h, WM_PRINTCLIENT, dc as _, (PRF_CLIENT | PRF_ERASEBKGND) as _);
            GdiFlush();
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (stride*r.bottom) as usize);
            if tint(pixels, stride as usize, r.right as usize, t.pal.bg, t.pal.text) {
                // Leave the update region intact until we know the native control rendered.
                let mut ps = PAINTSTRUCT::default();
                let dest = if screen { BeginPaint(h, &mut ps) } else { target };
                ok = BitBlt(dest, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY) != 0;
                if screen {
                    EndPaint(h, &ps);
                    if !ok { InvalidateRect(h, &ps.rcPaint, 1); }
                }
            }
        }
        EndBufferedPaint(buffer, 0);
    }
    BufferedPaintUnInit();
    ok
}

fn tint(pixels: &mut [u32], stride: usize, width: usize, bg: u32, ink: u32) -> bool {
    // Ignore unsupported WM_PRINTCLIENT and already-dark native renderers.
    let mut white = 0;
    for row in pixels.chunks_exact(stride) {
        white += row[..width].iter().filter(|&&c| c & 0xffffff == 0xffffff).count();
    }
    let area = width * (pixels.len()/stride);
    if white * 8 < area || white == area { return false; }
    let shades: [u32; 256] = std::array::from_fn(|gray| {
        // Keep the pale inherited checkmarks readable beside the black labels.
        let coverage = if gray <= 180 { 255 - gray/2 } else { (255-gray)*165/75 };
        let color = winrust_common::style::mix(bg, ink, coverage as f32 / 255.);
        color.swap_bytes() >> 8 // COLORREF to 32-bit DIB
    });
    for row in pixels.chunks_exact_mut(stride) {
        for pixel in &mut row[..width] {
            let [b,g,r,_] = pixel.to_le_bytes();
            *pixel = if r == g && g == b {
                shades[r as usize]
            } else {
                // Reverse lightness but retain the hue of highlights and icons.
                let delta = 255 - r.max(g).max(b) as i32 - r.min(g).min(b) as i32;
                let shift = |v: u8| (v as i32 + delta) as u8;
                u32::from_le_bytes([shift(b),shift(g),shift(r),0])
            };
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_background_text_and_faint_acl_marks_without_touching_padding() {
        let mut pixels = [0xffffffff, 0, 0x123456, 0xffffff, 0xb3b3b3, 0x654321];
        assert!(tint(&mut pixels, 3, 2, 0x2b2b2b, 0xcaffb8));
        assert_eq!(&pixels[..4], &[0x2b2b2b, 0xb8ffca, 0x123456, 0x2b2b2b]);
        assert!((0x88..0xff).contains(&((pixels[4] >> 8) & 255)));
        assert_eq!(pixels[5], 0x654321);
    }

    #[test]
    fn leaves_empty_and_dark_native_rendering_alone() {
        for original in [[0; 8], [0xffffff; 8], [0x242424; 8]] {
            let mut pixels = original;
            assert!(!tint(&mut pixels, 4, 4, 0x2b2b2b, 0xcaffb8));
            assert_eq!(pixels, original);
        }
    }
}
