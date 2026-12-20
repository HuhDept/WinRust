//! The quick settings flyout of the network, volume and battery pills: radio tiles (Wi-Fi, Bluetooth, airplane
//! mode), the volume and brightness sliders, nearby Wi-Fi networks, and a way to Settings. Pure and tested; reading and
//! switching the system is in `radio.rs` and `modules::sys`.

use crate::flyout::{Metrics, frame, text};
use crate::layout::Bounds;
use crate::link::Link;
use crate::scene::{Action, Align, Font, Item, Paint, Scene, Weight};
use crate::status;

/// A radio tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    Wifi,
    Bluetooth,
    Airplane,
}

pub const WIFI_GLYPH: char = '\u{E701}';
pub const BLUETOOTH_GLYPH: char = '\u{E702}';
pub const AIRPLANE_GLYPH: char = '\u{E709}';
pub const BRIGHTNESS_GLYPH: char = '\u{E706}';
pub const SETTINGS_GLYPH: char = '\u{E713}';
pub const LOCK_GLYPH: char = '\u{E72E}';

/// The most networks listed.
pub const MAX_NETWORKS: usize = 6;

/// A Wi-Fi network in range, as the WLAN service reports it (one entry per network and adapter).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub ssid: String,
    /// Signal, 0..=100.
    pub quality: i32,
    pub connected: bool,
    pub secured: bool,
    /// The saved profile that connects to it; empty when there is none (a password is needed: Settings asks).
    pub profile: String,
    /// The adapter that sees it.
    pub iface: u128,
}

/// One network per name, the connected one first, then by signal; hidden networks (no name) left out. A duplicate
/// lends its saved profile to the entry kept.
pub fn rank_networks(mut all: Vec<Found>) -> Vec<Found> {
    all.retain(|n| !n.ssid.is_empty());
    all.sort_by(|a, b| b.connected.cmp(&a.connected).then(b.quality.cmp(&a.quality)));
    let mut out: Vec<Found> = Vec::new();
    for n in all {
        match out.iter_mut().find(|o| o.ssid == n.ssid) {
            Some(o) => {
                if o.profile.is_empty() && !n.profile.is_empty() {
                    o.profile = n.profile;
                    o.iface = n.iface;
                }
            }
            None => out.push(n),
        }
    }
    out.truncate(MAX_NETWORKS);
    out
}

/// The connection line at the top: its icon, a title (the Wi-Fi network's name, "Ethernet", "Not connected") and the
/// state after it ("Connected", "No internet").
#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    pub icon: (char, Paint),
    pub title: String,
    pub state: String,
}

/// The words of the connection line, in the user's language.
pub struct ConnectionWords<'a> {
    pub ethernet: &'a str,
    pub wifi: &'a str,
    pub offline: &'a str,
    pub connected: &'a str,
    pub no_internet: &'a str,
}

/// The connection line for `link`, titled with the connected Wi-Fi network's name when there is one.
pub fn connection(link: Option<Link>, ssid: Option<&str>, w: &ConnectionWords) -> Option<Connection> {
    let l = link?;
    let wifi_title = || ssid.filter(|s| !s.is_empty()).unwrap_or(w.wifi).to_string();
    let (title, state) = match l {
        Link::Wifi(_) => (wifi_title(), w.connected),
        Link::NoInternet(_) => (wifi_title(), w.no_internet),
        Link::Cable => (w.ethernet.to_string(), w.connected),
        Link::Offline => (w.offline.to_string(), ""),
    };
    Some(Connection { icon: status::network_icon(l), title, state: state.to_string() })
}

/// What the flyout shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QuickView {
    pub connection: Option<Connection>,
    /// The radios this PC has: tile, on, label.
    pub tiles: Vec<(Tile, bool, String)>,
    /// Percent and mute; None without an output device.
    pub volume: Option<(u32, bool)>,
    /// Percent; None without a panel whose brightness can be set (a desktop monitor).
    pub brightness: Option<u32>,
    pub networks: Vec<Found>,
    pub networks_title: String,
    pub connected_label: String,
    pub settings_label: String,
}

