use super::{MENU, fill, label, strip, tab_cross, ui_font};
use crate::{draw, gui::*};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{HiDpi::GetDpiForWindow, Shell::DefSubclassProc},
};
use winrust_common::{
    controls::{ButtonStyle, ControlState, PushButtonVisual, layout_push_button, resolve_push_button},
    dwrite,
    materials::{ElevationBorderParams, PaintBackend},
    style::{
        self, ResolvedTheme, TextRenderPolicy, TypographyRole, font_family_installed, pal,
        pick_installed_family,
    },
    ui_metrics::{PhysPoint, ScaledMetrics, WindowThemeState},
};

/// Resolved font family, size, weight, and DirectWrite policy for a `TypographyRole`.
#[derive(Clone, PartialEq, Debug)]
pub struct RoleFontSpec {
    pub family: String,
    pub size_dip: f32,
    pub weight: u16,
    pub render_policy: TextRenderPolicy,
}

/// Pure typography resolution from `ResolvedTheme::type_scale` with pluggable family probe.
pub fn role_font_spec_with(
    r: &ResolvedTheme,
    role: TypographyRole,
    surface_has_alpha: bool,
    is_installed: impl Fn(&str) -> bool,
) -> RoleFontSpec {
    let st = r.type_scale.style_for(role, surface_has_alpha);
    RoleFontSpec {
        family: pick_installed_family(&st, is_installed).to_string(),
        size_dip: st.size_dip,
        weight: st.weight,
        render_policy: st.render_policy,
    }
}

/// Resolves `role` from the active `ResolvedTheme::type_scale`.
pub fn role_font_spec(role: TypographyRole) -> RoleFontSpec {
    role_font_spec_with(&style::resolved(), role, false, font_family_installed)
}

/// Creates a hand-painted `draw::Font` driven by `ResolvedTheme::type_scale`.
pub fn draw_font(role: TypographyRole, pt_override: Option<i32>, weight_override: Option<i32>) -> draw::Font {
    let spec = role_font_spec(role);
    let pt = pt_override.unwrap_or_else(|| (spec.size_dip * 0.75).round().max(8.0) as i32);
    draw::Font::new(&spec.family, pt, weight_override.unwrap_or(spec.weight as i32))
}

/// Creates a Win32 `HFONT` for child controls driven by `ResolvedTheme::type_scale`.
pub fn hfont_for(role: TypographyRole, pt_override: Option<i32>) -> HFONT {
    let spec = role_font_spec(role);
    let pt = pt_override.unwrap_or_else(|| (spec.size_dip * 0.75).round().max(8.0) as i32);
    font(&spec.family, pt)
}

/// Resolves push-button visual tokens (`ControlVisual`, `CornerRadiusClass::Control`, bevel/gloss/elevation).
pub fn resolve_button_visual(
    r: &ResolvedTheme,
    rc: RECT,
    dpi: u32,
    state: ControlState,
    accent: bool,
) -> PushButtonVisual {
    let m = ScaledMetrics::compute(&r.geometry, WindowThemeState::new(true, false, dpi.max(96)));
    let lo = layout_push_button(
        PhysPoint { x: rc.left, y: rc.top },
        ((rc.right - rc.left).max(1), (rc.bottom - rc.top).max(1)),
        &r.geometry,
        &m,
    );
    resolve_push_button(&lo, state, &r.extended_palette, &m, &r.motion, r.window_chrome, PaintBackend::Tier1GdiOpaque, false, accent)
}

fn paint_elevation_border(dc: HDC, rc: &RECT, elev: ElevationBorderParams) {
    let (top, bot) = (elev.top_stroke.to_colorref().raw(), elev.bottom_stroke.to_colorref().raw());
    let band = elev.transition_px.max(1) as i32;
    fill(dc, &RECT { bottom: rc.top + 1, ..*rc }, top);
    fill(dc, &RECT { top: (rc.bottom - band).max(rc.top), ..*rc }, bot);
}

pub(super) fn draw_menu(d: &DRAWITEMSTRUCT) {
    let p = pal();
    let (text, gutter) = MENU.with_borrow(|m| m.get(d.itemData).cloned()).unwrap_or_default();
    let hot = d.itemState & (ODS_SELECTED | ODS_HOTLIGHT) != 0;
    let checked = d.itemState & ODS_CHECKED != 0;
    fill(d.hDC, &d.rcItem, if hot { p.hover } else { p.bg });
    if text.is_empty() {
        let mid = (d.rcItem.top + d.rcItem.bottom) / 2;
        return fill(d.hDC, &RECT { top: mid, bottom: mid + 1, ..d.rcItem }, p.line);
    }
    let (name, key) = text.split_once('\t').unwrap_or((&text, ""));
    let pad = if gutter { px(22) } else { px(8) };
    let r = RECT { left: d.rcItem.left + pad, right: d.rcItem.right - px(8), ..d.rcItem };
    unsafe { SelectObject(d.hDC, ui_font()) };
    if checked {
        label(d.hDC, "✓", RECT { left: d.rcItem.left + px(6), right: d.rcItem.left + px(20), ..d.rcItem }, p.text, DT_CENTER);
    }
    label(d.hDC, name, r, p.text, DT_LEFT);
    label(d.hDC, key, r, p.dim, DT_RIGHT);
}

