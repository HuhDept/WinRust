//! The devices' names as the panel writes them. Windows puts the hardware after the name: "Headphones (A20 X)". With
//! topbar-mixer-short-names.txt only the name is left, which is the part that can be changed.
use super::*;
use winrust_common::audio::Endpoint;

fn short(full: &str) -> &str {
    let Some(rest) = full.strip_suffix(')') else { return full };
    let mut open = 1; // the hardware may have brackets too: "Speakers (Realtek(R) Audio)"
    for (i, c) in rest.char_indices().rev() {
        match c { ')' => open += 1, '(' => open -= 1, _ => continue }
        if open == 0 {
            let name = rest[..i].trim_end();
            let whole = !name.is_empty() && name.matches('(').count() == name.matches(')').count();
            return if whole { name } else { full };
        }
    }
    full
}

/// Two devices that would read the same keep their whole names.
fn short_among<'a>(d: &'a Endpoint, list: &[Endpoint]) -> &'a str {
    let name = short(&d.name);
    if d.id.is_empty() || list.iter().any(|o| o.id != d.id && short(&o.name) == name) { &d.name } else { name }
}

fn on() -> bool { crate::opt(Opt::MixerShortNames) != 0 }

/// The name for the row of a device that stands in `list`.
pub(in crate::fly) fn in_list<'a>(d: &'a Endpoint, list: &[Endpoint]) -> &'a str {
    if on() { short_among(d, list) } else { &d.name }
}

/// The name of the output in use on the row that leads to the others.
pub(in crate::fly) fn alone(name: &str) -> &str {
    if on() { short(name) } else { name }
}

#[test]
fn a_short_name_has_no_hardware_and_stays_distinct() {
    for (full, want) in [("Headphones (A20 X)", "Headphones"), ("Speakers (Realtek(R) Audio)", "Speakers"), ("Mic (left) (2- USB Audio)", "Mic (left)"),
        ("2. USB (Dock)", "2. USB"), ("TV", "TV"), ("(A20 X)", "(A20 X)"), ("Speakers (Dock (2)", "Speakers (Dock (2)"), ("odd)", "odd)"), ("", "")] {
        assert_eq!(short(full), want);
    }
    let dev = |id: &str, name: &str| Endpoint { id: id.into(), name: name.into(), default: false, state: winrust_common::audio::EndpointState::Active };
    let list = [dev("a", "Headphones (A20 X)"), dev("b", "Headphones (Dock)"), dev("c", "Speakers (Dock)"), dev("", "System (default)")];
    assert_eq!(list.each_ref().map(|d| short_among(d, &list)), ["Headphones (A20 X)", "Headphones (Dock)", "Speakers", "System (default)"]);
    assert_eq!(in_list(&list[2], &list), "Speakers (Dock)"); // off by default
}