/// The value 0..=100 a slider whose track is `track` takes at the pointer's `x`.
pub fn slider_value(track: Bounds, x: f32) -> u32 {
    if track.w <= 0.0 {
        return 0;
    }
    (((x - track.x) / track.w).clamp(0.0, 1.0) * 100.0).round() as u32
}

/// Where airplane mode leaves each radio: on switches every radio off; off switches Wi-Fi and Bluetooth back on.
pub fn radio_after_airplane(airplane_on: bool) -> bool {
    !airplane_on
}

fn glyph(bounds: Bounds, g: char, size_px: f32, paint: Paint) -> Item {
    Item::Text { bounds, text: g.to_string(), font: Font::Icons, size_px, weight: Weight::Regular, align: Align::Center, paint }
}

/// A slider row's track, fill and knob. `dim` draws the fill muted (the sound is off).
fn slider(items: &mut Vec<Item>, track: Bounds, value: u32, dim: bool, s: f32) {
    let h = (4.0 * s).round().max(2.0);
    let y = (track.y + (track.h - h) / 2.0).round();
    let line = Bounds { x: track.x, y, w: track.w, h };
    items.push(Item::Fill { bounds: line, radius: h / 2.0, paint: Paint::Hover, alpha: 1.0 });
    let paint = if dim { Paint::Muted } else { Paint::Accent };
    let w = (track.w * value.min(100) as f32 / 100.0).round();
    if w > 0.0 {
        items.push(Item::Fill { bounds: Bounds { w: w.max(h), ..line }, radius: h / 2.0, paint, alpha: 1.0 });
    }
    items.push(Item::Circle { cx: track.x + w, cy: y + h / 2.0, r: (7.0 * s).round(), paint });
}

