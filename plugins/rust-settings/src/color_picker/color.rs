//! Windows COLORREF stores red in the low byte. The UI always shows #RRGGBB.
use crate::rgb;

#[derive(Clone, Copy, Default)]
pub(super) struct Hsv {
    pub hue: f32,
    pub sat: f32,
    pub value: f32,
}

pub(super) fn parse_hex(text: &str) -> Option<u32> {
    let raw = text.strip_prefix('#').unwrap_or(text);
    if raw.len() != 6 || !raw.bytes().all(|c| c.is_ascii_hexdigit()) { return None; }
    Some(u32::from_str_radix(raw,16).ok()?.swap_bytes() >> 8)
}

impl Hsv {
    pub fn from_color(c: u32, old_hue: f32) -> Self {
        let [r,g,b] = [0,8,16].map(|n| ((c>>n)&255) as f32/255.0);
        let v = r.max(g).max(b);
        let d = v-r.min(g).min(b);
        let hue = if d == 0.0 { old_hue } else if v == r { ((g-b)/d).rem_euclid(6.0)/6.0 }
            else if v == g { (2.0+(b-r)/d)/6.0 } else { (4.0+(r-g)/d)/6.0 };
        Self { hue, sat: if v == 0.0 { 0.0 } else { d/v }, value: v }
    }
    pub fn color(self) -> u32 {
        let channel = |n: f32| {
            let k = (n+6.0*self.hue)%6.0;
            let c = self.value*(1.0-self.sat*k.min(4.0-k).clamp(0.0,1.0));
            (255.0*c).round() as u8
        };
        rgb(channel(5.0),channel(3.0),channel(1.0))
    }
}

#[test]
fn typed_colors_and_spectrum_use_the_same_channel_order() {
    assert_eq!(parse_hex("#d2173E"),Some(rgb(210,23,62)));
    assert_eq!(parse_hex("0000ff"),Some(rgb(0,0,255)));
    for s in ["", "##00000", "abcd", "+12345", "#00000x", "💚ff"] { assert_eq!(parse_hex(s),None); }
    for c in (0..=0xffffff).step_by(251).chain([0xffffff, 0xff, 0xff00, 0xff0000, 0x777777]) {
        assert_eq!(Hsv::from_color(c, 0.65).color(),c);
    }
    assert_eq!(Hsv::from_color(0, 0.4).hue,0.4);
}
