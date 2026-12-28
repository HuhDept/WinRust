//! The floating dock rows of the Taskbar section: the bar as a dock in any theme, its width (a slider, or fitting its
//! icons), its distance from the screen edge and its corners. They are shared files (common style/dock.rs) that the bar
//! re-reads once a second, so a change shows at once.
use super::*;

/// The `Op::Look` ids of the dock's lists (after the bar's own ids).
pub(crate) const GAP: u8 = 20;
pub(crate) const CORNERS: u8 = 21;
/// The gaps in the order the list shows them, None, Small, Normal, Large (the file keeps 0 for Normal, the default).
const GAPS: [u8; 4] = [1, 2, 0, 3];
/// The width the dock gets when "Width fits the icons" is turned off.
const SET_WIDTH: u8 = 60;
const MIN_WIDTH: f32 = 30.0;

pub(crate) fn rows() -> Vec<Row> {
    fn row(label: &str, id: u8) -> Row {
        Row::Cycle(label.into(), if id == GAP { value::<GAP> } else { value::<CORNERS> }, Op::Look(id))
    }
    vec![
        Row::Header(t!("Док", "Dock", ar: "Dock", ja: "ドック", pt: "Dock", zh: "停靠栏", es: "Dock", de: "Dock", fr: "Dock", tr: "Dock", tw: "Dock", ko: "도크", uk: "Док", pl: "Dok").into()),
        Row::Switch(t!("Плавающий док", "Floating dock", ar: "رصيف عائم", ja: "フローティングドック", pt: "Dock flutuante", zh: "悬浮停靠栏", es: "Dock flotante", de: "Schwebendes Dock", fr: "Dock flottant", tr: "Yüzen dock", tw: "浮動 Dock", ko: "플로팅 도크", uk: "Плавучий док", pl: "Pływający dok").into(), on, Op::DockFloat),
        Row::Switch(t!("Ширина по значкам", "Width fits the icons", ja: "幅をアイコンに合わせる", pt: "Largura conforme os ícones", zh: "宽度适应图标", es: "Ancho según los iconos", de: "Breite passt sich den Symbolen an", fr: "Largeur selon les icônes", tw: "寬度依圖示", uk: "Ширина за значками", pl: "Szerokość według ikon").into(), fit_on, Op::DockFit),
        Row::Slider(t!("Ширина дока", "Dock width", ja: "ドックの幅", pt: "Largura do dock", zh: "停靠栏宽度", es: "Ancho del dock", de: "Dock-Breite", fr: "Largeur du dock", tw: "Dock 寬度", uk: "Ширина дока", pl: "Szerokość doku").into(), Dial::DockWidth, None),
        row(t!("Отступ от края", "Gap from the edge", ja: "端からの距離", pt: "Distância da borda", zh: "与边缘的距离", es: "Distancia del borde", de: "Abstand zum Rand", fr: "Distance du bord", tw: "與邊緣的距離", uk: "Відступ від краю", pl: "Odstęp od krawędzi"), GAP),
        row(t!("Углы дока", "Dock corners", ja: "ドックの角", pt: "Cantos do dock", zh: "停靠栏圆角", es: "Esquinas del dock", de: "Dock-Ecken", fr: "Coins du dock", tw: "Dock 邊角", uk: "Кути дока", pl: "Narożniki doku"), CORNERS),
    ]
}

/// The Capsule and Oxid themes are a dock already: their switch is drawn off-limits.
fn theme_dock() -> bool {
    matches!(st::style(), st::Style::Dock | st::Style::Mac)
}

fn on() -> Option<bool> {
    (!theme_dock()).then(st::floating_dock)
}

fn fit_on() -> Option<bool> {
    Some(st::dock_width() == 0)
}

/// A click on one of the dock's switches.
pub(crate) fn switch(op: Op) {
    let res = match op {
        Op::DockFloat if !theme_dock() => {
            // a dock lives on the bottom edge
            let on = !st::floating_dock();
            if on && st::side() != st::Side::Bottom {
                let _ = st::try_set_side(st::Side::Bottom);
            }
            st::try_set_floating_dock(on)
        }
        Op::DockFit => st::try_set_dock_width(if st::dock_width() == 0 { SET_WIDTH } else { 0 }),
        _ => return,
    };
    done(res);
}

