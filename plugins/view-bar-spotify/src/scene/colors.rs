//! Mistura, contraste e paleta derivada da cor da capa.
use crate::{gfx::WHITE, theme::Rgb};

pub(super) const BLACK: Rgb = Rgb(0, 0, 0);
pub(super) const PURPLE: Rgb = Rgb(0xA9, 0x28, 0xFF);

pub(super) fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb { let m = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t) as u8; Rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2)) }
pub(super) fn f4(c: Rgb) -> [f32; 4] { [c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0, 1.0] }

/// Mais viva: a media da capa costuma sair apagada para uma tela inteira.
pub(super) fn vivid(c: Rgb) -> Rgb {
    let g = (c.0 as f64 + c.1 as f64 + c.2 as f64) / 3.0;
    let v = |v: u8| (g + (v as f64 - g) * 1.45).clamp(0.0, 255.0) as u8;
    Rgb(v(c.0), v(c.1), v(c.2))
}

/// Cor de contraste: a mesma vivacidade, do outro lado do circulo de cores.
pub(super) fn opposite(c: Rgb) -> Rgb {
    let (r, g, b) = (c.0 as f64, c.1 as f64, c.2 as f64);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 { 0.0 } else if max == r { ((g - b) / d + 6.0) % 6.0 } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    let h = (h + 2.6) % 6.0;
    let f = |n: f64| { let k = (n + h) % 6.0; (255.0 * (1.0 - 0.86 * k.min(4.0 - k).clamp(0.0, 1.0))) as u8 };
    Rgb(f(5.0), f(3.0), f(1.0))
}

#[derive(Clone, Copy, Default)]
pub(super) struct Colors { pub(super) a: Rgb, pub(super) m: Rgb, pub(super) d: Rgb, pub(super) edge: Rgb, pub(super) hill: Rgb, pub(super) warm: Rgb }
impl Colors {
    /// A partir de uma so: viva, media e escura.
    pub(super) fn of(a: Rgb) -> Colors {
        let (m, d) = (mix(a, Rgb(8, 6, 20), 0.58), mix(a, Rgb(6, 5, 14), 0.91));
        Colors { a, m, d, edge: mix(a, WHITE, 0.35), hill: mix(d, m, 0.45), warm: opposite(a) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_endpoints_and_midpoint() {
        assert_eq!(mix(Rgb(0, 0, 0), Rgb(100, 200, 50), 0.0), Rgb(0, 0, 0));
        assert_eq!(mix(Rgb(0, 0, 0), Rgb(100, 200, 50), 1.0), Rgb(100, 200, 50));
        assert_eq!(mix(Rgb(0, 0, 0), Rgb(100, 200, 50), 0.5), Rgb(50, 100, 25));
    }

    #[test]
    fn f4_normalizes_rgb_with_opaque_alpha() {
        assert_eq!(f4(Rgb(0, 255, 0)), [0.0, 1.0, 0.0, 1.0]);
    }

    #[test]
    fn vivid_boosts_saturation_and_preserves_gray() {
        assert_eq!(vivid(Rgb(120, 120, 120)), Rgb(120, 120, 120));
        let boosted = vivid(Rgb(180, 120, 120));
        assert!(boosted.0 > 180 && boosted.1 < 120);
    }

    #[test]
    fn opposite_shifts_hue_for_primary_and_gray() {
        // Gray (d == 0) starts at hue 0.0, same as red, shifting by +2.6/6 into green-cyan.
        let g = opposite(Rgb(128, 128, 128));
        assert_eq!(g, Rgb(35, 255, 167));
        let red_opp = opposite(Rgb(255, 0, 0));
        assert_eq!(red_opp, g);
    }

    #[test]
    fn colors_of_derives_palette_hierarchy() {
        let c = Colors::of(PURPLE);
        assert_eq!(c.a, PURPLE);
        assert_eq!(c.warm, opposite(PURPLE));
        assert_eq!(c.edge, mix(PURPLE, WHITE, 0.35));
        assert!(c.d.0 < c.m.0);
    }
}
