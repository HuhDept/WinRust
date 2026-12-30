use rust_glass::accessibility::Role;
use rust_glass::context::Cursor;
use rust_glass::prelude::*;
use winrust_common::style as st;

/// The accent colours of macOS, as `colors.txt` writes them.
pub(crate) const ACCENTS: [(&str, &str, u32); 8] = [
    ("Синий", "Blue", 0x0A84FF),
    ("Фиолетовый", "Purple", 0xBF5AF2),
    ("Розовый", "Pink", 0xFF375F),
    ("Красный", "Red", 0xFF453A),
    ("Оранжевый", "Orange", 0xFF9F0A),
    ("Жёлтый", "Yellow", 0xFFD60A),
    ("Зелёный", "Green", 0x30D158),
    ("Графитовый", "Graphite", 0x8E8E93),
];



pub(crate) fn hex(c: u32) -> Color {
    Color::hex(c)
}

fn colors_path() -> Option<std::path::PathBuf> {
    std::env::var_os("ProgramData").map(|p| std::path::PathBuf::from(p).join("WinRust").join("colors.txt"))
}

/// The accent now in colors.txt, if one is set.
fn stored() -> Option<u32> {
    let t = colors_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    t.split(['\n', ';'])
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == "accent")
        .and_then(|(_, v)| u32::from_str_radix(v.trim(), 16).ok())
}

/// The accent in use, 0xRRGGBB: blue when none is set.
pub(crate) fn read_accent() -> u32 {
    stored().filter(|&v| v <= 0xFF_FFFF).unwrap_or(ACCENTS[0].2)
}

/// An accent as a Win32 COLORREF (`None` for the default blue).
pub(crate) fn accent_colorref(c: u32) -> Option<u32> {
    (c != ACCENTS[0].2).then(|| st::rgb((c >> 16) as u8, (c >> 8) as u8, c as u8))
}

pub(crate) fn write_accent(c: u32) {
    let _ = st::try_set_custom_color(4, accent_colorref(c));
}

