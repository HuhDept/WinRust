use super::*;

// Keep original handles owned by the app and tray caches. Only the temporary variants are ours.
struct Variant(HICON);
impl Drop for Variant {
    fn drop(&mut self) {
        if !self.0.is_null() { unsafe { DestroyIcon(self.0); } }
    }
}

thread_local! {
    static ICONS: RefCell<HashMap<(usize, i32, u32, u32, bool), Variant>> = RefCell::new(HashMap::new());
}

fn is_colored(p: u32) -> bool {
    let a = p >> 24;
    if a < 32 { return false; }
    let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
    (r.max(g).max(b) - r.min(g).min(b)) * 255 > a * 24
}

// The DIB contains premultiplied BGRA. Ignore faint edges when deciding whether a glyph
// disappears into its background. Never flatten a colourful logo or an opaque tile.
// When `allow_badge` is true (system tray icons), a small coloured notification dot (<= 30%
// of opaque pixels) does not prevent recolouring the dominant faint monochrome glyph, and
// the coloured badge pixels themselves are kept untouched.
fn adapt(pixels: &mut [u32], bg: u32, text: u32, allow_badge: bool) -> bool {
    let light = crate::system_theme::is_light_bg(bg);
    let faint = |p: u32| {
        let a = p >> 24;
        let (r, g, b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
        if light { r.min(g).min(b) * 100 >= a * 81 } else { r.max(g).max(b) * 100 <= a * 24 }
    };
    let mut ink = 0;
    let mut mono = 0;
    let mut lost = 0;
    let mut colored = 0;
    for &p in pixels.iter() {
        let a = p >> 24;
        let col = is_colored(p);
        if col && !allow_badge {
            return false; // a coloured logo: leave the whole icon as it is
        }
        if a >= 96 {
            ink += 1;
            if col {
                colored += 1;
            } else {
                mono += 1;
                if faint(p) { lost += 1; }
            }
        }
    }
    if ink == 0 || mono == 0 || ink * 100 > pixels.len() * 85 || colored * 100 > ink * 30 || lost * 100 < mono * 78 {
        return false;
    }
    for p in pixels {
        let a = *p >> 24;
        if a != 0 && !is_colored(*p) && faint(*p) {
            let channel = |shift: u32| (((text >> shift) & 255) * a + 127) / 255;
            *p = (a << 24) | (channel(0) << 16) | (channel(8) << 8) | channel(16);
        }
    }
    true
}

unsafe fn variant(icon: HICON, size: i32, bg: u32, text: u32, allow_badge: bool) -> Variant {
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() { return Variant(null_mut()); }
    let (bmp, bits) = back_buffer(dc, size, size, true);
    let mut result = null_mut();
    if !bits.is_null() {
        let n = (size * size) as usize;
        bits.write_bytes(0, n);
        let old = SelectObject(dc, bmp);
        // smooth GDI+ scaling: DrawIconEx resamples with GDI's nearest-ish filter and blurs an icon at any size but its own
        let ok = crate::mac::draw_icon_temp(dc, icon, 0.0, 0.0, size as f32);
        GdiFlush();
        SelectObject(dc, old);
        if ok && adapt(std::slice::from_raw_parts_mut(bits, n), bg, text, allow_badge) {
            let zeros = vec![0u16; ((size + 15) / 16 * size) as usize];
            let mask = CreateBitmap(size, size, 1, 1, zeros.as_ptr().cast());
            if !mask.is_null() {
                let info = ICONINFO { fIcon: 1, hbmColor: bmp, hbmMask: mask, ..zeroed() };
                result = CreateIconIndirect(&info);
                DeleteObject(mask);
            }
        }
    }
    if !bmp.is_null() { DeleteObject(bmp); }
    DeleteDC(dc);
    Variant(result)
}

/// Drops what was drawn from one icon: tray icons are replaced and their handles reused, so an old bitmap keyed by a stale
/// handle would otherwise be drawn for a new icon.
pub(super) fn forget(icon: HICON) {
    ICONS.with_borrow_mut(|c| c.retain(|k, _| k.0 != icon as usize));
    unsafe { crate::mac::forget_tray_icon(icon) };
}

/// Drops every cached contrast variant: the look or the size of the icons changed.
pub(super) fn clear_cache() {
    ICONS.with_borrow_mut(|c| c.clear());
    unsafe { crate::mac::forget_tray_icons() };
}

unsafe fn draw_impl(dc: HDC, x: i32, y: i32, icon: HICON, size: i32, allow_badge: bool, stable: bool) {
    if icon.is_null() || size <= 0 { return; }
    let smooth = |dc: HDC, x: f32, y: f32, size: f32| {
        let ok = if stable {
            crate::mac::draw_icon_cached(dc, icon, x, y, size)
        } else {
            crate::mac::draw_icon_temp(dc, icon, x, y, size)
        };
        if !ok { DrawIconEx(dc, x as i32, y as i32, icon, size as i32, size as i32, 0, null_mut(), DI_NORMAL); }
    };
    if opt(Opt::NoIconContrast) != 0 {
        smooth(dc, x as f32, y as f32, size as f32);
        return;
    }
    let p = pal();
    let alt = ICONS.with_borrow_mut(|cache| {
        let key = (icon as usize, size, p.bg, p.text, allow_badge);
        if cache.len() >= 512 && !cache.contains_key(&key) { cache.clear(); }
        cache.entry(key).or_insert_with(|| variant(icon, size, p.bg, p.text, allow_badge)).0
    });
    if alt.is_null() {
        // No contrast change needed: draw through GDI+ (bicubic) so a grown icon stays smooth instead of pixelated.
        smooth(dc, x as f32, y as f32, size as f32);
    } else {
        DrawIconEx(dc, x, y, alt, size, size, 0, null_mut(), DI_NORMAL);
    }
}

pub(super) unsafe fn draw(dc: HDC, x: i32, y: i32, icon: HICON, size: i32) {
    draw_impl(dc, x, y, icon, size, false, true);
}

pub(super) unsafe fn draw_tray(dc: HDC, x: i32, y: i32, icon: HICON, size: i32) {
    draw_impl(dc, x, y, icon, size, true, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glyphs_follow_contrast_and_keep_alpha() {
        let mut white = [0xffffffff, 0x80808080, 0, 0];
        assert!(adapt(&mut white, 0xffffff, 0x302010, false));
        assert_eq!(white, [0xff102030, 0x80081018, 0, 0]);
        assert!(!adapt(&mut white, 0xffffff, 0x302010, false));
        let mut dark = [0xff000000, 0x80000000, 0, 0];
        assert!(adapt(&mut dark, 0x161616, 0xffffff, false));
        assert_eq!(dark[0], 0xffffffff);
    }
    #[test]
    fn a_replaced_tray_icon_takes_only_its_own_drawing_along() {
        // The cache check only runs while contrast correction is on, so do not let the user's setting decide it.
        struct ContrastOn(Option<u32>);
        impl ContrastOn {
            fn new() -> Self {
                Self(Some(crate::options::opt_vals()[Opt::NoIconContrast as usize].swap(0, std::sync::atomic::Ordering::Relaxed)))
            }
        }
        impl Drop for ContrastOn {
            fn drop(&mut self) {
                if let Some(v) = self.0.take() {
                    crate::options::opt_vals()[Opt::NoIconContrast as usize].store(v, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        let _contrast = ContrastOn::new();
        unsafe {
            let icon = |uid, id| TIcon {
                hwnd: null_mut(), uid, guid: [0; 16], pid: 0, icon: CopyIcon(LoadIconW(null_mut(), id)), cb: 0, ver: 0, hidden: false,
                standard_tip: false, tip: String::new(), key: "fixture".into(), overflow_key: uid.to_string(),
            };
            let apps = TAPPS.replace(vec![icon(7, IDI_APPLICATION), icon(8, IDI_WARNING)]);
            let (meter, other) = TAPPS.with_borrow(|t| (t[0].icon, t[1].icon));
            let dc = CreateCompatibleDC(null_mut());
            for ic in [meter, other] { draw_tray(dc, 0, 0, ic, 16); }
            let kept = |ic: HICON| ICONS.with_borrow(|c| c.keys().any(|k| k.0 == ic as usize));
            assert!(kept(meter) && kept(other));

            // Shell_NotifyIcon(NIM_MODIFY, NIF_ICON) of the first one
            let mut d = vec![0u8; 964];
            (d[4], d[16], d[20]) = (1, 7, 2);
            d[28..32].copy_from_slice(&(LoadIconW(null_mut(), IDI_ERROR) as isize as i32).to_le_bytes());
            let data = Cds { dw: 1, cb: d.len() as u32, p: d.as_ptr() };
            assert_eq!(tray_proc(null_mut(), WM_COPYDATA, 0, &data as *const Cds as LPARAM), 1);
            assert_ne!(TAPPS.with_borrow(|t| t[0].icon), meter);
            assert!(!kept(meter), "its handle may come back for another icon");
            assert!(kept(other), "the other icons did not change");

            DeleteDC(dc);
            ICONS.with_borrow_mut(|c| c.clear());
            for x in TAPPS.replace(apps) { DestroyIcon(x.icon); }
        }
    }
    #[test]
    fn logos_and_tiles_are_preserved() {
        for mut logo in [[0xff0088ff, 0xffffffff, 0, 0], [0xffffffff; 4], [0; 4]] {
            let before = logo;
            assert!(!adapt(&mut logo, 0xffffff, 0, false));
            assert_eq!(before, logo);
        }
    }
    #[test]
    fn a_coloured_mark_keeps_the_whole_icon() {
        // mostly dark glyph with a red mark: app icons with coloured accents stay untouched
        let mut dark = [0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xffff0000, 0, 0, 0];
        let before = dark;
        assert!(!adapt(&mut dark, 0x161616, 0xffffff, false));
        assert_eq!(before, dark);
        // white glyph with a red accent on a light background
        let mut light = [0xffffffff, 0xffffffff, 0xffffffff, 0xffffffff, 0xffff0000, 0, 0, 0];
        let before = light;
        assert!(!adapt(&mut light, 0xffffff, 0x000000, false));
        assert_eq!(before, light);
    }
    #[test]
    fn tray_monochrome_glyph_with_small_badge_is_adapted_preserving_badge() {
        // dark monochrome tray glyph + small red unread dot on a dark bar (20% coloured)
        let mut dark = [0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xffff0000, 0, 0, 0];
        assert!(adapt(&mut dark, 0x161616, 0xffffff, true));
        assert_eq!(dark, [0xffffffff, 0xffffffff, 0xffffffff, 0xffffffff, 0xffff0000, 0, 0, 0]);
        // white monochrome tray glyph + small blue dot on a light bar
        let mut light = [0xffffffff, 0xffffffff, 0xffffffff, 0xffffffff, 0xff0088ff, 0, 0, 0];
        assert!(adapt(&mut light, 0xffffff, 0x000000, true));
        assert_eq!(light, [0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xff0088ff, 0, 0, 0]);
        // dark tray glyph + coloured badge containing a white unread digit: glyph flips, badge & digit stay
        let mut with_digit = [
            0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xff000000,
            0xff000000, 0xff000000, 0xff0088ff, 0xff0088ff, 0xffffffff,
            0, 0, 0, 0, 0, 0,
        ];
        assert!(adapt(&mut with_digit, 0x161616, 0xffffff, true));
        assert_eq!(with_digit[0], 0xffffffff);
        assert_eq!(with_digit[7], 0xff0088ff);
        assert_eq!(with_digit[9], 0xffffffff);
    }
    #[test]
    fn tray_mostly_colored_logo_and_dark_saturated_badge_are_preserved() {
        // 50% coloured logo stays untouched even for tray icons
        let mut logo = [0xff000000, 0xff000000, 0xff0088ff, 0xff0088ff, 0, 0, 0, 0];
        let before = logo;
        assert!(!adapt(&mut logo, 0x161616, 0xffffff, true));
        assert_eq!(before, logo);
        // dark saturated badge pixel (r=48, g=0, b=0) is coloured and must not be recoloured to white
        let mut dark_badge = [0xff000000, 0xff000000, 0xff000000, 0xff000000, 0xff300000, 0, 0, 0];
        assert!(adapt(&mut dark_badge, 0x161616, 0xffffff, true));
        assert_eq!(dark_badge[4], 0xff300000);
    }
}
