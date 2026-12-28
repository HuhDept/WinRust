//! The glass as rust-glass draws it: one surface over a copy of the screen, soft and clear like jelly.

use super::*;

pub(super) struct Scene {
    pub(super) img: Option<ImageId>,
    pub(super) next: Option<(u32, u32, Vec<u8>)>,
    pub(super) shape: [f32; 5],
    pub(super) mat: Mat,
    pub(super) tint: f32,
    pub(super) shade: Option<(u32, f32)>,
    pub(super) clarity: f32,
    pub(super) light: bool,
}

impl App for Scene {
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        if let Some((w, h, px)) = self.next.take() {
            if let Some(old) = self.img.take() {
                ctx.remove_image(old);
            }
            self.img = Some(ctx.add_image(w, h, px));
        }
        ctx.theme.dark = !self.light;
        ctx.theme.adaptive = false;
        ctx.theme.reduce_motion = true; // no picture is one on its way from the light look to the dark one
        ctx.theme.glass_tint = self.tint;
        let s = ctx.screen;
        let whole = rect(0.0, 0.0, 1.0, 1.0);
        if let Some(id) = self.img {
            // the copy covers the frame exactly; the stretched one under it fills what lies past the frame's edge
            ctx.background().image(s.expand(64.0), 0.0, id, whole, Color::WHITE);
            ctx.background().image(s, 0.0, id, whole, Color::WHITE);
        }
        let ppp = ctx.pixels_per_point;
        let [x, y, w, h, r] = self.shape;
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        // rust-glass's own materials, as its author tuned them: the bar is its REGULAR glass, moving towards its
        // CLEAR glass as the clarity setting rises (both with a livelier edge); panels are its THICK glass. Only what would be drawn outside
        // the shape is switched off (the window is exactly the shape: a shadow or a spill would be cut off square).
        let k = self.clarity.clamp(0.0, 1.0);
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let mut m = if self.mat == Mat::Bar {
            let (r, c, t) = (Material::REGULAR, Material::CLEAR, k * 0.85);
            Material {
                refraction: mix(r.refraction, c.refraction, t) * 1.9,
                depth: mix(r.depth, c.depth, t) * 1.45,
                outer_refraction: mix(r.outer_refraction, c.outer_refraction, t),
                dispersion: mix(r.dispersion, c.dispersion, t) * 1.3,
                blur: mix(r.blur * 0.8, c.blur, t),
                light_range: (mix(r.light_range.0, c.light_range.0, t), 1.0),
                dark_range: (mix(r.dark_range.0, c.dark_range.0, t), mix(r.dark_range.1, c.dark_range.1, t * 0.6)),
                saturation: mix(r.saturation, c.saturation, t),
                rim: mix(r.rim, c.rim, t) * 0.55,
                inner_glow: mix(r.inner_glow, c.inner_glow, t) * 0.6,
                inner_shadow: mix(r.inner_shadow, c.inner_shadow, t),
                ..r
            }
        } else if self.mat == Mat::Strip {
            // nothing is bent and no edge is lit: the strip runs along the screen's edge and is no thicker than a line of text
            let ([dark, light], t) = (STRIP, Material::THICK);
            Material { blur: t.blur * 1.6, dark_range: dark, light_range: light, refraction: 0.0, outer_refraction: 0.0, dispersion: 0.0, rim: 0.0, inner_glow: 0.0, inner_shadow: 0.0, dark_edge: 0.0, ..t }
        } else {
            // as clear as rust-glass draws its own panels, brighter at the edges: `lens::calm` makes the middle fit for text
            let ([dark, light], t) = (super::lens::EDGE, Material::THICK);
            Material { blur: t.blur * (0.55 - 0.25 * k), refraction: t.refraction * 1.9, depth: t.depth * 1.35, dispersion: 0.16, rim: 0.6, inner_glow: 0.08, dark_range: dark, light_range: light, ..t }
        };
        m.shadow = 0.0;
        m.light_spill = 0.0;
        m.tint = self.shade.map(|(c, a)| Color::hex(c).alpha(a));
        Panel::new("surface", rect(x / ppp, y / ppp, w / ppp, h / ppp)).corner(Corner::Radius(r / ppp)).material(m).padding(0.0).show(ctx, |_| {});
    }
}

