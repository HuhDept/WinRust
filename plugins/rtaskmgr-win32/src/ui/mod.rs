//! Тема, шрифты и примитивы рисования (GDI) в стиле диспетчера задач Windows 11.
use winapi::shared::windef::{HFONT, HGDIOBJ, RECT};
use winapi::um::wingdi::*;

mod canvas;
mod smooth;
pub use smooth::GdiPlus;
pub use winrust_common::ui::tokens as tok;
mod contrast;
mod run;
pub use canvas::G;

/// Pane edges and chart gaps always occupy one physical pixel.
pub const DIVIDER_PX: i32 = 1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn from_color(c: u32) -> Self { Self(c as u8, (c >> 8) as u8, (c >> 16) as u8) }

    pub fn c(self) -> u32 {
        self.0 as u32 | (self.1 as u32) << 8 | (self.2 as u32) << 16
    }
    pub fn lerp(self, o: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgb(m(self.0, o.0), m(self.1, o.1), m(self.2, o.2))
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: Rgb,       // фон страницы и таблицы
    pub panel: Rgb,
    pub sidebar: Rgb,
    pub divider: Rgb,
    pub field: Rgb,
    pub banner: Rgb,
    pub track: Rgb,
    pub on_accent: Rgb,
    pub good: Rgb,
    pub edge: Rgb,
    pub square: bool,
    pub contrast: bool,
    pub text: Rgb,
    pub dim: Rgb,      // приглушённый текст
    pub border: Rgb,
    pub sel: Rgb,      // выбранная строка
    pub hover: Rgb,
    pub accent: Rgb,
    pub heat0: Rgb, // «тепловая» подсветка ячеек: от малого значения
    pub heat1: Rgb, // … до большого
    pub warn: Rgb,
    pub bad: Rgb,
}

/// Pure check for whether `resolved` locks the window to the Win98 palette.
pub fn theme_fixed_for(resolved: &winrust_common::style::ResolvedTheme) -> bool {
    resolved.window_chrome == winrust_common::style::ChromeKind::Win98Bevel
        && !resolved.allow_app_light_dark_toggle
}

/// Whether the WinRust Windows 98 style overrides the light / dark choice, which then does nothing (#2771).
pub fn theme_fixed() -> bool {
    theme_fixed_for(&winrust_common::style::resolved())
}

/// Shown in place of the light / dark choice while `theme_fixed`.
pub fn theme_fixed_note() -> &'static str {
    winrust_common::tr!("rtaskmgr.the_windows_98_style_sets_the_colors")
}

/// Use the active Settings palette when it matches the requested brightness.
/// A manual or system light/dark override still uses the shared theme resolver.
pub fn current_theme(dark: bool) -> Theme {
    let t = winrust_common::ui::theme();
    if t.contrast || theme_fixed() || t.light != dark { resolve(t) } else { theme(dark) }
}

pub fn theme(dark: bool) -> Theme {
    use winrust_common::style::{ALL, PALS};
    let want = if dark { "win11-dark" } else { "win11-light" };
    let idx = ALL.iter().position(|s| s.name() == want).unwrap();
    let style = ALL[idx];
    let p = &PALS[idx];
    let mut t = winrust_common::ui::theme_for(p, style, None, p.bg);
    t.square = winrust_common::style::resolved().corners == winrust_common::style::CornerMode::Square;
    resolve(t)
}

