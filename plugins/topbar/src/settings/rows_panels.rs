//! Bar settings rows for simultaneous extra panels on other edges of the main bar's monitor (#4243).

use super::*;
use crate::panels::{self, MAX_EXTRA_PANELS, Panel};
use crate::workarea::Edge;

fn edge_to_side(edge: Edge) -> i18n::style::Side {
    match edge {
        Edge::Bottom => i18n::style::Side::Bottom,
        Edge::Top => i18n::style::Side::Top,
        Edge::Left => i18n::style::Side::Left,
        Edge::Right => i18n::style::Side::Right,
    }
}

fn update_panel(idx: usize, edit: impl FnOnce(&mut Panel)) {
    let mut list = panels::list();
    if let Some(p) = list.get_mut(idx) {
        edit(p);
        panels::save(&list);
        unsafe {
            second::invalidate();
            relook(true);
        }
    }
}

pub(super) unsafe fn rows() -> Vec<Row> {
    let mut out = vec![
        head(tr!("topbar.extra_panels")),
        Row::new(
            tr!("topbar.additional_panels_on_other_edges_of_this"),
            Kind::Note,
            |_| {},
        ),
    ];

    let list = panels::list();
    let main_edge = second::current_edge();
    let edge_opts: Vec<(Edge, String)> = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom]
        .into_iter()
        .map(|e| (e, side_name(edge_to_side(e)).to_string()))
        .collect();

    for (idx, panel) in list.iter().copied().enumerate() {
        let num = idx + 1;
        let edge_label = trf!("topbar.panel_edge", num);
        let edge_row = choice(&edge_label, &edge_opts, panel.edge, move |new_edge| {
            let mut cur = panels::list();
            if cur.iter().enumerate().any(|(i, p)| i != idx && p.edge == new_edge) {
                return;
            }
            if let Some(p) = cur.get_mut(idx) {
                p.edge = new_edge;
                panels::save(&cur);
                unsafe {
                    second::invalidate();
                    relook(true);
                }
            }
        });
        out.push(edge_row);
        if panel.edge == main_edge {
            out.push(Row::new(
                tr!("topbar.matches_the_main_bar_pick_another_edge"),
                Kind::Note,
                |_| {},
            ));
        }

        let enabled_label = trf!("topbar.panel_enabled", num);
        out.push(toggle(enabled_label, panel.enabled, move || update_panel(idx, |p| p.enabled = !p.enabled)));

        if panel.enabled {
            let m = panel.modules;
            let prefix = trf!("topbar.panel", num);
            let mod_label = |name: &str| format!("{prefix} · {name}");
            out.push(toggle(mod_label(tr!("topbar.start_button_2")), m.start, move || update_panel(idx, |p| p.modules.start = !p.modules.start)));
            out.push(toggle(mod_label(tr!("topbar.pinned_apps")), m.pins, move || update_panel(idx, |p| p.modules.pins = !p.modules.pins)));
            out.push(toggle(mod_label(tr!("topbar.open_windows")), m.windows, move || update_panel(idx, |p| p.modules.windows = !p.modules.windows)));
            out.push(toggle(mod_label(tr!("topbar.search_5")), m.search, move || update_panel(idx, |p| p.modules.search = !p.modules.search)));
            out.push(toggle(mod_label(tr!("topbar.tray_and_system_icons")), m.tray, move || update_panel(idx, |p| p.modules.tray = !p.modules.tray)));
            out.push(toggle(mod_label(tr!("topbar.clock")), m.clock, move || update_panel(idx, |p| p.modules.clock = !p.modules.clock)));
            if !panel.edge.is_vert() {
                out.push(toggle(mod_label(tr!("topbar.widgets_2")), m.widgets, move || update_panel(idx, |p| p.modules.widgets = !p.modules.widgets)));
            }
        }

        let remove_label = trf!("topbar.remove_panel", num);
        out.push(Row::new(remove_label, Kind::Danger, move |_| {
            let mut cur = panels::list();
            if idx < cur.len() {
                cur.remove(idx);
                panels::save(&cur);
                unsafe {
                    second::invalidate();
                    relook(true);
                }
            }
        }));
    }

    if list.len() < MAX_EXTRA_PANELS && panels::next_free_edge(&list, main_edge).is_some() {
        out.push(Row::new(
            tr!("topbar.add_extra_panel"),
            Kind::Action,
            move |_| {
                let mut cur = panels::list();
                if let Some(edge) = panels::next_free_edge(&cur, second::current_edge()) {
                    cur.push(Panel::new(edge));
                    panels::save(&cur);
                    unsafe {
                        second::invalidate();
                        relook(true);
                    }
                }
            },
        ));
    }
    out
}
