//! The right-click menu of the sound devices, drawn and driven like the one of the Wi-Fi panel (`CTX`).
//! A device is identified by its Windows endpoint ID, never by its label or its index.
use super::*;
use devices::{LAST, LIST, PAGE, Page};
use winrust_common::{audio::Endpoint, launch as system};

const RENAME: u8 = CTX_SOUND;
const PROPERTIES: u8 = CTX_SOUND + 1;
const HIDE: u8 = CTX_SOUND + 2;
const SHOW: u8 = CTX_SOUND + 3;
const REVEAL: u8 = CTX_SOUND + 4;
const OUTPUTS: u8 = CTX_SOUND + 5;
const INPUTS: u8 = CTX_SOUND + 6;

fn at_row(x: i32, y: i32) -> Option<Endpoint> {
    if !matches!(PAGE.get(), Page::Output | Page::Input) { return None; }
    let m = current_metrics();
    let scroll = clamp_scroll(MIXER_SCROLL.get(), m.max_scroll);
    let right = layout::MIXER_W - if m.max_scroll > 0 { 26 } else { 22 };
    if x < sc(22) || x >= sc(right) || y < sc(apps_card_top()) || y >= sc(apps_card_top() + m.apps_h) { return None; }
    LIST.with_borrow(|list| list.rows.iter().enumerate().find_map(|(i, d)| {
        let (t, b) = app_row_y(i, scroll);
        (y >= sc(t) && y < sc(b) && !d.id.is_empty()).then(|| d.clone())
    }))
}

/// The device under the pointer: a row of the page, or one of the devices the first page lists.
fn at(x: i32, y: i32) -> Option<Endpoint> {
    at_row(x, y).or_else(|| {
        let key = mixer_rects().into_iter().find_map(|(rc, a)| match a {
            Act::MixerDevice(id) if x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom => Some(id),
            _ => None,
        })?;
        LAST.with_borrow(|l| l.iter().flatten().find(|d| devices::key(d) == key).cloned())
    })
}

/// The icon before an item, none for the Wi-Fi menu's.
pub(in crate::fly) fn glyph(item: u8) -> Option<&'static str> {
    Some(match item {
        RENAME => "\u{E8AC}",
        PROPERTIES => "\u{E946}",
        HIDE => "\u{ED1A}",
        SHOW => "\u{E7B3}",
        OUTPUTS => "\u{E7F5}",
        INPUTS => "\u{E720}",
        REVEAL => if hidden::revealed() { "\u{ED1A}" } else { "\u{E7B3}" },
        _ => return None,
    })
}

/// The menu's width, logical px: the item about the hidden devices is a long one.
pub(in crate::fly) fn width(items: &[(String, u8)]) -> i32 {
    if items.iter().any(|i| i.1 == REVEAL) { 300 } else { 196 }
}

fn device(id: &str) -> Option<Endpoint> {
    if id.is_empty() { return None; }
    LIST.with_borrow(|l| l.rows.iter().find(|d| d.id == id).cloned())
        .or_else(|| LAST.with_borrow(|l| l.iter().flatten().find(|d| d.id == id).cloned()))
}

/// The hidden devices of the lists the panel shows now.
fn hidden_here() -> usize {
    let (page, first) = (devices::slot(PAGE.get()), first::lists());
    LAST.with_borrow(|l| (0..2).filter(|&i| page == Some(i) || first[i])
        .map(|i| l[i].iter().filter(|d| hidden::is(d)).count()).sum())
}

/// The menu for the device with this ID, or for the panel beside the devices ("").
pub(in crate::fly) fn items(id: &str) -> Vec<(String, u8)> {
    let mut v: Vec<(String, u8)> = Vec::new();
    let dev = device(id);
    if let Some(d) = &dev {
        v.push((labels::rename().into(), RENAME));
        if hidden::is(d) { v.push((labels::show().into(), SHOW)); }
        else if !d.default { v.push((labels::hide().into(), HIDE)); } // the device in use is always listed
        v.push((labels::properties().into(), PROPERTIES));
    }
    // devices without a tab: the whole list, where they are switched off and on
    let input = dev.map(|d| LAST.with_borrow(|l| l[1].iter().any(|o| o.id == d.id)));
    for (page, is_input, label, item) in [(Page::Output, false, labels::all_outputs(), OUTPUTS), (Page::Input, true, labels::all_inputs(), INPUTS)] {
        if input.is_none_or(|i| i == is_input) && PAGE.get() != page && parts::untabbed(page) { v.push((label.into(), item)); }
    }
    let n = hidden_here();
    if n > 0 { v.push((if hidden::revealed() { labels::leave_hidden_out().into() } else { labels::show_hidden(n) }, REVEAL)); }
    v
}

fn properties_arg(id: &str) -> Option<String> {
    // ms-mmsys uses commas between fields. Pass only the single Core Audio ID as data.
    (id.starts_with('{') && id.ends_with('}') && id.bytes().all(|b| b.is_ascii_hexdigit() || b"{}.-".contains(&b)))
        .then(|| format!("ms-mmsys:,{id},general"))
}

