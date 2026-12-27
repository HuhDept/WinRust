//! Sizes of the tiles in Start's Windows 10 layout, and how they are packed. A tile without a saved size is medium. The
//! sizes and sections have their own file, so the list of pinned apps stays readable for every other layout.

use super::*;
use crate::start_pins::StartItem;

/// Small squares in a row of a section of tiles.
pub(super) const COLS: usize = 6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::fly) enum TileSize {
    Small,
    #[default]
    Medium,
    Wide,
    Large,
}

impl TileSize {
    pub(in crate::fly) const ALL: [Self; 4] = [Self::Small, Self::Medium, Self::Wide, Self::Large];

    /// Width and height in small squares.
    pub(in crate::fly) fn units(self) -> (usize, usize) {
        match self {
            Self::Small => (1, 1),
            Self::Medium => (2, 2),
            Self::Wide => (4, 2),
            Self::Large => (4, 4),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Wide => "wide",
            Self::Large => "large",
        }
    }

    pub(in crate::fly) fn label(self) -> &'static str {
        match self {
            Self::Small => t!("Мелкий", "Small", ar: "صغير", ja: "小", pt: "Pequeno", zh: "小", cs: "Malá", es: "Pequeño", de: "Klein", fr: "Petite", tr: "Küçük", tw: "小", ko: "작게", uk: "Дрібний", pl: "Mały"),
            Self::Medium => t!("Средний", "Medium", ar: "متوسط", ja: "中", pt: "Médio", zh: "中", cs: "Střední", es: "Mediano", de: "Mittel", fr: "Moyenne", tr: "Orta", tw: "中", ko: "보통", uk: "Середній", pl: "Średni"),
            Self::Wide => t!("Широкий", "Wide", ar: "عريض", ja: "横長", pt: "Largo", zh: "宽", cs: "Široká", es: "Ancho", de: "Breit", fr: "Large", tr: "Geniş", tw: "寬", ko: "넓게", uk: "Широкий", pl: "Szeroki"),
            Self::Large => t!("Крупный", "Large", ar: "كبير", ja: "大", pt: "Grande", zh: "大", cs: "Velká", es: "Grande", de: "Groß", fr: "Grande", tr: "Büyük", tw: "大", ko: "크게", uk: "Великий", pl: "Duży"),
        }
    }
}

/// The place of each tile, in small squares from the top left: the first hole it fits in, in the order of the tiles.
/// All but the small ones stand on even squares, so four small tiles fill the place of a medium one.
pub(super) fn pack(sizes: &[TileSize]) -> Vec<(usize, usize)> {
    let mut taken: Vec<[bool; COLS]> = Vec::new();
    sizes.iter().map(|s| {
        let (w, h) = s.units();
        let step = w.min(2);
        let free = |taken: &[[bool; COLS]], x: usize, y: usize| (y..y + h).all(|r| taken.get(r).is_none_or(|row| !row[x..x + w].contains(&true)));
        let (x, y) = (0..).step_by(step)
            .flat_map(|y| (0..=COLS - w).step_by(step).map(move |x| (x, y)))
            .find(|&(x, y)| free(&taken, x, y))
            .unwrap_or_default();
        taken.resize(taken.len().max(y + h), [false; COLS]);
        taken[y..y + h].iter_mut().for_each(|row| row[x..x + w].fill(true));
        (x, y)
    }).collect()
}

/// What a tile's size is saved under.
pub(in crate::fly) fn tile_key(item: &StartItem) -> String {
    match item {
        StartItem::App(path) => path.trim().to_lowercase(),
        StartItem::Group { name, .. } => format!("[{name}]"),
    }
}

/// What is saved about a tile. Without a section (just pinned) it stands in the last one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Spot {
    size: TileSize,
    section: Option<usize>,
}

static SPOTS: Mutex<Option<HashMap<String, Spot>>> = Mutex::new(None); // None: not read yet

/// One tile a line: its size, its section if it has one, a tab and its key.
fn parse(text: &str) -> HashMap<String, Spot> {
    text.lines().filter_map(|l| {
        let (spot, key) = l.trim().split_once('\t')?;
        let mut spot = spot.split_whitespace();
        let size = spot.next()?;
        Some((key.to_string(), Spot { size: TileSize::ALL.into_iter().find(|s| s.key() == size)?, section: spot.next().and_then(|n| n.parse().ok()) }))
    }).collect()
}

fn file() -> PathBuf { appdata_file("topbar-start-tile-sizes.txt") }