fn resolve(t: winrust_common::ui::Theme) -> Theme {
    use winrust_common::ui::{frame_color, mix};
    let rgb = Rgb::from_color;
    let page = if t.themed { t.card } else { t.bg };
    let tint = |alpha| rgb(mix(page, t.fg, alpha));
    let heat = |alpha| if t.contrast { rgb(page) } else { rgb(mix(page, t.accent, alpha)) };
    Theme {
        dark: !t.light, contrast: t.contrast, square: t.square,
        bg: rgb(page), panel: rgb(t.group()), field: rgb(t.field()), banner: rgb(t.banner()),
        sidebar: if t.contrast || t.themed { rgb(t.bg) } else { tint(if t.light { 0.025 } else { 0.035 }) },
        divider: if t.contrast { rgb(t.fg) } else { tint(if t.light { 0.10 } else { 0.13 }) },
        track: rgb(t.track()), edge: rgb(frame_color(&t)), on_accent: rgb(t.on_accent),
        text: rgb(t.fg), dim: rgb(t.dim), accent: rgb(t.accent),
        good: rgb(t.good), warn: rgb(t.warn), bad: rgb(t.bad),
        border: if t.contrast { rgb(t.fg) } else { tint(tok::surface::RULE) },
        sel: if t.contrast { rgb(t.accent) } else { tint(tok::surface::NAV_SELECTION) },
        hover: tint(tok::surface::ROW_HOVER),
        heat0: heat(0.06), heat1: heat(0.46),
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct R {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl R {
    pub fn new(l: i32, t: i32, r: i32, b: i32) -> R {
        R { l, t, r, b }
    }
    pub fn w(&self) -> i32 {
        self.r - self.l
    }
    pub fn h(&self) -> i32 {
        self.b - self.t
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }
    pub fn inset(&self, d: i32) -> R {
        R::new(self.l + d, self.t + d, self.r - d, self.b - d)
    }
    pub fn rc(&self) -> RECT {
        RECT { left: self.l, top: self.t, right: self.r, bottom: self.b }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Font {
    Ui,       // основной текст
    Small,    // мелкий
    Semibold, // заголовки колонок/разделов
    Title,    // заголовок страницы
    Big,      // крупные числа
    Section,     // заголовок ресурса на странице «Производительность»
    Icons,    // значки (Segoe Fluent Icons)
    IconsSm,
    CaptionIcon,
    Compact,
    AppTitle,
}

pub struct Fonts {
    pub face: &'static str,
    f: [HFONT; 11],
    runs: [std::cell::RefCell<run::Runs>; 11],
}

fn mk(face: &str, px: i32, weight: i32) -> HFONT {
    let w: Vec<u16> = face.encode_utf16().chain(Some(0)).collect();
    unsafe { CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, w.as_ptr()) }
}

/// Есть ли в системе шрифт значков Windows 11.
fn icon_face() -> &'static str {
    // Segoe Fluent Icons есть в Windows 11; в Windows 10 — Segoe MDL2 Assets (те же коды символов)
    winrust_common::style::icon_face()
}

impl Fonts {
    pub fn new(s: f64) -> Fonts {
        use tok::{type_scale as ty, glyph_size as gl};
        let face = winrust_common::style::ui_face();
        let text = |size: ty::Size, weight| mk(face, (size.px() as f64 * s).round() as i32, weight);
        let glyph = |size: gl::Size| mk(icon_face(), (size.px() as f64 * s).round() as i32, ty::REGULAR);
        Fonts {
            face,
            f: [
                text(ty::BODY, ty::REGULAR),
                text(ty::HELPER, ty::REGULAR),
                text(ty::COMPACT, ty::SEMIBOLD),
                text(ty::PAGE, ty::SEMIBOLD),
                text(ty::SECTION, ty::REGULAR),
                text(ty::SECTION, ty::SEMIBOLD),
                glyph(gl::NAV), glyph(gl::CHECK), glyph(gl::CAPTION),
                text(ty::COMPACT, ty::REGULAR),
                text(ty::APP_TITLE, ty::SEMIBOLD),
            ],
            runs: Default::default(),
        }
    }
    pub fn get(&self, f: Font) -> HFONT {
        self.f[f as usize]
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for f in self.f {
            unsafe { DeleteObject(f as HGDIOBJ) };
        }
    }
}

/// Цвет «тепловой» подсветки ячейки по доле от шкалы (корень — чтобы малые значения были заметны).
pub fn heat(th: &Theme, value: f64, scale: f64) -> Rgb {
    th.heat0.lerp(th.heat1, ((value / scale).max(0.0).sqrt()) as f32)
}

/// Человекочитаемые единицы.
pub fn fmt_mem(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1000.0 { trf!("rtaskmgr.mb_2", group_thousands(mb as u64)) } else if mb >= 100.0 { trf!("rtaskmgr.0_mb", mb) } else { trf!("rtaskmgr.1_mb", mb) }
}

pub fn group_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}




pub fn fmt_uptime(secs: u64) -> String {
    format!("{}:{:02}:{:02}:{:02}", secs / 86400, secs / 3600 % 24, secs / 60 % 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use std::ptr::null_mut;
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(group_thousands(3572), "3,572");
        assert_eq!(group_thousands(12), "12");
        assert_eq!(fmt_mem(3_746_000_000), "3,572 МБ");
        assert_eq!(fmt_uptime(2 * 86400 + 18 * 3600 + 27 * 60 + 54), "2:18:27:54");
    }

    #[test]
    fn heat_is_monotonic_and_clamped() {
        let t = theme(true);
        assert_eq!(heat(&t, 0.0, 50.0), t.heat0);
        assert_eq!(heat(&t, 500.0, 50.0), t.heat1);
        let (a, b) = (heat(&t, 5.0, 50.0), heat(&t, 25.0, 50.0));
        assert!(b.2 > a.2);
    }

    #[test]
    fn lerp_endpoints() {
        assert_eq!(Rgb(0, 0, 0).lerp(Rgb(100, 200, 50), 0.0), Rgb(0, 0, 0));
        assert_eq!(Rgb(0, 0, 0).lerp(Rgb(100, 200, 50), 1.0), Rgb(100, 200, 50));
    }

    #[test]
    fn with_clip_intersects_and_restores_outer_clip() {
        let fonts = Fonts::new(1.0);
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let bmp = CreateBitmap(200, 200, 1, 32, null_mut());
            let old = SelectObject(dc, bmp as HGDIOBJ);
            let g = G { dc, seen: null_mut(), s: 1.0, th: theme(true), gdiplus: &GdiPlus::start(), fonts: &fonts };
            let clip_box = || {
                let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                GetClipBox(dc, &mut rc);
                (rc.left, rc.top, rc.right, rc.bottom)
            };
            assert_eq!(clip_box(), (0, 0, 200, 200));
            g.with_clip(R::new(10, 20, 150, 160), || {
                assert_eq!(clip_box(), (10, 20, 150, 160));
                g.with_clip(R::new(0, 0, 100, 80), || {
                    assert_eq!(clip_box(), (10, 20, 100, 80));
                });
                assert_eq!(clip_box(), (10, 20, 150, 160));
            });
            assert_eq!(clip_box(), (0, 0, 200, 200));
            SelectObject(dc, old);
            DeleteObject(bmp as HGDIOBJ);
            DeleteDC(dc);
        }
    }

    #[test]
    fn theme_fixed_matches_win98_default_and_honors_overrides() {
        use winrust_common::style::{ALL, ChromeKind, Style, UserOverrides, resolve};
        let empty = UserOverrides::default();
        for s in ALL {
            let r = resolve(s, &empty, &empty, false);
            assert_eq!(theme_fixed_for(&r), s == Style::Win98, "preset {s:?}");
        }
        let unlocked = resolve(
            Style::Win98,
            &empty,
            &UserOverrides { allow_app_light_dark_toggle: Some(true), ..Default::default() },
            false,
        );
        assert!(!theme_fixed_for(&unlocked));
        let modern_chrome = resolve(
            Style::Win98,
            &empty,
            &UserOverrides { window_chrome: Some(ChromeKind::Modern), ..Default::default() },
            false,
        );
        assert!(!theme_fixed_for(&modern_chrome));
    }
}
