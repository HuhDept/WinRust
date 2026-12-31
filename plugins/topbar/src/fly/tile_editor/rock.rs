//! Rotate only the painted cell, leaving hit targets and neighboring pixels fixed.
fn blend(a: u32, b: u32, weight: u32) -> u32 {
    const MASK: u32 = 0x00ff00ff;
    let pair = |x: u32, y: u32| (((x & MASK) * (256 - weight) + (y & MASK) * weight) >> 8) & MASK;
    pair(a, b) | (pair(a >> 8, b >> 8) << 8)
}

pub(super) fn tilt(frame: &mut [u32], stride: usize, bounds: [i32; 4], angle: f32, scratch: &mut Vec<u32>) {
    let [l, t, r, b] = bounds;
    if stride == 0 || angle == 0.0 { return; }
    let (l, t) = (l.max(0) as usize, t.max(0) as usize);
    let (r, b) = (stride.min(r.max(0) as usize), (frame.len() / stride).min(b.max(0) as usize));
    if r <= l + 1 || b <= t + 1 { return; }
    let (w, h) = (r - l, b - t);
    scratch.clear();
    for y in t..b { scratch.extend_from_slice(&frame[y * stride + l..y * stride + r]); }
    let (s, c) = angle.sin_cos();
    let (cx, cy) = ((w - 1) as f32 * 0.5, (h - 1) as f32 * 0.5);
    let sample = |v: f32, n: usize| {
        let p = (v * 256.0).round() as usize;
        let p = p.min((n - 1) * 256);
        let i = (p >> 8).min(n - 2);
        (i, (p - i * 256) as u32)
    };
    for y in 0..h {
        let row = (t + y) * stride + l;
        let dy = y as f32 - cy;
        for x in 0..w {
            let dx = x as f32 - cx;
            let (u, a) = sample(cx + c * dx + s * dy, w);
            let (v, b) = sample(cy - s * dx + c * dy, h);
            let i = v * w + u;
            let line = |j: usize| blend(scratch[j], scratch[j + 1], a);
            frame[row + x] = blend(line(i), line(i + w), b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn constant_alpha_and_colour() {
        let mut pixels = vec![0xffbadcff; 500];
        tilt(&mut pixels, 25, [-3, -1, 30, 22], -0.025, &mut vec![]);
        assert_eq!(pixels, vec![0xffbadcff; 500]);
    }

    #[test]
    fn moves_content_only_inside_cell() {
        for scale in 1..=3 {
            let stride = 120 * scale;
            let mut pixels = vec![0; stride * 100 * scale];
            pixels[stride * 20 * scale + 30 * scale] = 0xffffffff;
            let original = pixels.clone();
            tilt(&mut pixels, stride, [8, 8, 112, 92].map(|v| v * scale as i32), 0.024, &mut vec![]);
            assert_ne!(original, pixels);
            for (i, p) in pixels.iter().enumerate() {
                if *p != 0 {
                    assert!((8*scale..112*scale).contains(&(i % stride)));
                    assert!((8*scale..92*scale).contains(&(i / stride)));
                }
            }
        }
    }
}
