use std::f32::consts::TAU;

pub(crate) const BUTTON: i32 = 56;
pub(crate) const EXPANDED: i32 = 180;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Idle,
    Recording,
    Warning,
    Processing,
}

type Rgb = [f32; 3];

fn color(r: u8, g: u8, b: u8) -> Rgb {
    [r as f32, g as f32, b as f32]
}

fn mix(a: Rgb, b: Rgb, amount: f32) -> Rgb {
    let t = amount.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn capsule(x: f32, y: f32, ax: f32, ay: f32, bx: f32, by: f32, radius: f32) -> bool {
    let (dx, dy) = (bx - ax, by - ay);
    let len = dx * dx + dy * dy;
    let t = if len == 0.0 { 0.0 } else { (((x - ax) * dx + (y - ay) * dy) / len).clamp(0.0, 1.0) };
    (x - ax - t * dx).powi(2) + (y - ay - t * dy).powi(2) <= radius * radius
}

fn mic(x: f32, y: f32) -> bool {
    let capsule_body = capsule(x, y, 28.0, 19.0, 28.0, 27.0, 4.2);
    let dx = x - 28.0;
    let dy = y - 25.0;
    let cradle = dy >= 0.0 && ((dx * dx + dy * dy).sqrt() - 9.0).abs() <= 1.15;
    capsule_body || cradle
        || capsule(x, y, 19.0, 22.0, 19.0, 25.0, 1.15)
        || capsule(x, y, 37.0, 22.0, 37.0, 25.0, 1.15)
        || capsule(x, y, 28.0, 34.0, 28.0, 38.0, 1.15)
        || capsule(x, y, 24.0, 38.0, 32.0, 38.0, 1.15)
}

fn from_colorref(c: u32) -> Rgb {
    color(c as u8, (c >> 8) as u8, (c >> 16) as u8)
}

fn sample(x: f32, y: f32, width: f32, mode: Mode, phase: f32, level: f32, pal: &winrust_common::style::Pal) -> Rgb {
    let (top, bottom, edge, glow) = match mode {
        Mode::Idle => (color(105, 150, 247), color(56, 61, 162), color(150, 187, 255), color(178, 213, 255)),
        Mode::Recording => (color(255, 112, 132), color(166, 42, 91), color(255, 170, 182), color(255, 201, 202)),
        Mode::Warning => (color(255, 143, 88), color(172, 57, 64), color(255, 198, 142), color(255, 225, 175)),
        Mode::Processing => (color(110, 117, 204), color(55, 52, 124), color(172, 174, 251), color(199, 205, 255)),
    };
    let expanded = width > BUTTON as f32;
    let center = x.clamp(28.0, width - 28.0);
    let outline = ((x - center).powi(2) + (y - 28.0).powi(2)).sqrt();
    if outline > 27.0 {
        return color(24, 31, 48);
    }

    let mx = x - (width - BUTTON as f32);
    let ring = ((mx - 28.0).powi(2) + (y - 28.0).powi(2)).sqrt();
    let mut c = if expanded {
        mix(from_colorref(pal.hover), from_colorref(pal.bg), y / 56.0)
    } else {
        mix(top, bottom, y / 56.0)
    };

    if ring <= 26.4 {
        c = mix(top, bottom, y / 56.0);
        // A soft reflection across the upper half of the button.
        let reflection = ((25.0 + 0.10 * (mx - 28.0) - y) / 18.0).clamp(0.0, 1.0);
        c = mix(c, glow, reflection * 0.24);
        if matches!(mode, Mode::Recording | Mode::Warning) {
            let pulse = 0.5 + 0.5 * (phase * TAU * 1.6).sin();
            if (ring - (23.0 + pulse * 1.5)).abs() < 0.8 {
                c = mix(c, glow, 0.45 + pulse * 0.45);
            }
        }
        if mode == Mode::Processing {
            let angle = (y - 28.0).atan2(mx - 28.0);
            let delta = (angle - phase * TAU).rem_euclid(TAU);
            if (ring - 21.5).abs() < 1.3 && delta < 3.9 {
                c = mix(c, glow, 1.0 - delta / 5.0);
            }
        }
        if mic(mx, y) {
            c = mix(color(250, 253, 255), color(219, 236, 255), (y - 15.0) / 30.0);
        }
        if ring > 25.2 {
            c = mix(c, edge, 0.8);
        }
    } else if expanded {
        for i in 0..5 {
            let cx = width - 92.0 + i as f32 * 6.0;
            let amplitude = match mode {
                Mode::Processing => 3.0 + 2.0 * (phase * TAU + i as f32 * 0.8).sin().abs(),
                Mode::Recording | Mode::Warning => {
                    let weight = [0.55, 0.82, 1.0, 0.78, 0.50][i];
                    let ripple = 0.86 + 0.14 * (phase * TAU * 2.0 + i as f32).sin();
                    0.4 + 10.0 * level.clamp(0.0, 1.0) * weight * ripple
                }
                Mode::Idle => 0.4,
            };
            if capsule(x, y, cx, 28.0 - amplitude, cx, 28.0 + amplitude, 1.35) {
                c = mix(from_colorref(pal.text), from_colorref(pal.accent), 0.35);
            }
        }
    }
    if outline > 25.7 && (expanded && mx < 2.0) {
        c = mix(c, edge, 0.36);
    }
    c
}
/// Top-down 32-bit BGR pixels for a Windows DIB. Two samples per axis smooth the vector edges.
pub(crate) fn render(pixel_width: i32, pixel_height: i32, mode: Mode, phase: f32, level: f32) -> Vec<u32> {
    let pal = winrust_common::style::pal();
    let logical_width = pixel_width as f32 * BUTTON as f32 / pixel_height as f32;
    let scale = BUTTON as f32 / pixel_height as f32;
    let mut pixels = Vec::with_capacity((pixel_width * pixel_height) as usize);
    for py in 0..pixel_height {
        for px in 0..pixel_width {
            let mut sum = [0.0; 3];
            for oy in [0.25, 0.75] {
                for ox in [0.25, 0.75] {
                    let c = sample((px as f32 + ox) * scale, (py as f32 + oy) * scale, logical_width, mode, phase, level, pal);
                    for i in 0..3 { sum[i] += c[i] * 0.25; }
                }
            }
            pixels.push(((sum[0] as u32) << 16) | ((sum[1] as u32) << 8) | sum[2] as u32);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn button_and_animation_are_distinct() {
        let idle = render(56, 56, Mode::Idle, 0.0, 0.0);
        assert_eq!(idle.len(), 56 * 56);
        assert_ne!(idle, render(56, 56, Mode::Recording, 0.0, 0.0));
        assert_ne!(render(156, 56, Mode::Recording, 0.0, 0.0), render(156, 56, Mode::Recording, 0.0, 1.0));
        let pal = winrust_common::style::pal();
        assert_eq!(sample(64.0, 28.0, 156.0, Mode::Recording, 0.0, 0.0, pal),
            sample(64.0, 28.0, 156.0, Mode::Recording, 0.17, 0.0, pal));
        assert_ne!(render(56, 56, Mode::Processing, 0.0, 0.0), render(56, 56, Mode::Processing, 0.5, 0.0));
        assert!(mic(28.0, 22.0));
        assert!(!mic(12.0, 12.0));
    }
}
