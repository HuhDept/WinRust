//! The "Volume mixer" card: what the mixer's first page lists, which sound devices it leaves out, and their names.

use super::{appdata_dir, reload_topbar, sections::{ch_h, sw_h}};
use crate::*;
use std::path::Path;
use winrust_common::audio::{Endpoint, EndpointState, endpoints, hidden, name, parts::{self, Part}};

thread_local! {
    /// The devices of the rows, as they were read last.
    static DEVICES: RefCell<Vec<Endpoint>> = const { RefCell::new(Vec::new()) };
}

/// What a row keeps of its device. Never the index: a device may come or go while the page is open.
fn key(id: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    id.hash(&mut h);
    h.finish()
}

fn device(k: u64) -> Option<Endpoint> {
    DEVICES.with_borrow(|l| l.iter().find(|d| key(&d.id) == k).cloned())
}

fn hidden_in(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join(hidden::FILE)).map_or_else(|_| Vec::new(), |s| hidden::parse(&s))
}

fn set_hidden_in(dir: &Path, id: &str, hide: bool) {
    let (file, mut ids) = (dir.join(hidden::FILE), hidden_in(dir));
    hidden::set(&mut ids, id, hide);
    let _ = if ids.is_empty() { std::fs::remove_file(file) } else { std::fs::write(file, ids.join("\n")) };
}

fn is_hidden(id: &str) -> bool {
    appdata_dir().is_some_and(|d| hidden::has(&hidden_in(&d), id))
}

/// The devices the mixer can list: the one in use first, those switched off in Windows last.
fn offered(mut list: Vec<Endpoint>) -> Vec<Endpoint> {
    list.retain(|d| matches!(d.state, EndpointState::Active | EndpointState::Disabled));
    list.sort_by_cached_key(|d| (d.state != EndpointState::Active, !d.default, d.name.to_lowercase(), d.id.clone()));
    list
}

fn device_rows(title: &str, list: &[Endpoint], rows: &mut Vec<Row>) {
    if list.is_empty() { return; }
    rows.push(Row::Header(title.into()));
    rows.extend(list.iter().map(|d| {
        let row = Row::Cycle(d.name.clone(), String::new, Op::MixerDev(key(&d.id)));
        let hint = match d.state {
            EndpointState::Disabled => tr!("rust_settings.mixer_device_off"),
            _ if d.default => tr!("rust_settings.mixer_device_in_use"),
            _ => return row,
        };
        Row::Hint(Box::new(row), hint.into())
    }));
}

pub(super) fn rows() -> Vec<Row> {
    let [outputs, inputs] = [false, true].map(|mic| offered(endpoints(mic).unwrap_or_default()));
    let mut rows = vec![
        ch_h::<44>(tr!("rust_settings.mixer_first_page"), tr!("rust_settings.mixer_first_page_hint")),
    ];
    if orders_now().0.len() > 1 { rows.push(ch_h::<45>(tr!("rust_settings.mixer_order"), tr!("rust_settings.mixer_order_hint"))); }
    rows.extend([
        sw_h::<129>(tr!("rust_settings.mixer_short_names"), tr!("rust_settings.mixer_short_names_hint")),
        sw_h::<128>(tr!("rust_settings.mixer_show_hidden"), tr!("rust_settings.mixer_show_hidden_hint")),
    ]);
    device_rows(tr!("rust_settings.mixer_output_devices"), &outputs, &mut rows);
    device_rows(tr!("rust_settings.mixer_input_devices"), &inputs, &mut rows);
    DEVICES.set(outputs.into_iter().chain(inputs).collect());
    rows
}

/// The same rows on the Sound page, where people look for them too. They are the bar's: none without it.
pub(crate) fn sound_rows(bar: bool) -> Vec<Row> {
    if !bar { return vec![]; }
    let mut all = vec![Row::Header(tr!("rust_settings.mixer").into())];
    all.extend(rows());
    all
}

/// The first pages by their names, in the order of `parts::FIRST_PAGES`, and the place of the chosen one.
pub(super) fn first_pages() -> (Vec<String>, Option<usize>) {
    let names = [
        tr!("rust_settings.mixer_compact"), tr!("rust_settings.mixer_main_volume"), tr!("rust_settings.mixer_outputs"),
        tr!("rust_settings.mixer_inputs"), tr!("rust_settings.mixer_outputs_and_inputs"),
    ];
    const _: () = assert!(parts::FIRST_PAGES.len() == 5);
    (names.map(String::from).into(), Some(parts::first_page_at(super::read_opt(parts::FIRST_PAGE_FILE))))
}

/// The number for the file of the first page at place `i` of the list.
pub(super) fn first_page_value(i: usize) -> u32 { parts::FIRST_PAGES.get(i).copied().unwrap_or(0) }

/// The orders of the first page's parts that `first_page` has a use for, as they are written to the file, and the place of `n`.
fn orders(first_page: u32, n: u32) -> (Vec<(u32, String)>, usize) {
    let (list, at) = parts::offered(parts::first_page(first_page), n);
    let name = |p: &Part| match p {
        Part::Outputs => tr!("rust_settings.mixer_outputs"),
        Part::Inputs => tr!("rust_settings.mixer_inputs"),
        Part::Apps => tr!("rust_settings.mixer_apps"),
    };
    (list.iter().map(|(n, parts)| (*n, parts.iter().map(name).collect::<Vec<_>>().join(" → "))).collect(), at)
}

