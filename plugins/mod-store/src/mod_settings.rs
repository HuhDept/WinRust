//! The settings window of a script mod: one row per setting, built from the `// @setting` comments of the mod and its ini
//! file (`schema.rs`). It knows nothing about any particular mod. A change is saved at once and the running rs-launcher
//! is asked to load the mod again.
use super::*;
use std::path::PathBuf;
use winrust_common::{mods, tr, trf};

#[path = "mod_settings/paint.rs"]
mod paint;
#[path = "mod_settings/schema.rs"]
mod schema;
#[path = "mod_settings/wnd.rs"]
mod wnd;
use schema::{Kind, Row};

pub(crate) const CLASS: &str = "rs_mod_settings";

// logical pixels, multiplied by the screen scale when drawn
const WW: i32 = 580;
const WH: i32 = 640;
const TITLE_H: i32 = 46;
const SIDE: i32 = 24;
const SEARCH: Rect = (SIDE, 54, WW - SIDE - 12, 84);
const LIST_TOP: i32 = 94;
const FOOT_H: i32 = 58;
const ROW_H: i32 = 44;
const ROW_GAP: i32 = 6;

type Rect = (i32, i32, i32, i32);

/// The parts of a row's control.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Value,
    Minus,
    Plus,
    Swatch,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Close,
    Search,
    Row(usize, Part), // index into `Win::rows`
    OpenFile,
    Reset,
    Save,
}

#[derive(Default)]
struct Win {
    hwnd: isize,
    scale: f32,
    fonts: Vec<isize>,
    title: String,
    source: String, // the mod's text
    ini: PathBuf,
    rows: Vec<Row>, // the first one picks a preset (an empty key) when the mod has presets
    presets: schema::Presets,
    swatches: schema::Swatches,
    undo: Vec<Vec<Row>>,
    filter: String,
    searching: bool,
    scroll: i32,
    bar: store_scroll::Bar,
    hover: Option<Hit>,
    editing: Option<usize>,
    selected: Option<usize>,
    pending_high: Option<u16>,
    dirty: bool,
    waits: u32, // looks at the ini file left after a reset, until the mod has written it again
}

thread_local!(static W: RefCell<Win> = RefCell::new(Win::default()));

// short borrows only: Win32 calls re-enter the window proc
fn ws<R>(f: impl FnOnce(&mut Win) -> R) -> R {
    W.with(|w| f(&mut w.borrow_mut()))
}

impl Win {
    /// The rows from the mod's text and its ini file; false when there is nothing to set.
    fn load(&mut self) -> bool {
        let rows = schema::rows(&self.source, &fs::read_to_string(&self.ini).unwrap_or_default());
        if rows.is_empty() {
            return false;
        }
        self.rows = rows;
        if !self.presets.is_empty() {
            let names = std::iter::once("…".to_string()).chain(self.presets.iter().map(|p| p.0.clone())).collect();
            self.rows.insert(0, Row { key: String::new(), label: tr!("rust_search.quick_preset").to_string(), kind: Kind::Enum(names), value: "…".into() });
        }
        true
    }
    fn visible(&self) -> Vec<usize> {
        let q = self.filter.trim().to_lowercase();
        (0..self.rows.len()).filter(|&i| q.is_empty() || self.rows[i].label.to_lowercase().contains(&q) || self.rows[i].key.to_lowercase().contains(&q)).collect()
    }
    fn remember(&mut self) {
        if self.undo.len() == 32 {
            self.undo.remove(0);
        }
        self.undo.push(self.rows.clone());
    }
    fn step(&mut self, k: usize, back: bool) {
        self.remember();
        self.rows[k].step(back);
        if self.rows[k].key.is_empty() {
            let name = self.rows[k].value.clone();
            if let Some((_, values)) = self.presets.iter().find(|p| p.0 == name) {
                schema::apply_preset(&mut self.rows, values);
            }
        }
        self.editing = None;
    }
    fn swatch(&self, row: &Row) -> &[Rgb] {
        self.swatches.iter().find(|(k, o, _)| *k == row.key && *o == row.value).map_or(&[][..], |s| &s.2[..])
    }
}

fn row_rect(slot: usize, scroll: i32) -> Rect {
    let t = LIST_TOP + slot as i32 * (ROW_H + ROW_GAP) - scroll;
    (SIDE, t, WW - SIDE - 12, t + ROW_H)
}

fn on_screen(r: Rect) -> bool {
    r.3 > LIST_TOP && r.1 < WH - FOOT_H
}

/// Where the parts of a row's control are.
fn parts(kind: &Kind, (_, t, r, b): Rect) -> Vec<(Rect, Part)> {
    let (t, b) = (t + 7, b - 7);
    match kind {
        Kind::Bool => vec![((r - 58, t + 3, r - 12, b - 3), Part::Value)],
        Kind::Enum(_) | Kind::Text => vec![((r - 168, t, r - 12, b), Part::Value)],
        Kind::Int(..) => vec![((r - 134, t, r - 104, b), Part::Minus), ((r - 100, t, r - 46, b), Part::Value), ((r - 42, t, r - 12, b), Part::Plus)],
        Kind::Color => vec![((r - 150, t + 2, r - 122, b - 2), Part::Swatch), ((r - 116, t, r - 12, b), Part::Value)],
    }
}

