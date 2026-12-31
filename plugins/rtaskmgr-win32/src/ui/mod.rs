//! Тема, шрифты и примитивы рисования (GDI) в стиле диспетчера задач Windows 11.
use winapi::shared::windef::{HFONT, HGDIOBJ, RECT};
use winapi::um::wingdi::*;

mod canvas;
mod smooth;
pub use smooth::GdiPlus;
pub use winrust_common::ui::tokens as tok;
mod contrast;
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

// ── Пиксельно измеренные токены тёмной темы Windows 11 24H2 (win11-tm-design-spec.md) ──
/// Фон страницы/таблицы/области графика (реальный `#191919`; общая палитра даёт `#202020`).
pub(crate) const WIN11_PAGE: Rgb = Rgb(0x19, 0x19, 0x19);
/// Фон строки заголовка и узкой/широкой навигационной панели (`#202020`).
pub(crate) const WIN11_NAV: Rgb = Rgb(0x20, 0x20, 0x20);
/// Вторичный текст (подписи, оси, метки) — `#CDCDCD`.
pub(crate) const WIN11_DIM: Rgb = Rgb(0xCD, 0xCD, 0xCD);
/// Нижний/нулевой цвет тепловой карты метрик.
pub(crate) const WIN11_HEAT0: Rgb = Rgb(0x11, 0x24, 0x3E);
/// Верхний (максимальный) цвет тепловой карты.
pub(crate) const WIN11_HEAT1: Rgb = Rgb(0x08, 0x33, 0x6E);
/// Поле ввода (поиск, поля форм) — `#2D2D2D`.
pub(crate) const WIN11_FIELD: Rgb = Rgb(0x2D, 0x2D, 0x2D);
/// Разделитель шапки/командной строки/сетки графика — `#2C2C2C`.
pub(crate) const WIN11_LINE: Rgb = Rgb(0x2C, 0x2C, 0x2C);
/// Линии шапки таблицы и вертикали метрик — `#2D2D2D`.
pub(crate) const WIN11_RULE: Rgb = Rgb(0x2D, 0x2D, 0x2D);
/// Сетка страницы «Подробности» — `#3B3B3B`.
pub(crate) const WIN11_GRID: Rgb = Rgb(0x3B, 0x3B, 0x3B);
/// Недоступная команда («Завершить задачу» без выбора) — `#6D6D6D`.
pub(crate) const WIN11_DISABLED: Rgb = Rgb(0x6D, 0x6D, 0x6D);
/// Фон мини-графика в списке ресурсов — `#292929`.
pub(crate) const WIN11_THUMB_BG: Rgb = Rgb(0x29, 0x29, 0x29);
/// Жёлоб полосы прокрутки таблицы — `#171717`.
pub(crate) const WIN11_GUTTER: Rgb = Rgb(0x17, 0x17, 0x17);
/// Бегунок полосы прокрутки в покое — `#959595`.
pub(crate) const WIN11_SCROLL_THUMB: Rgb = Rgb(0x95, 0x95, 0x95);
/// Подставка поиска — `#CFCFCF`.
pub(crate) const WIN11_PLACEHOLDER: Rgb = Rgb(0xCF, 0xCF, 0xCF);
/// Подпись невыбранного пункта навигации — белая, как и выбранного (замер по эталону 24H2: ядро глифов 255).
pub(crate) const WIN11_NAV_INK: Rgb = Rgb(0xFF, 0xFF, 0xFF);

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
    pub disabled: Rgb, // недоступная команда
    pub border: Rgb,
    pub sel: Rgb,      // выбранная строка
    pub hover: Rgb,
    pub accent: Rgb,
    pub heat0: Rgb, // «тепловая» подсветка ячеек: от малого значения
    pub heat1: Rgb, // … до большого
    pub warn: Rgb,
    pub bad: Rgb,
}

/// Whether the WinRust Windows 98 style overrides the light / dark choice, which then does nothing (#2771).
pub fn theme_fixed() -> bool {
    winrust_common::style::style() == winrust_common::style::Style::Win98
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
    use winrust_common::style::{ALL, PALS, Style};
    let style = if dark { Style::Win11Dark } else { Style::Win11Light };
    let p = &PALS[ALL.iter().position(|&s| s == style).unwrap()];
    let mut t = winrust_common::ui::theme_for(p, style, None, p.bg);
    t.square = winrust_common::style::style().square();
    resolve(t)
}

