//! The types of files under the search box: one click or Tab, and the card lists only the files of that type. The services are
//! asked again with `ext:`, so all of them are found and not only those among the rows on the card.
use crate::*;
use winrust_common::{Lang, locales::{Key, lookup}, search::types_of};

/// The names of the row and the types behind them. The first shows everything. `document` in place.rs has a list of types as
/// well, by how soon somebody looks for one and not by what opens it: a type that is added here has to be there, too.
const TYPES: [(Key, &str); 8] = [
    (Key::RustSearchAll, ""),
    (Key::RustSearchExcel, "xls,xlsx,xlsm,xlsb,xltx,ods,csv"),
    (Key::RustSearchWord, "doc,docx,docm,dot,dotx,rtf,odt"),
    (Key::RustSearchPdf, "pdf"),
    (Key::RustSearchPowerpoint, "ppt,pptx,pptm,pps,ppsx,odp"),
    (Key::RustSearchEmail, "msg,eml,pst"),
    (Key::RustSearchImages, "jpg,jpeg,png,gif,bmp,tif,tiff,webp,heic,svg,psd"),
    (Key::RustSearchZip, "zip,rar,7z,iso,tar,gz,tgz"),
];

// logical pixels
pub(crate) const ROW: i32 = 38;
const CHIP_H: i32 = 26;
const GAP: i32 = 4;

fn names(lang: Lang) -> [&'static str; TYPES.len()] {
    TYPES.map(|(key, _)| lookup(lang, key))
}

/// Shown for a typed text that asks for names of files, unless it has an `ext:` of its own: no name ends in two types. While one
/// of the files is renamed the text is its name: the row stays, or the files would move under the hand.
pub(crate) fn visible(s: &St) -> bool {
    let text = String::from_utf16_lossy(if s.rename.is_some() { &s.saved } else { &s.text });
    let typed = |term: &str| types_of(&term.to_lowercase()).is_some();
    !s.run && s.purge.is_none() && !text.trim().is_empty() && !text.trim_start().starts_with(content::PREFIX) && !text.split_whitespace().any(typed)
}

/// The type of the files on the card, as a place in the row. The chosen one counts only while the row is there to show it.
fn listed(s: &St) -> usize {
    if visible(s) { s.filter } else { 0 }
}

/// The room the row takes, in logical pixels.
pub(crate) fn height(s: &St) -> i32 {
    if visible(s) { ROW } else { 0 }
}

/// Where each name stands, in client pixels. Chinese, Japanese and Korean letters are twice as wide as the others.
fn chips(s: &St, lang: Lang) -> Vec<(RECT, &'static str)> {
    let p = |v: i32| (v as f32 * s.scale).round() as i32;
    let (mut left, top) = (PAD + 6, history_h(s) + INPUT_H + 2);
    names(lang).into_iter().map(|name| {
        let w = 24 + name.chars().map(|c| if c >= '\u{1100}' { 14 } else { 7 }).sum::<i32>();
        let r = RECT { left: p(left), top: p(top), right: p(left + w), bottom: p(top + CHIP_H) };
        left += w + GAP;
        (r, name)
    }).collect()
}

/// The row for one paint: place, name, chosen. Empty when it is not shown.
pub(crate) fn row(s: &St) -> Vec<(RECT, &'static str, bool)> {
    if !visible(s) { return Vec::new(); }
    chips(s, winrust_common::lang!()).into_iter().enumerate().map(|(i, (r, name))| (r, name, i == s.filter)).collect()
}

/// The name at a point. All the height between the text and the first file belongs to the row: a finger needs it.
fn hit(s: &St, x: i32, y: i32) -> Option<usize> {
    let p = |v: i32| (v as f32 * s.scale).round() as i32;
    let top = history_h(s) + INPUT_H;
    if !visible(s) || !(p(top)..p(top + ROW + PAD)).contains(&y) { return None; }
    let row = chips(s, winrust_common::lang!());
    let i = row.iter().rposition(|(r, _)| r.left <= x)?;
    (x <= row[i].0.right).then_some(i)
}

fn step(at: usize, back: bool) -> usize {
    (at + if back { TYPES.len() - 1 } else { 1 }) % TYPES.len()
}

/// True when the click was the row's.
pub(crate) unsafe fn click(h: HWND, x: i32, y: i32) -> bool {
    let Some(i) = st(|s| hit(s, x, y)) else { return false };
    choose(h, i);
    true
}

/// Tab goes to the next name, Shift+Tab to the one before.
pub(crate) unsafe fn tab(h: HWND, back: bool) {
    if let Some(i) = st(|s| visible(s).then(|| step(s.filter, back))) { choose(h, i); }
}

unsafe fn choose(h: HWND, i: usize) {
    if st(|s| s.rename.is_some() || std::mem::replace(&mut s.filter, i) == i) { return; }
    text_changed(h); // the files on the card are the answer to another question now, as after typing
}

/// A type left over from the last time would look like files that are missing.
pub(crate) unsafe fn reset(h: HWND) {
    st(|s| s.filter = 0);
    follow_text(h);
}

fn title(filter: usize) -> String {
    let all = launcher_title();
    if filter == 0 { all.to_string() } else { format!("{all} – {}", names(winrust_common::lang!())[filter]) }
}

/// The card is drawn by hand: its name is how a screen reader learns which files are listed.
pub(crate) unsafe fn name_window(h: HWND) {
    let i = st(|s| { s.named = listed(s); s.named });
    SetWindowTextW(h, wide(&title(i)).as_ptr());
}

/// The row comes and goes with the text, and the type in the name with it. Not set again at every letter: it would be read out.
pub(crate) unsafe fn follow_text(h: HWND) {
    if st(|s| s.named != listed(s)) { name_window(h); }
}

/// The types to ask for, "" for all files.
pub(crate) fn types() -> &'static str {
    TYPES[st(|s| listed(s))].1
}

/// What the services are asked: the typed words, then the types.
pub(crate) fn request(q: &str, types: &str) -> String {
    if types.is_empty() { q.to_string() } else { format!("{q} ext:{types}") }
}

/// Adds Windows' own tools named by the text. They are shortcuts: a chosen type leaves them out.
pub(crate) fn add_tools(found: &mut Vec<String>, q: &str, types: &str) {
    if types.is_empty() { winrust_common::apps::include_system_links(found, q); }
}

pub(crate) unsafe fn draw(dc: HDC, w: i32, v: &View) {
    let Some(&(last, ..)) = v.filter.last() else { return };
    let p = |x: i32| (x as f32 * v.scale).round() as i32;
    let mut g: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    for (i, (r, _, chosen)) in v.filter.iter().enumerate() {
        if *chosen {
            // a type hides files: it stands out more than "All"
            let c = if i == 0 { c_sel() } else { cr(mixc(pal().bg, pal().accent, 0.36)) };
            round_rect(g, r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, CHIP_H as f32 / 2.0 * v.scale, c);
        }
    }
    GdipDeleteGraphics(g);
    for (r, name, chosen) in &v.filter {
        text(dc, v.fonts[F_PATH], if *chosen { c_text() } else { c_dim() }, *r, name, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    }
    text(dc, v.fonts[F_HINT], c_faint(), RECT { left: last.right, right: w - p(PAD + 14), ..last }, "Tab", DT_SINGLELINE | DT_VCENTER | DT_RIGHT);
}

#[cfg(test)]
#[path = "filter_tests.rs"]
mod tests;