fn properties(id: &str) -> bool {
    let Some(arg) = properties_arg(id) else { return false };
    let host = system::system_program("rundll32.exe");
    let control = format!("{},Control_RunDLL", system::system_program("shell32.dll"));
    let sound = system::system_program("mmsys.cpl");
    system::executable_args(std::path::Path::new(&host), &[&control, &sound, &arg])
}

/// The menu key: the menu of the row the keyboard is on.
pub(in crate::fly) unsafe fn keyboard(hw: HWND) {
    let Some(on @ (Act::Endpoint(..) | Act::MixerDevice(_))) = OVER.get() else { return };
    if let Some((rc, _)) = mixer_rects().into_iter().find(|(_, a)| *a == on) {
        show(hw, (rc.left + rc.right) / 2, (rc.top + rc.bottom) / 2);
    }
}

pub(in crate::fly) unsafe fn show(hw: HWND, x: i32, y: i32) {
    let id = at(x, y).map_or_else(String::new, |d| d.id);
    devices::CONFIRM.set(None);
    OVER.set(None);
    if items(&id).is_empty() { CTX.set(None); } else { place_ctx(Kind::Mixer, id, std::mem::zeroed(), x, y); }
    InvalidateRect(hw, null(), 0);
}

pub(super) unsafe fn run(item: u8) {
    let Some((id, _, x, y, _)) = CTX.take() else { return };
    let Some(what) = items(&id).get(item as usize).map(|i| i.1) else { return };
    OVER.set(None);
    if matches!(what, OUTPUTS | INPUTS) { return devices::switch(if what == INPUTS { Page::Input } else { Page::Output }); }
    if matches!(what, HIDE | SHOW | REVEAL) {
        if what == REVEAL { hidden::reveal(); } else { hidden::set(&id, what == HIDE); }
        return devices::relist();
    }
    let Some(dev) = device(&id) else { return };
    let mut pt = POINT { x, y };
    ClientToScreen(FH.get(), &mut pt);
    let launched = if what == PROPERTIES { properties(&dev.id) } else {
        crate::shared::spawn(move || {
            let _com = audio::ComGuard::enter();
            if !rename::ask(&dev, pt) {
                let yes = MessageBoxW(null_mut(), wide(labels::rename_failed()).as_ptr(), wide(&dev.name).as_ptr(),
                    MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND);
                if yes == IDYES { properties(&dev.id); }
            }
        })
    };
    if !launched { devices::fail(); }
    // Standalone previews exit when the flyout closes. Keep the dialog's worker alive there.
    else if !PREVIEW.load(Relaxed) { close(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::audio::EndpointState::*;

    #[test]
    fn property_sheet_targets_one_endpoint_and_no_other_parameters() {
        for flow in ["0", "1"] {
            let id = format!("{{0.0.{flow}.00000000}}.{{12345678-1234-4567-abcd-0123456789AB}}");
            assert_eq!(properties_arg(&id), Some(format!("ms-mmsys:,{id},general")));
        }
        for bad in ["", "Default", "{a},general,{b}", "{x}", "{1\0}", "{a b}", "{b\"}"] { assert_eq!(properties_arg(bad), None); }
    }

    #[test]
    fn whole_device_row_opens_menu_even_without_a_left_click_action() {
        devices::reset();
        let rows = [Active, Disabled, Unplugged, Missing, Active, Active, Active].into_iter().enumerate()
            .map(|(i, state)| Endpoint { id: i.to_string(), name: "USB".into(), state, default: false }).collect();
        LIST.set(devices::Snapshot { rows, failed: false });
        for page in [Page::Output, Page::Input] {
            PAGE.set(page);
            MIXER_SCROLL.set(38);
            for i in 0..4 {
                let (t, b) = app_row_y(i, 38);
                for x in [25, 70, 310] {
                    assert_eq!(at(sc(x), sc((t.max(apps_card_top()) + b) / 2)).unwrap().id, i.to_string());
                }
            }
            assert!(at(sc(40), sc(apps_card_top()) - 1).is_none());
            assert!(at(sc(40), sc(apps_card_top() + current_metrics().apps_h)).is_none());
            assert!(at(sc(344), sc(apps_card_top() + 20)).is_none());
        }
        for page in [Page::Apps, Page::Route(1)] {
            PAGE.set(page);
            assert!(at(sc(50), sc(apps_card_top() + 52)).is_none());
        }
        let what = |id: &str| items(id).into_iter().map(|i| i.1).collect::<Vec<_>>();
        assert_eq!(what("1"), [RENAME, HIDE, PROPERTIES]);
        assert!(what("").is_empty()); // beside the devices, with nothing hidden
        assert!(what("gone").is_empty()); // pulled out while the menu was open
        LIST.with_borrow_mut(|l| l.rows[1].default = true);
        assert_eq!(what("1"), [RENAME, PROPERTIES]);
        devices::reset();
        MIXER_SCROLL.set(0);
    }
}
