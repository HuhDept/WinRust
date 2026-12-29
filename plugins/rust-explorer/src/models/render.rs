//! Orthographic, two-sided studio view with a depth buffer. Y up, camera looking down -Z.
use super::Preview;
use glam::{Mat3, Vec3, vec3};

const SIDE: usize = 256;
pub(super) const LIMIT: usize = 900_000;
pub(super) const CLAY: Vec3 = Vec3::new(160., 190., 218.);

#[derive(Default)]
pub(super) struct Mesh(Vec<([Vec3; 3], Vec3)>);

impl Mesh {
    pub fn len(&self) -> usize { self.0.len() }

    pub fn span(&self, from: usize) -> f32 {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for (points, _) in &self.0[from..] {
            for &p in points { lo = lo.min(p); hi = hi.max(p); }
        }
        (hi - lo).max_element().max(0.)
    }

    pub fn discard_from(&mut self, from: usize) { self.0.truncate(from); }

    pub fn push(&mut self, points: [Vec3; 3], color: Vec3) -> Option<()> {
        if self.0.len() >= LIMIT || points.iter().any(|v| !v.is_finite() || v.abs().max_element() > 1e14) { return None; }
        self.0.push((points, color));
        Some(())
    }
}

fn shade(n: Vec3, color: Vec3) -> Vec3 {
    let key = n.dot(vec3(-0.48, 0.73, 0.48)).max(0.);
    let fill = n.dot(vec3(0.9, 0.2, 0.38)).max(0.);
    let spec = n.dot(vec3(-0.28, 0.42, 0.86)).max(0.).powi(32);
    let rim = (1. - n.z).powi(3);
    color * (0.34 + 0.64 * key + 0.22 * fill) + vec3(46., 56., 68.) * rim + Vec3::splat(58. * spec)
}

pub(super) fn draw(mut mesh: Mesh) -> Option<Preview> {
    let view = Mat3::from_rotation_x(0.29) * Mat3::from_rotation_y(-0.51);
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for (tri, _) in &mut mesh.0 {
        for p in tri {
            *p = view * *p;
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
    }
    let span = (hi - lo).truncate().max_element();
    if span <= 1e-10 || !span.is_finite() { return None; }
    let side = SIDE as f32;
    let center = (lo + hi) * 0.5;
    let project = |p| (p - center) * (side * 0.89 / span) + Vec3::splat(side * 0.5);
    let mut depth = vec![f32::NEG_INFINITY; SIDE * SIDE];
    let mut colors = vec![Vec3::ZERO; SIDE * SIDE];
    // Limit total raster work as well as triangles (for example, many overlapping full-screen faces).
    let mut budget = 48_000_000usize;
    for (tri, color) in mesh.0 {
        let [a, b, c] = tri.map(project);
        let (u, v) = (b - a, c - a);
        let normal = u.cross(v);
        if normal.z.abs() < 0.0001 { continue; }
        let min = a.min(b).min(c).floor().as_uvec3();
        let max = a.max(b).max(c).ceil().as_uvec3();
        let (x0, y0) = (min.x as usize, min.y as usize);
        let (x1, y1) = ((max.x as usize).min(SIDE), (max.y as usize).min(SIDE));
        if x0 >= x1 || y0 >= y1 { continue; }
        budget = budget.checked_sub((x1 - x0) * (y1 - y0))?;
        let face = shade(normal.normalize_or_zero() * normal.z.signum(), color);
        let inv = normal.z.recip();
        for y in y0..y1 {
            let dy = y as f32 + 0.5 - a.y;
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - a.x;
                let s = (dx * v.y - dy * v.x) * inv;
                let t = (dy * u.x - dx * u.y) * inv;
                if s < -0.00001 || t < -0.00001 || s + t > 1.00001 { continue; }
                let z = a.z + s * u.z + t * v.z;
                let i = y * SIDE + x;
                if z > depth[i] {
                    depth[i] = z;
                    colors[i] = face;
                }
            }
        }
    }
    if !depth.iter().any(|z| z.is_finite()) { return None; }

    // Bottom-up BGRA. Slight contact shading in creases helps small mechanical details read.
    let mut pixels = Vec::with_capacity(SIDE * SIDE * 4);
    for (i, &z) in depth.iter().enumerate() {
        let rgb = if z.is_finite() {
            let mut light = 1.;
            for offset in [2, 2 * SIDE, 5, 5 * SIDE] {
                for j in [i.wrapping_sub(offset), i + offset] {
                    if depth.get(j).is_some_and(|near| *near > z + 3.) { light -= 0.045; }
                }
            }
            colors[i] * light
        } else {
            let y = (i / SIDE) as f32 / side;
            vec3(26., 31., 40.) + vec3(29., 35., 44.) * y
        };
        pixels.extend([rgb.z as u8, rgb.y as u8, rgb.x as u8, 255]);
    }
    Some(Preview { w: SIDE as u32, h: SIDE as u32, pixels })
}