/// The flyout's picture. `hover` is the action under the pointer.
pub fn quick_scene(v: &QuickView, m: &Metrics, hover: Option<Action>) -> Scene {
    let s = m.scale;
    let pad = (14.0 * s).round();
    let width = (320.0 * s).round();
    let inner = width - 2.0 * pad;
    let gap = (8.0 * s).round();
    let section = (14.0 * s).round();
    let row_h = (34.0 * s).round();
    let r = (m.radius * 0.6).round();
    let small = (m.font_px * 0.9).round();
    let mut items = Vec::new();
    let mut hits = Vec::new();
    let mut y = pad;

    // The connection in use.
    if let Some(c) = &v.connection {
        let h = (40.0 * s).round();
        let b = Bounds { x: pad, y, w: inner, h };
        let a = Action::NetworkStatus;
        items.push(Item::Fill { bounds: b, radius: r, paint: if hover == Some(a) { Paint::Active } else { Paint::Hover }, alpha: 1.0 });
        let ib = Bounds { w: h, ..b };
        items.push(glyph(ib, c.icon.0, (m.font_px * 1.1).round(), c.icon.1));
        let state_w = (120.0 * s).round();
        let tb = Bounds { x: ib.right(), w: b.w - ib.w - state_w - gap, ..b };
        items.push(text(tb, &c.title, m.font_px, Weight::Bold, Align::Start, Paint::Primary));
        let sb = Bounds { x: b.right() - state_w - gap, w: state_w, ..b };
        let state_paint = if c.icon.1 == Paint::Danger { Paint::Danger } else { Paint::Muted };
        items.push(text(sb, &c.state, small, Weight::Regular, Align::End, state_paint));
        hits.push((b, a));
        y += h + gap;
    }

    // Radio tiles.
    if !v.tiles.is_empty() {
        let n = v.tiles.len() as f32;
        let tile_h = (60.0 * s).round();
        let tile_w = ((inner - gap * (n - 1.0)) / n).floor();
        for (i, (tile, on, label)) in v.tiles.iter().enumerate() {
            let b = Bounds { x: pad + i as f32 * (tile_w + gap), y, w: tile_w, h: tile_h };
            let hovered = hover == Some(Action::Tile(*tile));
            let fill = match (on, hovered) {
                (true, _) => Paint::Accent,
                (false, true) => Paint::Active,
                (false, false) => Paint::Hover,
            };
            items.push(Item::Fill { bounds: b, radius: r, paint: fill, alpha: if *on && hovered { 0.85 } else { 1.0 } });
            let ink = if *on { Paint::OnAccent } else { Paint::Primary };
            let g = match tile {
                Tile::Wifi => WIFI_GLYPH,
                Tile::Bluetooth => BLUETOOTH_GLYPH,
                Tile::Airplane => AIRPLANE_GLYPH,
            };
            items.push(glyph(Bounds { h: (tile_h * 0.55).round(), ..b }, g, (m.font_px * 1.2).round(), ink));
            let lb = Bounds { y: b.y + (tile_h * 0.5).round(), h: (tile_h * 0.45).round(), x: b.x + (4.0 * s).round(), w: b.w - (8.0 * s).round() };
            items.push(text(lb, label, small, Weight::Regular, Align::Center, ink));
            hits.push((b, Action::Tile(*tile)));
        }
        y += tile_h + section;
    }

    // Sliders: a button or glyph, the track, the percent.
    let pct_w = (44.0 * s).round();
    let slider_row = |items: &mut Vec<Item>, hits: &mut Vec<(Bounds, Action)>, y: f32, icon: (char, Paint), value: u32, dim: bool,
                          button: Option<Action>, act: Action| {
        let ib = Bounds { x: pad, y, w: row_h, h: row_h };
        if let Some(a) = button {
            if hover == Some(a) {
                items.push(Item::Fill { bounds: ib, radius: r, paint: Paint::Hover, alpha: 1.0 });
            }
            hits.push((ib, a));
        }
        items.push(glyph(ib, icon.0, m.font_px, icon.1));
        let knob = (7.0 * s).round();
        let tx = ib.right() + gap + knob;
        let track = Bounds { x: tx, y, w: (pad + inner - pct_w - gap - knob - tx).max(1.0), h: row_h };
        slider(items, track, value, dim, s);
        items.push(text(Bounds { x: pad + inner - pct_w, y, w: pct_w, h: row_h }, &status::percent_text(value), m.font_px, Weight::Regular,
            Align::End, Paint::Primary));
        // The whole row height grabs the knob; the value comes from x along the track.
        hits.push((Bounds { x: track.x - knob, w: track.w + 2.0 * knob, ..track }, act));
    };
    if let Some((level, muted)) = v.volume {
        slider_row(&mut items, &mut hits, y, status::volume_icon(Some(level), muted), level, muted, Some(Action::Mute), Action::VolumeSlider);
        y += row_h + gap;
    }
    if let Some(b) = v.brightness {
        slider_row(&mut items, &mut hits, y, (BRIGHTNESS_GLYPH, Paint::Primary), b, false, None, Action::BrightnessSlider);
        y += row_h + gap;
    }

    // Networks.
    if !v.networks.is_empty() {
        y += section - gap;
        let title_h = (22.0 * s).round();
        items.push(text(Bounds { x: pad, y, w: inner, h: title_h }, &v.networks_title, small, Weight::Bold, Align::Start, Paint::Muted));
        y += title_h;
        for (i, n) in v.networks.iter().enumerate() {
            let b = Bounds { x: pad, y, w: inner, h: row_h };
            if n.connected {
                items.push(Item::Fill { bounds: b, radius: r, paint: Paint::Active, alpha: 1.0 });
            } else if hover == Some(Action::Network(i)) {
                items.push(Item::Fill { bounds: b, radius: r, paint: Paint::Hover, alpha: 1.0 });
            }
            let ib = Bounds { w: row_h, ..b };
            items.push(glyph(ib, status::wifi_glyph(n.quality), m.font_px, if n.connected { Paint::Accent } else { Paint::Primary }));
            let right_w = (110.0 * s).round();
            let nb = Bounds { x: ib.right(), w: b.w - ib.w - right_w, ..b };
            items.push(text(nb, &n.ssid, m.font_px, if n.connected { Weight::Bold } else { Weight::Regular }, Align::Start, Paint::Primary));
            let rb = Bounds { x: b.right() - right_w - (8.0 * s).round(), w: right_w, ..b };
            if n.connected {
                items.push(text(rb, &v.connected_label, small, Weight::Regular, Align::End, Paint::Muted));
            } else if n.secured {
                items.push(Item::Text { bounds: rb, text: LOCK_GLYPH.to_string(), font: Font::Icons, size_px: small, weight: Weight::Regular,
                    align: Align::End, paint: Paint::Muted });
            }
            hits.push((b, Action::Network(i)));
            y += row_h;
        }
        y += gap;
    }

    // Settings.
    y += section - gap;
    let line = (s.round()).max(1.0);
    items.push(Item::Fill { bounds: Bounds { x: pad, y, w: inner, h: line }, radius: 0.0, paint: Paint::Border, alpha: 1.0 });
    y += gap;
    let b = Bounds { x: pad, y, w: inner, h: row_h };
    if hover == Some(Action::AllSettings) {
        items.push(Item::Fill { bounds: b, radius: r, paint: Paint::Hover, alpha: 1.0 });
    }
    items.push(glyph(Bounds { w: row_h, ..b }, SETTINGS_GLYPH, m.font_px, Paint::Primary));
    items.push(text(Bounds { x: b.x + row_h, w: b.w - row_h, ..b }, &v.settings_label, m.font_px, Weight::Regular, Align::Start, Paint::Primary));
    hits.push((b, Action::AllSettings));
    y += row_h + pad;

    let mut sc = Scene { width, height: y, ..Default::default() };
    frame(&mut sc, m);
    sc.items.extend(items);
    sc.hits = hits;
    sc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m() -> Metrics {
        Metrics { scale: 1.0, font_px: 14.0, radius: 10.0, border_px: 1.0 }
    }

    fn net(ssid: &str, quality: i32, connected: bool, profile: &str) -> Found {
        Found { ssid: ssid.into(), quality, connected, secured: true, profile: profile.into(), iface: 1 }
    }

    fn view() -> QuickView {
        QuickView {
            connection: Some(Connection { icon: ('\u{E839}', Paint::Primary), title: "Ethernet".into(), state: "Connected".into() }),
            tiles: vec![(Tile::Wifi, true, "Wi-Fi".into()), (Tile::Bluetooth, false, "Bluetooth".into()), (Tile::Airplane, false, "Airplane".into())],
            volume: Some((40, false)),
            brightness: Some(70),
            networks: vec![net("Home", 90, true, "Home"), net("Cafe", 40, false, "")],
            networks_title: "Wi-Fi networks".into(),
            connected_label: "Connected".into(),
            settings_label: "All settings".into(),
        }
    }

    #[test]
    fn networks_are_one_per_name_connected_first() {
        let ranked = rank_networks(vec![
            net("Cafe", 80, false, ""),
            net("", 99, false, ""),
            net("Home", 30, true, "Home"),
            net("Cafe", 50, false, "Cafe"),
            net("Office", 60, false, ""),
        ]);
        let names: Vec<&str> = ranked.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(names, ["Home", "Cafe", "Office"]);
        // the weaker duplicate lent its saved profile
        assert_eq!(ranked[1].profile, "Cafe");
        assert_eq!(ranked[1].quality, 80);
        let many: Vec<Found> = (0..20).map(|i| net(&format!("n{i}"), i, false, "")).collect();
        assert_eq!(rank_networks(many).len(), MAX_NETWORKS);
    }

    #[test]
    fn slider_value_follows_the_track() {
        let t = Bounds { x: 100.0, y: 0.0, w: 200.0, h: 30.0 };
        assert_eq!(slider_value(t, 100.0), 0);
        assert_eq!(slider_value(t, 200.0), 50);
        assert_eq!(slider_value(t, 300.0), 100);
        assert_eq!(slider_value(t, 50.0), 0);
        assert_eq!(slider_value(t, 900.0), 100);
        assert_eq!(slider_value(Bounds { w: 0.0, ..t }, 120.0), 0);
    }

    #[test]
    fn every_part_can_be_clicked() {
        let sc = quick_scene(&view(), &m(), None);
        let actions: Vec<Action> = sc.hits.iter().map(|(_, a)| *a).collect();
        for a in [
            Action::Tile(Tile::Wifi),
            Action::Tile(Tile::Bluetooth),
            Action::Tile(Tile::Airplane),
            Action::Mute,
            Action::VolumeSlider,
            Action::BrightnessSlider,
            Action::Network(0),
            Action::Network(1),
            Action::NetworkStatus,
            Action::AllSettings,
        ] {
            assert!(actions.contains(&a), "{a:?}");
        }
        for (b, _) in &sc.hits {
            assert!(b.x >= 0.0 && b.right() <= sc.width && b.bottom() <= sc.height, "{b:?}");
        }
        assert!(sc.texts().contains(&"Connected"));
        assert!(sc.texts().contains(&"40%"));
    }

    #[test]
    fn the_slider_hit_maps_back_to_its_value() {
        let sc = quick_scene(&view(), &m(), None);
        let (b, _) = sc.hits.iter().find(|(_, a)| *a == Action::VolumeSlider).unwrap();
        let knob = 7.0;
        let track = Bounds { x: b.x + knob, w: b.w - 2.0 * knob, ..*b };
        assert_eq!(slider_value(track, track.x + track.w * 0.4), 40);
    }

    #[test]
    fn missing_parts_are_left_out_and_the_height_shrinks() {
        let full = quick_scene(&view(), &m(), None);
        let bare = QuickView { connection: None, tiles: vec![], volume: None, brightness: None, networks: vec![], ..view() };
        let sc = quick_scene(&bare, &m(), None);
        assert!(sc.height < full.height);
        assert_eq!(sc.hits.len(), 1);
        assert_eq!(sc.hit(30.0, sc.height - 30.0), Some(Action::AllSettings));
    }

    #[test]
    fn an_on_tile_is_accent() {
        let sc = quick_scene(&view(), &m(), None);
        let fills: Vec<Paint> = sc.items.iter().filter_map(|i| match i {
            Item::Fill { paint, bounds, .. } if bounds.h == 60.0 => Some(*paint),
            _ => None,
        }).collect();
        assert_eq!(fills, [Paint::Accent, Paint::Hover, Paint::Hover]);
    }

    #[test]
    fn the_connection_line_names_the_network() {
        let w = ConnectionWords { ethernet: "Ethernet", wifi: "Wi-Fi", offline: "Not connected", connected: "Connected", no_internet: "No internet" };
        assert_eq!(connection(None, None, &w), None);
        let c = connection(Some(Link::Wifi(80)), Some("Home"), &w).unwrap();
        assert_eq!((c.title.as_str(), c.state.as_str()), ("Home", "Connected"));
        let c = connection(Some(Link::Wifi(80)), None, &w).unwrap();
        assert_eq!(c.title, "Wi-Fi");
        let c = connection(Some(Link::NoInternet(40)), Some("Cafe"), &w).unwrap();
        assert_eq!((c.state.as_str(), c.icon.1), ("No internet", Paint::Danger));
        let c = connection(Some(Link::Cable), Some("Home"), &w).unwrap();
        assert_eq!((c.title.as_str(), c.state.as_str()), ("Ethernet", "Connected"));
        assert_eq!(connection(Some(Link::Offline), None, &w).unwrap().title, "Not connected");
    }

    #[test]
    fn airplane_mode_switches_radios_the_other_way() {
        assert!(!radio_after_airplane(true));
        assert!(radio_after_airplane(false));
    }
}