/// The accents as a row of round swatches and, for any other colour, a picker. `none`: the row begins with "no colour".
pub(crate) fn swatches(ui: &mut Ui, now: &mut u32, none: bool) {
    let clear = none.then(|| (t!("Без цвета", "No colour", ar: "بلا لون", ja: "色なし", pt: "Sem cor", zh: "无颜色", cs: "Bez barvy", es: "Sin color", de: "Keine Farbe", fr: "Aucune couleur", tr: "Renksiz", tw: "無顏色", ko: "색 없음", uk: "Без кольору", pl: "Bez koloru"), st::NO_COLOR));
    let all = clear.into_iter().chain(ACCENTS.iter().map(|&(ru, en, c)| (winrust_common::tables::extra(en, t!(ru, en)), c)));
    let mut own = true;
    for (name, c) in all {
        let r = ui.allocate_response(vec2(30.0, 30.0), Sense::Click);
        ui.ctx.focusable(r.id);
        if r.hovered || r.held {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if r.clicked() {
            *now = c;
        }
        let selected = c == *now;
        own &= !selected;
        if let Some(n) = ui.access(r.id, Role::RadioButton, r.rect) {
            n.label(name).selected(selected);
        }
        let inset = if r.held { 4.5 } else if r.hovered { 2.0 } else { 3.0 };
        let mut p = ui.painter();
        if c == st::NO_COLOR {
            p.stroke(r.rect.shrink(inset), Corner::Capsule, 1.5, Color::WHITE.alpha(0.5));
        } else {
            p.fill(r.rect.shrink(inset), Corner::Capsule, hex(c));
        }
        if selected {
            p.stroke(r.rect, Corner::Capsule, 2.0, Color::WHITE.alpha(0.9));
            p.icon(r.rect.center(), 14.0, Icon::Check, Color::WHITE);
        } else if r.hovered || r.held {
            p.stroke(r.rect, Corner::Capsule, 1.5, Color::WHITE.alpha(if r.held { 0.65 } else { 0.45 }));
        }
        ui.focus_ring(r.id, r.rect, Corner::Capsule);
        r.on_hover_text(ui, name);
    }
    let mut col = hex(if *now == st::NO_COLOR { 0x2A7F8C } else { *now });
    let r = ui.add(ColorPicker::new(&mut col));
    if r.changed {
        *now = col.to_hex();
    }
    if own {
        ui.painter().stroke(r.rect.expand(2.0), Corner::Capsule, 2.0, Color::WHITE.alpha(0.9));
    }
    r.on_hover_text(ui, t!("Свой цвет", "Your own colour", ar: "لونك الخاص", ja: "カスタム カラー", pt: "Sua própria cor", zh: "自定义颜色", cs: "Vlastní barva", es: "Color propio", de: "Eigene Farbe", fr: "Votre couleur", tr: "Kendi renginiz", tw: "自訂顏色", ko: "사용자 지정 색", uk: "Свій колір", pl: "Własny kolor"));
}

/// Oxid's ring, as RGBA.
pub(crate) fn logo() -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(include_bytes!("../oxid.png")).ok()?.to_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

/// The desktop wallpaper, scaled down, as RGBA: the glass of this window bends it.
pub(crate) fn wallpaper() -> Option<(u32, u32, Vec<u8>)> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SystemParametersInfoW};
    if std::env::var_os("OXID_PLAIN").is_some() {
        return None; // for screenshots: the gradient instead of somebody's wallpaper
    }
    let mut buf = [0u16; 520];
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr() as _, 0) };
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    let mut path = String::from_utf16_lossy(&buf[..n]);
    if path.is_empty() || !std::path::Path::new(&path).is_file() {
        // the copy Windows keeps of the current wallpaper
        path = std::env::var("APPDATA").ok()? + r"\Microsoft\Windows\Themes\TranscodedWallpaper";
    }
    let bytes = std::fs::read(&path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let img = img.resize(1600, 1600, image::imageops::FilterType::Triangle).to_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_glass::input::{Event, Key};

    #[test]
    fn swatches_support_keyboard_focus_cursor_and_accessibility() {
        let mut ctx = Context::new();
        ctx.set_accessibility(true);
        let mut accent = ACCENTS[0].2;
        let draw = |ctx: &mut Context, acc: &mut u32, t: f64, events: &[Event]| -> Rect {
            let mut r = Rect::default();
            ctx.begin_frame(vec2(400.0, 100.0), 1.0, t, events);
            region(ctx, "page", rect(0.0, 0.0, 400.0, 100.0), |ui| {
                ui.horizontal(|ui| {
                    swatches(ui, acc, false);
                });
                r = ui.ctx.access_nodes()[0].rect;
            });
            ctx.end_frame();
            r
        };

        let first_rect = draw(&mut ctx, &mut accent, 0.0, &[]);
        assert!(ctx.access_nodes().len() >= ACCENTS.len()); // the picker comes after them
        assert!(ctx.access_nodes()[..ACCENTS.len()].iter().all(|n| n.role == Role::RadioButton && n.focusable));
        assert_eq!(ctx.access_nodes()[0].selected, Some(true));
        assert_eq!(ctx.access_nodes()[1].selected, Some(false));

        // Hover sets pointer cursor.
        draw(&mut ctx, &mut accent, 0.02, &[Event::PointerMoved(first_rect.center())]);
        assert_eq!(ctx.cursor, Cursor::Pointer);

        // Tab twice focuses the second swatch, Enter selects it.
        draw(&mut ctx, &mut accent, 0.04, &[Event::Key(Key::Tab)]);
        draw(&mut ctx, &mut accent, 0.06, &[Event::Key(Key::Tab)]);
        draw(&mut ctx, &mut accent, 0.08, &[Event::Key(Key::Enter)]);
        assert_eq!(accent, ACCENTS[1].2);
    }
}