fn with_spots<R>(f: impl FnOnce(&mut HashMap<String, Spot>) -> R) -> R {
    let mut g = SPOTS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(|| if cfg!(test) { HashMap::new() } else { parse(&std::fs::read_to_string(file()).unwrap_or_default()) }))
}

fn save(m: &HashMap<String, Spot>) {
    if cfg!(test) { return; } // the tests must not change the user's tiles
    let mut lines: Vec<String> = m.iter().filter(|(_, s)| **s != Spot::default())
        .map(|(k, s)| format!("{}{}\t{k}", s.size.key(), s.section.map_or(String::new(), |n| format!(" {n}")))).collect();
    lines.sort();
    let _ = winrust_common::style::write_atomic_bytes(&file(), (lines.join("\n") + "\n").as_bytes());
}

pub(in crate::fly) fn size_of_tile(item: &StartItem) -> TileSize {
    with_spots(|m| m.get(&tile_key(item)).copied().unwrap_or_default().size)
}

pub(in crate::fly) fn set_tile_size(key: String, size: TileSize) {
    with_spots(|m| {
        m.entry(key).or_default().size = size;
        save(m);
    });
}

/// A renamed group keeps its tile.
pub(super) fn rename_tile(old: &str, new: String) {
    with_spots(|m| {
        if let Some(spot) = m.remove(old) {
            m.insert(new, spot);
            save(m);
        }
    });
}

/// The section each tile stands in.
pub(super) fn sections(items: &[StartItem]) -> Vec<usize> {
    let saved: Vec<Option<usize>> = with_spots(|m| items.iter().map(|it| m.get(&tile_key(it)).and_then(|s| s.section)).collect());
    let last = saved.iter().flatten().max().copied().unwrap_or(0);
    saved.into_iter().map(|s| s.unwrap_or(last)).collect()
}

/// Puts tile `i` in `section`. The others are written down where they are: a new last section must not take them along.
pub(super) fn move_to_section(items: &[StartItem], i: usize, section: usize) {
    let mut all = sections(items);
    all[i] = section;
    with_spots(|m| {
        items.iter().zip(all).for_each(|(it, s)| m.entry(tile_key(it)).or_default().section = Some(s));
        save(m);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use TileSize::*;

    #[test]
    fn tiles_fill_the_holes_and_never_overlap() {
        assert_eq!(pack(&[Small, Small, Medium, Small, Small]), [(0, 0), (1, 0), (2, 0), (4, 0), (5, 0)]);
        assert_eq!(pack(&[Medium, Wide, Large, Small]), [(0, 0), (2, 0), (0, 2), (4, 2)]);
        // a real section of Windows 10: eight small tiles in two rows beside a medium one
        assert_eq!(pack(&[Small, Small, Small, Small, Medium, Small, Small, Small, Small, Medium]),
            [(0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (0, 1), (1, 1), (2, 1), (3, 1), (0, 2)]);
        let sizes: Vec<TileSize> = (0..40).map(|i| TileSize::ALL[i * 7 % 4]).collect();
        let mut seen = HashSet::new();
        for (s, (x, y)) in sizes.iter().zip(pack(&sizes)) {
            let (w, h) = s.units();
            assert!(x + w <= COLS);
            assert!((0..w).all(|i| (0..h).all(|j| seen.insert((x + i, y + j)))), "overlap at {x},{y}");
        }
    }

    #[test]
    fn saved_tiles_read_back_and_bad_lines_are_skipped() {
        let m = parse("wide\tc:\\a b.lnk\r\nhuge\tc:\\x.lnk\nnothing\nlarge 2\t[Games]\n");
        assert_eq!(m.len(), 2);
        assert_eq!((m["c:\\a b.lnk"], m["[Games]"]), (Spot { size: Wide, section: None }, Spot { size: Large, section: Some(2) }));
    }

    #[test]
    fn a_new_section_leaves_the_other_tiles_where_they_are() {
        let items: Vec<StartItem> = ["a", "b", "c"].map(|n| StartItem::App(format!(r"C:\section-test\{n}.lnk"))).into();
        assert_eq!(sections(&items), [0, 0, 0]);
        move_to_section(&items, 1, 1);
        assert_eq!(sections(&items), [0, 1, 0]);
        let more: Vec<StartItem> = items.into_iter().chain([StartItem::App(r"C:\section-test\new.lnk".into())]).collect();
        assert_eq!(sections(&more), [0, 1, 0, 1], "a new pin goes to the last section");
    }
}