fn foot_button(hit: Hit) -> Rect {
    let (l, r) = match hit {
        Hit::OpenFile => (SIDE, SIDE + 130),
        Hit::Reset => (SIDE + 138, SIDE + 248),
        _ => (WW - SIDE - 140, WW - SIDE),
    };
    (l, WH - FOOT_H + 11, r, WH - 11)
}

fn max_scroll(n: usize) -> i32 {
    (n as i32 * (ROW_H + ROW_GAP) - ROW_GAP + 8 - (WH - FOOT_H - LIST_TOP)).max(0)
}

/// The list as `store_scroll` sees it, for `n` rows.
fn view(n: usize) -> store_scroll::View {
    store_scroll::View { width: WW, side: 12, top: LIST_TOP, bottom: WH - FOOT_H - 6, max: max_scroll(n), step: 56, pos: ws(|w| w.scroll) }
}

/// What is at this point (logical px).
fn hit(w: &Win, x: i32, y: i32) -> Option<Hit> {
    let inside = |(l, t, r, b): Rect| (l..r).contains(&x) && (t..b).contains(&y);
    if inside((WW - 44, 0, WW, TITLE_H)) {
        return Some(Hit::Close);
    }
    if inside(SEARCH) {
        return Some(Hit::Search);
    }
    if !(LIST_TOP..WH - FOOT_H).contains(&y) {
        return [Hit::OpenFile, Hit::Reset, Hit::Save].into_iter().find(|h| inside(foot_button(*h)));
    }
    w.visible().into_iter().enumerate().find_map(|(slot, k)| {
        parts(&w.rows[k].kind, row_rect(slot, w.scroll)).into_iter().find(|(r, _)| inside(*r)).map(|(_, p)| Hit::Row(k, p))
    })
}

fn hit_at(x: i32, y: i32) -> Option<Hit> {
    ws(|w| hit(w, (x as f32 / w.scale) as i32, (y as f32 / w.scale) as i32))
}

/// Opens the settings of the mod `c`; false when it has none.
pub(crate) unsafe fn open(c: &script::Ctx) -> bool {
    let source = fs::read_to_string(c.dir.join(format!("{}.rhai", c.name))).unwrap_or_default();
    let mut w = Win { title: trf!("rust_search.settings_of", script::header(&source, "name").unwrap_or(&c.name)), presets: schema::presets(&source), swatches: schema::swatches(&source), ini: c.settings_file(), source, ..Default::default() };
    w.load() && wnd::show(w)
}

/// "Mod settings" of the bar's menu: the settings of the one mod that has some. False with none or several.
pub(crate) unsafe fn open_only() -> bool {
    let Some(dir) = mods::dir() else { return false };
    let with: Vec<script::Ctx> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("rhai")))
        .filter_map(|e| Some(script::Ctx { name: e.path().file_stem()?.to_str()?.to_string(), dir: dir.clone() }))
        .filter(|c| !schema::rows("", &fs::read_to_string(c.settings_file()).unwrap_or_default()).is_empty())
        .collect();
    matches!(&with[..], [one] if open(one))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window() -> Win {
        let row = |key: &str, kind: Kind, value: &str| Row { key: key.into(), label: key.to_uppercase(), kind, value: value.into() };
        Win { scale: 1.0, rows: vec![row("alpha", Kind::Bool, "true"), row("beta", Kind::Int(0, 100), "50"), row("gamma", Kind::Color, "#FFFFFF")], ..Default::default() }
    }

    #[test]
    fn a_click_finds_the_part_of_the_row() {
        let mut w = window();
        let at = |w: &Win, k: usize, slot: usize, n: usize| {
            let (l, t, r, b) = parts(&w.rows[k].kind, row_rect(slot, w.scroll))[n].0;
            hit(w, (l + r) / 2, (t + b) / 2)
        };
        assert_eq!(at(&w, 0, 0, 0), Some(Hit::Row(0, Part::Value)));
        assert_eq!(at(&w, 1, 1, 0), Some(Hit::Row(1, Part::Minus)));
        assert_eq!(at(&w, 1, 1, 2), Some(Hit::Row(1, Part::Plus)));
        assert_eq!(at(&w, 2, 2, 0), Some(Hit::Row(2, Part::Swatch)));
        w.filter = "GAM".into();
        assert_eq!(at(&w, 2, 0, 1), Some(Hit::Row(2, Part::Value)), "the search moves the rows up");
    }

    #[test]
    fn the_rows_end_at_the_buttons_below() {
        let w = window();
        for h in [Hit::OpenFile, Hit::Reset, Hit::Save] {
            let (l, t, _, _) = foot_button(h);
            assert_eq!(hit(&w, l + 1, t + 1), Some(h));
        }
        assert_eq!(hit(&w, WW - 10, 10), Some(Hit::Close));
        assert_eq!(hit(&w, SIDE + 1, LIST_TOP + 1), None, "a label");
    }

    #[test]
    fn a_step_can_be_undone() {
        let mut w = window();
        w.step(1, false);
        assert_eq!(w.rows[1].value, "55");
        assert_eq!(w.undo.pop().unwrap()[1].value, "50");
    }
}
