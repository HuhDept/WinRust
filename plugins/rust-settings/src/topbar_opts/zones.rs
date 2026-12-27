//! Zones for a Shift-drag on the bar's Windows page: a layout for each kind of monitor, the width of its main column and
//! the gap. The bar reads the file at every drag, so nothing has to be told to it.
use super::sections::{ch, ch_h};
use crate::*;
use winrust_common::zones::{self as z, Class, GAPS, Grid, PRESETS, Zones};

/// `Op::BarOpt` numbers: a layout and a width for each class, then the gap.
const LAYOUT: u8 = 40;
const WIDTH: u8 = 43;
const GAP: u8 = 46;
pub(super) const IDS: std::ops::RangeInclusive<u8> = LAYOUT..=GAP;
/// `Cmd::BarAction` that opens the file.
pub(super) const EDIT: u8 = 7;
/// The one that opens the editor on the screen.
pub(super) const SCREEN: u8 = 8;

/// A process of its own: the bar runs elevated and has nothing to do with it.
pub(super) fn edit_on_screen() {
    let dir = std::env::var_os("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into());
    let _ = winrust_common::launch::executable_args(&std::path::Path::new(&dir).join(r"topbar\topbar.exe"), &["--zones"]);
}

/// Does choice `id` bring or take away rows of the page?
pub(crate) fn changes_rows(id: u8) -> bool {
    IDS.contains(&id)
}

fn preset(s: &str) -> Grid {
    Grid::parse(s).unwrap_or_default()
}

/// `steps` with the value of the file among them, so that one typed by hand is shown too.
fn with_current(steps: impl IntoIterator<Item = i32>, cur: i32) -> (Vec<i32>, usize) {
    let mut v: Vec<i32> = steps.into_iter().chain([cur]).collect();
    v.sort_unstable();
    v.dedup();
    let at = v.iter().position(|&s| s == cur).unwrap_or(0);
    (v, at)
}

fn layouts(cur: &Grid) -> (Vec<Grid>, usize) {
    let mut v: Vec<Grid> = PRESETS.iter().map(|s| preset(s)).collect();
    let at = v.iter().position(|g| g.same(cur)).unwrap_or_else(|| {
        v.push(cur.clone());
        v.len() - 1
    });
    (v, at)
}

fn widths(cur: i32) -> (Vec<i32>, usize) {
    with_current((20..=80).step_by(5), cur)
}

fn grid_name(g: &Grid) -> String {
    if g.is_off() {
        t!("Выкл.", "Off", uk: "Вимк.", pl: "Wył.", de: "Aus", fr: "Désactivé", es: "Desactivado", pt: "Desligado", ja: "オフ", zh: "关", tw: "關閉", ko: "끔", tr: "Kapalı").into()
    } else {
        g.label()
    }
}

pub(super) fn choices(id: u8) -> (Vec<String>, Option<usize>) {
    let now = Zones::load();
    match id {
        LAYOUT..WIDTH => {
            let (v, at) = layouts(now.grid(Class::ALL[(id - LAYOUT) as usize]));
            (v.iter().map(grid_name).collect(), Some(at))
        }
        WIDTH..GAP => {
            let Some(cur) = now.grid(Class::ALL[(id - WIDTH) as usize]).main() else { return (Vec::new(), None) };
            let (v, at) = widths(cur);
            (v.iter().map(|p| format!("{p} %")).collect(), Some(at))
        }
        _ => {
            let (v, at) = with_current(GAPS, now.gap);
            (v.iter().map(|p| format!("{p} px")).collect(), Some(at))
        }
    }
}

pub(super) fn choose(id: u8, i: usize) {
    let now = Zones::load();
    match id {
        LAYOUT..WIDTH => {
            let c = Class::ALL[(id - LAYOUT) as usize];
            if let Some(g) = layouts(now.grid(c)).0.get(i) {
                z::set_grid(c, g);
            }
        }
        WIDTH..GAP => {
            let c = Class::ALL[(id - WIDTH) as usize];
            let g = now.grid(c);
            if let Some(&p) = g.main().and_then(|cur| widths(cur).0.get(i).copied()).as_ref() {
                z::set_grid(c, &g.with_main(p));
            }
        }
        _ => {
            if let Some(&px) = with_current(GAPS, now.gap).0.get(i) {
                z::set_gap(px);
            }
        }
    }
}

pub(super) fn rows() -> Vec<Row> {
    let now = Zones::load();
    let mut v = vec![Row::Header(t!("Зоны (перетаскивание с Shift)", "Zones (drag with Shift)", tw: "區域（按住 Shift 拖曳）", uk: "Зони (перетягування із Shift)", pl: "Strefy (przeciąganie z Shiftem)", de: "Zonen (Ziehen mit Umschalt)", fr: "Zones (glisser avec Maj)", es: "Zonas (arrastrar con Mayús)").into())];
    v.push(Row::Hint(Box::new(Row::Item(t!("Редактировать зоны на экране…", "Edit the zones on the screen…", tw: "在螢幕上編輯區域…", uk: "Редагувати зони на екрані…", pl: "Edytuj strefy na ekranie…", de: "Zonen auf dem Bildschirm bearbeiten…", fr: "Modifier les zones à l’écran…", es: "Editar las zonas en la pantalla…").into(), String::new(), Cmd::BarAction(SCREEN))), t!("Перетаскивайте мышью линии между зонами", "Drag the lines between the zones with the mouse", tw: "用滑鼠拖曳區域之間的線", uk: "Перетягуйте мишею лінії між зонами", pl: "Przeciągaj myszą krawędzie między strefami", de: "Die Linien zwischen den Zonen mit der Maus ziehen", fr: "Faites glisser les lignes entre les zones", es: "Arrastre las líneas entre las zonas con el ratón").into()));
    let wide = t!("Сверхширокий монитор (32:9)", "Super-ultrawide monitor (32:9)", tw: "超寬螢幕（32:9）", uk: "Надширокий монітор (32:9)", pl: "Monitor superultrawide (32:9)", de: "Super-Ultrawide-Monitor (32:9)", fr: "Écran super-ultrawide (32:9)", es: "Monitor superultraancho (32:9)");
    let hint = t!("Отпустите окно на границе зон, чтобы занять обе", "Drop on the line between two zones to fill both", tw: "放在兩個區域的交界處可同時佔滿兩者", uk: "Відпустіть вікно на межі зон, щоб зайняти обидві", pl: "Upuść okno na granicy stref, aby zajęło obie", de: "Auf der Linie zwischen zwei Zonen ablegen, um beide zu füllen", fr: "Déposez sur la ligne entre deux zones pour remplir les deux", es: "Suelte en la línea entre dos zonas para ocupar ambas");
    v.push(ch_h::<LAYOUT>(wide, hint));
    if let Some(r) = width_row::<{ WIDTH }>(now.grid(Class::SuperUltrawide)) { v.push(r); }
    v.push(ch::<{ LAYOUT + 1 }>(t!("Широкий монитор (21:9)", "Ultrawide monitor (21:9)", tw: "寬螢幕（21:9）", uk: "Широкий монітор (21:9)", pl: "Monitor ultrawide (21:9)", de: "Ultrawide-Monitor (21:9)", fr: "Écran ultrawide (21:9)", es: "Monitor ultraancho (21:9)")));
    if let Some(r) = width_row::<{ WIDTH + 1 }>(now.grid(Class::Ultrawide)) { v.push(r); }
    v.push(ch::<{ LAYOUT + 2 }>(t!("Остальные мониторы", "Other monitors", tw: "其他顯示器", uk: "Інші монітори", pl: "Pozostałe monitory", de: "Andere Monitore", fr: "Autres écrans", es: "Otros monitores")));
    if let Some(r) = width_row::<{ WIDTH + 2 }>(now.grid(Class::Other)) { v.push(r); }
    v.push(ch::<GAP>(t!("Отступ вокруг зон", "Gap around the zones", tw: "區域周圍的間距", uk: "Відступ навколо зон", pl: "Margines wokół stref", de: "Abstand um die Zonen", fr: "Marge autour des zones", es: "Margen alrededor de las zonas")));
    v.push(Row::Item(t!("Своя раскладка (topbar-zones.txt)", "Your own layout (topbar-zones.txt)", tw: "自訂版面配置 (topbar-zones.txt)", uk: "Власна розкладка (topbar-zones.txt)", pl: "Własny układ (topbar-zones.txt)", de: "Eigenes Layout (topbar-zones.txt)", fr: "Votre disposition (topbar-zones.txt)", es: "Disposición propia (topbar-zones.txt)").into(), String::new(), Cmd::BarAction(EDIT)));
    v
}

/// Two columns, or three with equal sides: one number moves their lines. Other layouts have no such row.
fn width_row<const ID: u8>(g: &Grid) -> Option<Row> {
    g.main()?;
    let label = if g.cols.len() == 2 {
        t!("    Ширина левой зоны", "    Width of the left zone", tw: "    左側區域的寬度", uk: "    Ширина лівої зони", pl: "    Szerokość lewej strefy", de: "    Breite der linken Zone", fr: "    Largeur de la zone de gauche", es: "    Ancho de la zona izquierda")
    } else {
        t!("    Ширина средней зоны", "    Width of the middle zone", tw: "    中間區域的寬度", uk: "    Ширина середньої зони", pl: "    Szerokość środkowej strefy", de: "    Breite der mittleren Zone", fr: "    Largeur de la zone du milieu", es: "    Ancho de la zona central")
    };
    Some(ch::<ID>(label))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_typed_by_hand_is_offered_beside_the_presets() {
        let (v, at) = layouts(&preset("1 2 1"));
        assert_eq!((v.len(), PRESETS[at]), (PRESETS.len(), "25 50 25"));
        let own = preset("20 55 25");
        let (v, at) = layouts(&own);
        assert_eq!((v.len(), at, &v[at]), (PRESETS.len() + 1, PRESETS.len(), &own));
    }

    #[test]
    fn a_value_between_the_steps_is_listed_in_its_place() {
        assert_eq!(with_current(GAPS, 16), (GAPS.to_vec(), 4));
        assert_eq!(with_current([0, 4, 8], 6), (vec![0, 4, 6, 8], 2));
        let (v, at) = widths(33);
        assert_eq!((v[at - 1], v[at], v[at + 1]), (30, 33, 35));
    }

    #[test]
    fn the_numbers_belong_to_no_other_choice() {
        for id in IDS {
            assert!(super::super::sections::choices(id).0.is_empty(), "{id} is taken");
        }
    }
}