fn done(res: std::io::Result<()>) {
    if res.is_err() {
        write_denied_note();
    } else {
        st::broadcast();
    }
}

/// The dock width (30..=100, a multiple of 5) a slider position `v` (0..=1) means.
pub(crate) fn width_at(v: f32) -> u8 {
    let w = MIN_WIDTH + v.clamp(0.0, 1.0) * (100.0 - MIN_WIDTH);
    ((w / 5.0).round() * 5.0) as u8
}

/// Where the slider's knob is (None: the dock fits its icons, no knob).
pub(crate) fn level() -> Option<f32> {
    match st::dock_width() {
        0 => None,
        w => Some((w as f32 - MIN_WIDTH) / (100.0 - MIN_WIDTH)),
    }
}

/// A drag on the slider: a set width (which turns "fits the icons" off).
pub(crate) fn set_level(v: f32) {
    let w = width_at(v);
    if st::dock_width() != w {
        done(st::try_set_dock_width(w));
    }
}

/// The text left of the slider.
pub(crate) fn width_text() -> String {
    match st::dock_width() {
        0 => t!("Авто", "Auto", ja: "自動", pt: "Auto", zh: "自动", es: "Auto", de: "Auto", fr: "Auto", tw: "自動", uk: "Авто", pl: "Auto").into(),
        w => format!("{w}%"),
    }
}

pub(crate) fn choices(id: u8) -> (Vec<String>, Option<usize>) {
    if id == GAP {
        (vec![
            t!("Нет", "None", ja: "なし", pt: "Nenhuma", zh: "无", es: "Ninguna", de: "Keiner", fr: "Aucune", tw: "無", uk: "Немає", pl: "Brak").into(),
            t!("Малое", "Small", ja: "小", pt: "Pequena", zh: "小", es: "Pequeña", de: "Klein", fr: "Petite", tw: "小", uk: "Мала", pl: "Mały").into(),
            t!("Обычное", "Normal", ja: "標準", pt: "Normal", zh: "标准", es: "Normal", de: "Normal", fr: "Normale", tw: "標準", uk: "Звичайна", pl: "Normalny").into(),
            t!("Большое", "Large", ja: "大", pt: "Grande", zh: "大", es: "Grande", de: "Groß", fr: "Grande", tw: "大", uk: "Велика", pl: "Duży").into(),
        ], GAPS.iter().position(|&g| g == st::dock_gap()))
    } else {
        (vec![
            t!("Как в теме", "As the theme", ja: "テーマどおり", pt: "Do tema", zh: "跟随主题", es: "Como el tema", de: "Wie das Design", fr: "Comme le thème", tw: "跟隨佈景主題", uk: "Як у темі", pl: "Jak w motywie").into(),
            t!("Скруглённые", "Rounded", ja: "丸", pt: "Arredondados", zh: "圆角", es: "Redondeadas", de: "Abgerundet", fr: "Arrondis", tw: "圓角", uk: "Заокруглені", pl: "Zaokrąglone").into(),
            t!("Прямые", "Square", ja: "角", pt: "Retos", zh: "直角", es: "Rectas", de: "Eckig", fr: "Droits", tw: "直角", uk: "Прямі", pl: "Proste").into(),
        ], Some(st::dock_corners() as usize))
    }
}

pub(crate) fn choose(id: u8, i: usize) {
    done(if id == GAP { GAPS.get(i).copied().map_or(Ok(()), st::try_set_dock_gap) } else { st::try_set_dock_corners(i as u8) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dock_slider_snaps_to_steps_of_five_from_30_to_100() {
        assert_eq!(width_at(0.0), 30);
        assert_eq!(width_at(1.0), 100);
        assert_eq!(width_at(0.5), 65);
        assert_eq!(width_at(0.03), 30);
        assert_eq!(width_at(2.0), 100);
    }
}