fn resolve(t: winrust_common::ui::Theme) -> Theme {
    use winrust_common::ui::{frame_color, mix};
    let rgb = Rgb::from_color;
    // Тёмная тема Windows 11 24H2: страница на несколько уровней темнее панели навигации (`#191919` vs `#202020`).
    let win11_dark = !t.light && !t.contrast;
    let page = if win11_dark { WIN11_PAGE.c() } else if t.themed { t.card } else { t.bg };
    let tint = |alpha| rgb(mix(page, t.fg, alpha));
    let heat = |alpha| if t.contrast { rgb(page) } else { rgb(mix(page, t.accent, alpha)) };
    let mut theme = Theme {
        dark: !t.light, contrast: t.contrast, square: t.square,
        bg: rgb(page), panel: rgb(t.group()), field: rgb(t.field()), banner: rgb(t.banner()),
        sidebar: if t.contrast || t.themed { rgb(t.bg) } else { tint(if t.light { 0.025 } else { 0.035 }) },
        divider: if t.contrast { rgb(t.fg) } else { tint(if t.light { 0.10 } else { 0.13 }) },
        track: rgb(t.track()), edge: rgb(frame_color(&t)), on_accent: rgb(t.on_accent),
        text: rgb(t.fg), dim: rgb(t.dim), disabled: rgb(t.dim), accent: rgb(t.accent),
        good: rgb(t.good), warn: rgb(t.warn), bad: rgb(t.bad),
        border: if t.contrast { rgb(t.fg) } else { tint(tok::surface::RULE) },
        sel: if t.contrast { rgb(t.accent) } else { tint(tok::surface::NAV_SELECTION) },
        hover: tint(tok::surface::ROW_HOVER),
        heat0: heat(0.06), heat1: heat(0.46),
    };
    if win11_dark {
        // Точные замеры с эталонного снимка: панель навигации `#202020`, вторичный текст `#CDCDCD`,
        // выбранная строка/карточка — белое ~6 % поверх `#191919` (= `#272727`), тепловая рампа `#11243E → #08336E`.
        theme.sidebar = WIN11_NAV;
        theme.dim = WIN11_DIM;
        theme.disabled = WIN11_DISABLED;
        theme.field = WIN11_FIELD;
        theme.divider = WIN11_LINE;
        theme.border = WIN11_RULE;
        theme.sel = WIN11_PAGE.lerp(Rgb(255, 255, 255), 0.06);
        theme.hover = WIN11_PAGE.lerp(Rgb(255, 255, 255), 0.045);
        theme.heat0 = WIN11_HEAT0;
        theme.heat1 = WIN11_HEAT1;
    } else if !theme.contrast && !theme.dark {
        // Светлая тема: светло-синяя тепловая рампа.
        theme.heat0 = Rgb(0xE9, 0xF2, 0xFC);
        theme.heat1 = Rgb(0x8F, 0xC2, 0xEE);
    }
    theme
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
    /// Крупные агрегаты в шапке таблицы (15 Bold).
    Agg,
    /// Имя ресурса в карточке списка производительности и ёмкость устройства (15 Semibold).
    Tile,
    /// Подписи под графиком («60 seconds», «0») — 11 Regular.
    Axis,
    /// Заголовки групп строк («Apps», «Background processes») — 14 Semibold.
    Group,
}

pub struct Fonts {
    pub face: &'static str,
    f: [HFONT; 15],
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
        // Размеры по пиксельному спецификатору Windows 11 24H2 (win11-tm-design-spec.md §10–11):
        // 14 тело/заголовок страницы, 12 подписи, 20 значения, 28 hero, 15 агрегаты, 12 заголовок окна.
        let sized = |px: f32, weight| mk(face, (px as f64 * s).round() as i32, weight);
        // Крупные кегли (28 px) используют оптическое семейство Display того же вариативного шрифта.
        let display = |px: f32, weight| {
            let df = winrust_common::dwrite::optical_face(face, px as i32);
            mk(df, (px as f64 * s).round() as i32, weight)
        };
        let glyph = |size: gl::Size| mk(icon_face(), (size.px() as f64 * s).round() as i32, ty::REGULAR);
        Fonts {
            face,
            f: [
                sized(14.0, ty::REGULAR),          // Ui: тело списков и навигации
                sized(12.0, ty::REGULAR),          // Small: подписи, заголовки колонок, оси, метки
                sized(14.0, ty::SEMIBOLD),         // Semibold: заголовки разделов
                sized(14.0, ty::SEMIBOLD),         // Title: заголовок страницы (14 Semibold)
                sized(20.0, ty::REGULAR),          // Big: крупные значения статистики (20 Regular, как на эталоне 24H2)
                display(28.0, ty::REGULAR),        // Section: hero-заголовок ресурса (Display 28 Regular)
                glyph(gl::NAV), glyph(gl::CHECK), glyph(gl::CAPTION),
                sized(14.0, ty::REGULAR),          // Compact: ячейки таблиц (14 Regular, как Processes)
                sized(12.0, ty::REGULAR),          // AppTitle: заголовок окна в капшене (12 Regular, эталон 64..137 = 74 px)
                sized(15.0, 700),                  // Agg: агрегаты в шапке таблицы (15 Bold)
                sized(16.0, ty::REGULAR),          // Tile: имена ресурсов и ёмкость устройства (16 Regular, как на эталоне 24H2)
                sized(11.0, ty::REGULAR),          // Axis: подписи под графиком (11 Regular)
                sized(14.0, ty::SEMIBOLD),         // Group: заголовки групп строк (14 Semibold)
            ],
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

/// Цвет «тепловой» подсветки ячейки по доле от шкалы. Кривая круче корня (степень 0.33): в Windows 11
/// даже небольшая, но заметная нагрузка (≈3–4 % ЦП, сотни МБ памяти) уже подходит к верхнему синему `#08336E`.
pub fn heat(th: &Theme, value: f64, scale: f64) -> Rgb {
    let t = if scale > 0.0 { (value / scale).clamp(0.0, 1.0) } else { 0.0 };
    th.heat0.lerp(th.heat1, t.powf(0.33) as f32)
}

/// Человекочитаемые единицы.
pub fn fmt_mem(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1000.0 { trf!("rtaskmgr.mb_2", group_thousands(mb as u64)) } else if mb >= 100.0 { tf!("{:.0} МБ", "{:.0} MB", ar: "{:.0} MB", ja: "{:.0} MB", pt: "{:.0} MB", zh: "{:.0} MB", es: "{:.0} MB", fr: "{ :.0} Mo", tw: "{:.0} MB", uk: "{:.0} МБ", de: "{:.0} MB", pl: "{:.0} MB", mb) } else { tf!("{:.1} МБ", "{:.1} MB", ar: "{:.1} MB", ja: "{:.1} MB", pt: "{:.1} MB", zh: "{:.1} MB", es: "{:.1} MB", fr: "{ :.1} Mo", tw: "{:.1} MB", uk: "{:.1} МБ", de: "{:.1} MB", pl: "{:.1} MB", mb) }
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
}