pub(super) fn measure_menu(h: HWND, m: &mut MEASUREITEMSTRUCT) {
    let (text, gutter) = MENU.with_borrow(|v| v.get(m.itemData).cloned()).unwrap_or_default();
    let expanded = text.replace('\t', "    ");
    let (cx, cy) = unsafe {
        let dc = GetDC(h);
        let old = SelectObject(dc, ui_font());
        let sz = winrust_common::dwrite::measure_text(dc, &expanded, 0, DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, old);
        ReleaseDC(h, dc);
        sz
    };
    m.itemWidth = (cx + if gutter { px(30) } else { px(16) }) as u32;
    m.itemHeight = if text.is_empty() { px(9) } else { cy + px(8) } as u32;
}

/// Push buttons are drawn whole; other custom-draw notifications are left to the control.
pub(super) fn draw_button(c: &NMCUSTOMDRAW) -> Option<LRESULT> {
    let mut name = [0u16; 16];
    unsafe { GetClassNameW(c.hdr.hwndFrom, name.as_mut_ptr(), 16) };
    if !from_w(&name).eq_ignore_ascii_case("button") || c.dwDrawStage != CDDS_PREPAINT {
        return None;
    }
    let res = style::resolved();
    let p = pal();
    let h = c.hdr.hwndFrom;
    let dpi = unsafe { GetDpiForWindow(h) }.max(96);
    let kind = unsafe { GetPropW(h, w("wr-kind").as_ptr()) } as usize;
    let pressed = c.uItemState & CDIS_SELECTED != 0;
    let disabled = c.uItemState & CDIS_DISABLED != 0;
    let focused = c.uItemState & CDIS_FOCUS != 0;
    let hot = c.uItemState & CDIS_HOT != 0;
    let level = crate::anim::hover(h, hot);
    let active = !unsafe { GetPropW(h, w("wr-active").as_ptr()) }.is_null();
    let state = if disabled { ControlState::Disabled } else if pressed { ControlState::Pressed } else if hot { ControlState::Hover } else if focused { ControlState::Focused } else { ControlState::Rest };
    let vis = resolve_button_visual(&res, c.rc, dpi, state, kind == KIND_ACCENT);
    let radius = vis.visual.radius_px * 2;
    let mix = crate::anim::mix;
    let caption = text(h);
    let body_spec = role_font_spec_with(&res, TypographyRole::Body, false, font_family_installed);
    let _pol = dwrite::render_policy_scope(Some(body_spec.render_policy));
    unsafe { SelectObject(c.hdc, send(h, WM_GETFONT, 0, 0) as HFONT) };
    match kind {
        KIND_TAB => {
            let s = strip();
            fill(c.hdc, &c.rc, s);
            // the active tab runs on into the window below it
            if active {
                draw::round(c.hdc, &RECT { bottom: c.rc.bottom + radius, ..c.rc }, radius, p.bg, None);
            } else if level > 0.0 {
                draw::round(c.hdc, &RECT { bottom: c.rc.bottom - px(4), ..c.rc }, radius, mix(s, p.bg, level * 0.8), None);
            }
            let ink = if active { p.text } else { mix(p.dim, p.text, level) };
            let cross = tab_cross(c.rc.right - c.rc.left, active);
            label(c.hdc, &caption, RECT { left: c.rc.left + px(12), right: c.rc.right - px(if cross { 30 } else { 4 }), ..c.rc }, ink, DT_LEFT | DT_NOPREFIX | DT_END_ELLIPSIS);
            if cross && (active || level > 0.0) {
                draw::glyph(c.hdc, "\u{E8BB}", RECT { left: c.rc.right - px(30), right: c.rc.right - px(8), ..c.rc }, p.dim, 7);
            }
        }
        KIND_FLAT | KIND_FLAT_STRIP => {
            let base = if kind == KIND_FLAT_STRIP { strip() } else { res.extended_palette.window_client.to_colorref().raw() };
            fill(c.hdc, &c.rc, base);
            let t = if pressed { 1.0 } else { level };
            if t > 0.0 {
                draw::round(c.hdc, &c.rc, radius, mix(base, vis.visual.bg.to_colorref().raw(), t), None);
            }
            let ink = if disabled { res.extended_palette.text_disabled.to_colorref().raw() } else { vis.visual.fg.to_colorref().raw() };
            label(c.hdc, &caption, c.rc, ink, DT_CENTER | DT_NOPREFIX);
        }
        KIND_ACCENT => {
            fill(c.hdc, &c.rc, res.extended_palette.window_client.to_colorref().raw());
            draw::round(c.hdc, &c.rc, radius, vis.visual.bg.to_colorref().raw(), Some(vis.visual.border.to_colorref().raw()));
            if let Some(elev) = vis.visual.elevation_border {
                paint_elevation_border(c.hdc, &c.rc, elev);
            }
            label(c.hdc, &caption, c.rc, vis.visual.fg.to_colorref().raw(), DT_CENTER | DT_NOPREFIX);
        }
        _ => {
            let surf = res.extended_palette.window_client.to_colorref().raw();
            let back = vis.visual.bg.to_colorref().raw();
            let border = vis.visual.border.to_colorref().raw();
            fill(c.hdc, &c.rc, surf);
            draw::round(c.hdc, &c.rc, radius, back, Some(border));
            if let (Some(lt), Some(dk)) = (vis.bevel_light, vis.bevel_dark) {
                let (lc, dc_c) = (lt.to_colorref().raw(), dk.to_colorref().raw());
                fill(c.hdc, &RECT { bottom: c.rc.top + 1, ..c.rc }, lc);
                fill(c.hdc, &RECT { right: c.rc.left + 1, ..c.rc }, lc);
                fill(c.hdc, &RECT { top: c.rc.bottom - 1, ..c.rc }, dc_c);
                fill(c.hdc, &RECT { left: c.rc.right - 1, ..c.rc }, dc_c);
            } else if vis.style == ButtonStyle::Gloss7 {
                if let Some(gb) = vis.gloss_top_band {
                    fill(c.hdc, &RECT { left: gb.left, top: gb.top, right: gb.right, bottom: gb.bottom }, mix(back, 0xFF_FFFF, 0.25));
                }
            } else if let Some(elev) = vis.visual.elevation_border {
                paint_elevation_border(c.hdc, &c.rc, elev);
            }
            label(c.hdc, &caption, c.rc, vis.visual.fg.to_colorref().raw(), DT_CENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
            if active {
                fill(c.hdc, &RECT { left: c.rc.left + px(8), right: c.rc.right - px(8), top: c.rc.bottom - px(3), bottom: c.rc.bottom - px(1) }, res.extended_palette.accent_ramp.base.to_colorref().raw());
            }
        }
    }
    Some(CDRF_SKIPDEFAULT as LRESULT)
}

/// Windows draws a light line under a menu bar, also in a dark window: this takes it away.
pub(super) fn cover_menu_line(h: HWND) {
    unsafe {
        if GetMenu(h).is_null() || style::resolved().light {
            return;
        }
        let (mut r, mut at): (RECT, POINT) = (std::mem::zeroed(), std::mem::zeroed());
        GetWindowRect(h, &mut r);
        ClientToScreen(h, &mut at);
        let (x, y) = (at.x - r.left, at.y - r.top);
        let dc = GetWindowDC(h);
        fill(dc, &RECT { left: x, right: x + client(h).0, top: y - 1, bottom: y }, pal().bg);
        ReleaseDC(h, dc);
    }
}

/// DarkMode_Explorer has no edge for an edit box or a list box and Windows draws a thick white one: this puts the grey line of the other boxes there.
pub(super) unsafe extern "system" fn edge_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let done = unsafe { DefSubclassProc(h, msg, wp, lp) };
    if msg == WM_NCPAINT && !style::resolved().light && unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32 & WS_EX_CLIENTEDGE != 0 {
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            OffsetRect(&mut r, -r.left, -r.top);
            let dc = GetWindowDC(h);
            for colour in [0x9B9B9B, pal().bg] {
                let b = CreateSolidBrush(colour);
                FrameRect(dc, &r, b);
                DeleteObject(b);
                InflateRect(&mut r, -1, -1);
            }
            ReleaseDC(h, dc);
        }
    }
    done
}