fn orders_now() -> (Vec<(u32, String)>, usize) { orders(super::read_opt(parts::FIRST_PAGE_FILE), super::read_opt(parts::FILE)) }

pub(super) fn order_names() -> (Vec<String>, Option<usize>) {
    let (list, at) = orders_now();
    (list.into_iter().map(|o| o.1).collect(), Some(at))
}

/// The number for the file of the order at place `i` of the list.
pub(super) fn order_value(i: usize) -> u32 { orders_now().0.get(i).map_or(0, |o| o.0) }

/// The list of a device's row: shown, hidden, and the way to another name.
pub(crate) fn choices(k: u64) -> Option<(Vec<String>, Option<usize>)> {
    let d = device(k)?;
    let list = vec![tr!("rust_settings.mixer_shown").into(), tr!("rust_settings.mixer_hidden").into(), tr!("rust_settings.mixer_rename").into()];
    Some((list, Some(is_hidden(&d.id) as usize)))
}

pub(crate) fn text(k: u64) -> String {
    choices(k).and_then(|(mut list, at)| Some(list.swap_remove(at?))).unwrap_or_default()
}

pub(crate) unsafe fn choose(hwnd: HWND, k: u64, i: usize) {
    let Some(d) = device(k) else { return };
    if i == 2 {
        match name::get(&d.id) {
            Some(old) => unsafe { open_prompt(hwnd, Prompt::DeviceName(d.id, d.name, old)) },
            None => APP.with_borrow_mut(|a| a.msg = Some(tr!("rust_settings.mixer_rename_failed").into())),
        }
    } else if let Some(dir) = appdata_dir() {
        set_hidden_in(&dir, &d.id, i == 1);
        reload_topbar(0);
    }
}

/// Gives the device the name from the prompt. `Err`: what is wrong with it.
pub(crate) fn rename(id: &str, old: &str, new: &str) -> Result<(), String> {
    let new = new.trim();
    if !name::valid(new) { return Err(tr!("rust_settings.mixer_name_invalid").into()); }
    if name::rename(id, old, new) { Ok(()) } else { Err(tr!("rust_settings.mixer_rename_failed").into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, state: EndpointState, default: bool) -> Endpoint {
        Endpoint { id: id.into(), name: id.to_uppercase(), state, default }
    }

    #[test]
    fn hiding_a_device_writes_the_list_of_the_bar_and_the_last_one_removes_it() {
        let dir = std::env::temp_dir().join(format!("rs-mixer-hidden-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for id in ["{a}", "{b}", "{A}"] { set_hidden_in(&dir, id, true); }
        assert_eq!(hidden_in(&dir), ["{b}", "{A}"]);
        set_hidden_in(&dir, "{B}", false);
        set_hidden_in(&dir, "{a}", false);
        assert!(!dir.join(hidden::FILE).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_device_has_its_own_row_with_the_one_in_use_first() {
        use EndpointState::*;
        let list = offered(vec![dev("c", Disabled, false), dev("b", Active, false), dev("gone", Unplugged, false), dev("x", Active, true), dev("a", Active, false)]);
        assert_eq!(list.iter().map(|d| &*d.id).collect::<Vec<_>>(), ["x", "a", "b", "c"]);
        let mut rows = vec![];
        device_rows("Outputs", &[], &mut rows);
        assert!(rows.is_empty()); // no device, no heading
        device_rows("Outputs", &list, &mut rows);
        let keys: std::collections::HashSet<u64> = rows.iter().filter_map(|r| match r {
            Row::Hint(inner, _) => match &**inner { Row::Cycle(_, _, Op::MixerDev(k)) => Some(*k), _ => None },
            Row::Cycle(_, _, Op::MixerDev(k)) => Some(*k),
            _ => None,
        }).collect();
        assert_eq!((rows.len(), keys.len()), (5, 4));
        assert!(matches!(&rows[1], Row::Hint(..)) && matches!(&rows[2], Row::Cycle(..)) && matches!(&rows[4], Row::Hint(..)));
    }

    #[test]
    fn the_sound_page_has_every_row_of_the_card_while_the_bar_is_installed() {
        assert!(sound_rows(false).is_empty());
        let (card, sound) = (rows(), sound_rows(true));
        assert!(matches!(&sound[0], Row::Header(h) if h == tr!("rust_settings.mixer")));
        let labels = |l: &[Row]| l.iter().map(|r| find::label(r).unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(labels(&sound[1..]), labels(&card));
    }

    #[test]
    fn the_orders_follow_what_the_first_page_lists() {
        let names = |page, n| { let (list, at) = orders(page, n); (list.len(), list[at].1.clone(), list[at].0) };
        let [outputs, inputs, apps] = [tr!("rust_settings.mixer_outputs"), tr!("rust_settings.mixer_inputs"), tr!("rust_settings.mixer_apps")];
        assert_eq!(names(0, 0), (2, format!("{outputs} → {apps}"), 0));
        assert_eq!(names(1, 5), (2, format!("{apps} → {outputs}"), 3));
        assert_eq!(names(2, 5), (6, format!("{apps} → {inputs} → {outputs}"), 5));
        assert_eq!(names(3, 0), (2, format!("{inputs} → {apps}"), 0));
        assert_eq!(names(4, 5), (1, apps.to_string(), 0)); // nothing to put in order: no row for it
    }

    #[test]
    fn a_name_of_spaces_is_refused_before_windows_is_asked() {
        for bad in ["", "   ", "a\nb"] { assert!(rename("{none}", "Old", bad).is_err()); }
    }
}
