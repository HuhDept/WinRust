//! A `widget` block's result as its line in widgets.txt: a text as before, or a drawing the bar paints,
//! `#{ draw: [ #{ graph: [..], color: "#30D158" }, "34%", #{ meter: 47 }, #{ ring: 60 }, #{ battery: 72, charging: true }, #{ icon: "cloud" } ], color: "#FFD60A" }`
//! (the parts: `winrust_common::mods::parts`).

use super::Script;
use rhai::{Array, Dynamic, Map};
use winrust_common::mods::{
    MAX_WIDGET_CHARS,
    parts::{Icon, Part, Placement, Styled, encode_styled_placed, parse_color},
};

fn num(d: &Dynamic) -> Option<f64> {
    d.as_float().ok().or_else(|| d.as_int().ok().map(|i| i as f64))
}

fn color_of(m: &Map) -> Option<u32> {
    m.get("color").and_then(|v| parse_color(&v.to_string()))
}

/// One element of `draw`: a text, or a map with one of the part keys and optional `color`. Anything else is left out.
fn part(d: Dynamic, default_color: Option<u32>) -> Option<Styled> {
    let Some(m) = d.clone().try_cast::<Map>() else {
        return (!d.is_unit()).then(|| Styled::colored(Part::Text(d.to_string()), default_color));
    };
    let color = color_of(&m).or(default_color);
    let get = |k: &str| m.get(k);
    let p = if let Some(v) = get("graph") {
        v.clone().try_cast::<Array>().map(|a| Part::graph(a.iter().filter_map(num)))
    } else if let Some(v) = get("meter") {
        num(v).map(Part::meter)
    } else if let Some(v) = get("ring") {
        num(v).map(Part::ring)
    } else if let Some(v) = get("battery") {
        let charging = get("charging").and_then(|c| c.as_bool().ok()).unwrap_or(false);
        num(v).map(|v| Part::battery(v, charging))
    } else if let Some(v) = get("icon") {
        Icon::from_name(&v.to_string()).map(Part::Icon)
    } else {
        get("text").map(|v| Part::Text(v.to_string()))
    }?;
    Some(Styled::colored(p, color))
}

/// The line the bar shows for a widget's result `v`.
pub fn widget_line(v: Dynamic) -> String {
    if let Some(map) = v.clone().try_cast::<Map>() {
        if let Some(draw) = map.get("draw").and_then(|d| d.clone().try_cast::<Array>()) {
            let default_color = color_of(&map);
            let place = map.get("show").map(|s| Placement::parse(&s.to_string())).unwrap_or(Placement::All);
            let parts: Vec<Styled> = draw.into_iter().filter_map(|item| part(item, default_color)).collect();
            return encode_styled_placed(&parts, MAX_WIDGET_CHARS, place);
        }
    }
    Script::rows(v).into_iter().next().map(|r| r.0).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::mods::parts::{decode, decode_styled};

    fn eval(src: &str) -> Dynamic {
        rhai::Engine::new().eval::<Dynamic>(src).unwrap()
    }

    #[test]
    fn a_draw_map_becomes_its_parts() {
        let line = widget_line(eval(r#"#{ draw: [ #{ graph: [10, 50.4, 200] }, "34%", #{ meter: 47 }, #{ ring: 60.0 }, #{ battery: 72, charging: true }, #{ icon: "cloud" }, #{ text: "t" } ] }"#));
        assert_eq!(decode(&line), Some(vec![Part::Graph(vec![10, 50, 100]), Part::Text("34%".into()), Part::Meter(47), Part::Ring(60), Part::Battery(72, true), Part::Icon(Icon::Cloud), Part::Text("t".into())]));
    }

    #[test]
    fn pill_and_part_colors_encode_cleanly() {
        let line = widget_line(eval(r##"#{ draw: [ #{ ring: 65 }, #{ text: "GPU 65%", color: "#FF9F0A" }, "ok" ], color: "#30D158" }"##));
        assert_eq!(
            decode_styled(&line),
            Some(vec![
                Styled::colored(Part::Ring(65), Some(0x30D158)),
                Styled::colored(Part::Text("GPU 65%".into()), Some(0xFF9F0A)),
                Styled::colored(Part::Text("ok".into()), Some(0x30D158)),
            ])
        );
    }

    #[test]
    fn unknown_parts_are_left_out_and_text_stays_text() {
        let line = widget_line(eval(r#"#{ draw: [ #{ icon: "unicorn" }, #{ shape: 1 }, (), #{ meter: "x" }, "ok" ] }"#));
        assert_eq!(decode(&line), Some(vec![Part::Text("ok".into())]));
        assert_eq!(widget_line(eval(r#""CPU 5%""#)), "CPU 5%");
        assert_eq!(widget_line(eval(r#"#{ draw: [] }"#)), "");
    }

    #[test]
    fn placement_field_encodes_target_surface() {
        let line = widget_line(eval(r##"#{ draw: [ "GPU 10%" ], color: "#30D158", show: "bar+mini" }"##));
        assert_eq!(winrust_common::mods::parts::decode_placement(&line), Placement::BarMini);
        assert_eq!(decode_styled(&line), Some(vec![Styled::colored(Part::Text("GPU 10%".into()), Some(0x30D158))]));
    }
}