/// On the list view: its header reports custom draw to the list, not to the main window.
pub(super) unsafe extern "system" fn header_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_NOTIFY && unsafe { (*(lp as *const NMHDR)).code } == NM_CUSTOMDRAW {
        let c = unsafe { &*(lp as *const NMCUSTOMDRAW) };
        match c.dwDrawStage {
            CDDS_PREPAINT => {
                return (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as LRESULT;
            }
            // the header paints its own background right of the last column: cover it afterwards
            CDDS_POSTPAINT => {
                let mut r = c.rc;
                unsafe { GetClientRect(c.hdr.hwndFrom, &mut r) };
                for i in 0..send(c.hdr.hwndFrom, HDM_GETITEMCOUNT, 0, 0) {
                    let mut item: RECT = unsafe { std::mem::zeroed() };
                    send(c.hdr.hwndFrom, HDM_GETITEMRECT, i as usize, &mut item as *mut _ as isize);
                    r.left = r.left.max(item.right);
                }
                if r.left < r.right {
                    fill(c.hdc, &r, pal().bg);
                }
            }
            CDDS_ITEMPREPAINT => {
                let p = pal();
                let mut b = [0u16; 128];
                let mut it: HDITEMW = unsafe { std::mem::zeroed() };
                it.mask = HDI_TEXT | HDI_FORMAT;
                it.pszText = b.as_mut_ptr();
                it.cchTextMax = 128;
                send(c.hdr.hwndFrom, HDM_GETITEMW, c.dwItemSpec, &mut it as *mut _ as isize);
                fill(c.hdc, &c.rc, p.bg);
                fill(c.hdc, &RECT { left: c.rc.right - 1, ..c.rc }, p.line);
                fill(c.hdc, &RECT { top: c.rc.bottom - 1, ..c.rc }, p.line);
                let arrow = if it.fmt & HDF_SORTUP != 0 { "  ↑" } else if it.fmt & HDF_SORTDOWN != 0 { "  ↓" } else { "" };
                label(c.hdc, &(from_w(&b) + arrow), RECT { left: c.rc.left + px(6), ..c.rc }, p.dim, DT_LEFT | DT_END_ELLIPSIS);
                return CDRF_SKIPDEFAULT as LRESULT;
            }
            _ => {}
        }
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::style::{Style, UserOverrides, resolve};

    #[test]
    fn wintools_type_scale_resolves_roles_and_policies_per_era() {
        let empty = UserOverrides::default();
        let xp = resolve(Style::WinXpClassic, &empty, &empty, true);
        let xp_title = role_font_spec_with(&xp, TypographyRole::Title, false, |_| true);
        let xp_body = role_font_spec_with(&xp, TypographyRole::Body, false, |_| true);
        let xp_mono = role_font_spec_with(&xp, TypographyRole::Mono, false, |_| true);
        assert_eq!(xp_title.family, "Trebuchet MS");
        assert_eq!(xp_body.family, "Tahoma");
        assert_eq!(xp_mono.family, "Consolas");
        assert_eq!(xp_body.render_policy, TextRenderPolicy::GdiClassic);

        let w11 = resolve(Style::Win11Classic, &empty, &empty, true);
        let w11_cap = role_font_spec_with(&w11, TypographyRole::Caption, true, |_| true);
        assert_eq!(w11_cap.family, "Segoe UI Variable");
        assert_eq!(w11_cap.render_policy, TextRenderPolicy::DirectWriteGrayscale);
    }

    #[test]
    fn wintools_button_visual_resolves_era_chrome_and_extended_palette() {
        let empty = UserOverrides::default();
        let rc = RECT { left: 0, top: 0, right: 96, bottom: 32 };

        let xp = resolve(Style::WinXpClassic, &empty, &empty, true);
        let xp_btn = resolve_button_visual(&xp, rc, 96, ControlState::Rest, false);
        assert_eq!(xp_btn.style, ButtonStyle::Gloss7);
        assert!(xp_btn.gloss_top_band.is_some());

        let w7 = resolve(Style::Win7Classic, &empty, &empty, true);
        let w7_btn = resolve_button_visual(&w7, rc, 96, ControlState::Hover, false);
        assert_eq!(w7_btn.style, ButtonStyle::Gloss7);
        assert!(w7_btn.gloss_top_band.is_some());
        assert_eq!(w7_btn.visual.radius_px, 3);
        assert_eq!(w7_btn.visual.bg, w7.extended_palette.control_hover);

        let w10 = resolve(Style::Win10Classic, &empty, &empty, true);
        let w10_btn = resolve_button_visual(&w10, rc, 96, ControlState::Pressed, false);
        assert_eq!(w10_btn.visual.radius_px, 0);
        assert_eq!(w10_btn.visual.bg, w10.extended_palette.control_pressed);

        let w11 = resolve(Style::Win11Classic, &empty, &empty, true);
        let w11_btn = resolve_button_visual(&w11, rc, 96, ControlState::Rest, false);
        assert_eq!(w11_btn.style, ButtonStyle::FlatFluent);
        assert_eq!(w11_btn.visual.radius_px, 4);
        assert_eq!(w11_btn.visual.elevation_border.map(|e| e.transition_px), Some(3));
        let w11_dis = resolve_button_visual(&w11, rc, 96, ControlState::Disabled, false);
        assert_eq!(w11_dis.visual.bg, w11.extended_palette.control_disabled);
        assert_eq!(w11_dis.visual.border, w11.extended_palette.stroke_secondary);
    }
}

