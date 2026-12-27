//! What stands on a glass (icons, text, tiles), taken off it: painted once over black and once over grey, the two pictures
//! tell for each pixel how much of the glass is seen through it and what is added. So it is laid over new glass without
//! painting anything, and looks as if it had been painted there.

use super::super::lens;

/// The two grounds it is painted over: with these the difference of the two is what is seen through, in 128ths.
pub(super) const GROUNDS: [u32; 2] = [0xFF00_0000, 0xFF80_8080];

/// A lens painted meanwhile: left, top, width and height; its corner radius and `crate::SCALE`, or how the drop looks.
#[derive(Clone, Copy)]
pub(crate) enum Lens {
    Edge([f32; 4], f32, f32),
    Drop([f32; 4], winrust_common::drop::Look),
}

pub(super) struct Layer {
    pub(super) size: (i32, i32),
    keep: Vec<u32>, // per channel, 128 = all of the glass
    add: Vec<u32>,
    plain: Vec<bool>,           // rows with nothing on them
    bent: Vec<(u32, [u32; 3])>, // where a lens shows glass of another place: there, and what it shows in blue, green, red
}

impl Layer {
    pub(super) fn new((w, h): (i32, i32), [black, grey]: [&[u32]; 2], lenses: &[Lens]) -> Option<Layer> {
        let n = (w * h) as usize;
        if black.len() != n || grey.len() != n || w <= 0 {
            return None;
        }
        let keep: Vec<u32> = black.iter().zip(grey).map(|(&b, &g)| {
            let ch = |s: u32| (g >> s & 255).saturating_sub(b >> s & 255) << s;
            ch(16) | ch(8) | ch(0)
        }).collect();
        let add: Vec<u32> = black.iter().map(|b| b & 0xFF_FFFF).collect();
        let plain = keep.chunks(w as usize).zip(add.chunks(w as usize)).map(|(k, a)| k.iter().all(|k| *k == 0x80_8080) && a.iter().all(|a| *a == 0)).collect();
        let mut bent = Vec::new();
        for l in lenses {
            match l {
                Lens::Edge(at, rad, k) => lens::bends((*at, *rad, *k), (w, h), &mut bent),
                Lens::Drop(at, look) => {
                    let mut to = Vec::new();
                    winrust_common::drop::bends(*at, look, (w, h), &mut to);
                    bent.extend(to.into_iter().map(|(at, from)| (at, [from; 3])));
                }
            }
        }
        Some(Layer { size: (w, h), keep, add, plain, bent })
    }

    /// Lays it over `glass` (opaque) into `out`. `room` is reused from one time to the next.
    pub(super) fn over(&self, glass: &[u32], out: &mut [u32], room: &mut Vec<u32>) {
        let glass = if self.bent.is_empty() { glass } else {
            room.clear();
            room.extend_from_slice(glass);
            for &(at, from) in &self.bent {
                let [b, g, r] = from.map(|i| glass[i as usize]);
                room[at as usize] = 0xFF00_0000 | r & 0xFF_0000 | g & 0xFF00 | b & 0xFF;
            }
            &room[..]
        };
        let w = self.size.0 as usize;
        for (y, plain) in self.plain.iter().enumerate() {
            let r = y * w..(y + 1) * w;
            let (out, glass) = (&mut out[r.clone()], &glass[r.clone()]);
            if *plain {
                out.copy_from_slice(glass);
                continue;
            }
            for (((o, &g), &k), &a) in out.iter_mut().zip(glass).zip(&self.keep[r.clone()]).zip(&self.add[r]) {
                let ch = |s: u32| ((((g >> s & 255) * (k >> s & 255)) >> 7) + (a >> s & 255)).min(255) << s;
                *o = 0xFF00_0000 | ch(16) | ch(8) | ch(0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_looks_as_painted_there() {
        let (w, h) = (64, 32);
        let paint = |ground: &dyn Fn(usize) -> u32| -> Vec<u32> {
            (0..(w * h) as usize).map(|i| {
                let g = ground(i);
                let mix = |c: u32, a: u32| {
                    let ch = |s: u32| (((g >> s & 255) * (255 - a) + (c >> s & 255) * a) / 255) << s;
                    0xFF00_0000 | ch(16) | ch(8) | ch(0)
                };
                match i % 5 { 0 => g, 1 => mix(0xFF_FFFF, 255), 2 => mix(0x20_60E0, 90), 3 => mix(0, 40), _ => mix(0xF0_1040, 200) }
            }).collect()
        };
        let (black, grey) = (paint(&|_| GROUNDS[0]), paint(&|_| GROUNDS[1]));
        let layer = Layer::new((w, h), [&black, &grey], &[]).unwrap();
        let glass = |i: usize| 0xFF00_0000 | (i as u32).wrapping_mul(2_654_435_761) >> 8;
        let (want, px) = (paint(&glass), (0..(w * h) as usize).map(glass).collect::<Vec<_>>());
        let mut out = vec![0; px.len()];
        layer.over(&px, &mut out, &mut Vec::new());
        for (i, (a, b)) in out.iter().zip(&want).enumerate() {
            assert_eq!(a >> 24, 255);
            assert!([0, 8, 16].iter().all(|s| (a >> s & 255).abs_diff(b >> s & 255) <= 3), "{i}: {a:08x} {b:08x}");
        }
        assert!(Layer::new((w, h), [&black[1..], &grey], &[]).is_none());
    }

    #[test]
    fn a_drop_looks_the_same_when_the_glass_behind_it_changes() {
        use winrust_common::drop::{Look, draw};
        let (w, h) = (120, 60);
        for (look, at) in [(Look::knob(1.0, 0.0, true, 1.0), [35.0, 13.0, 50.4, 34.6]), (Look::knob(0.0, 0.0, true, 1.0), [40.0, 18.0, 37.0, 24.0]), (Look::calm((0xFFFFFF, 0.13), 10.0, true, 1.0), [20.0, 10.0, 80.0, 40.0])] {
            let paint = |mut px: Vec<u32>| { draw(&mut px, (w, h), at, &look, 1.0, None); px };
            let grounds = GROUNDS.map(|g| paint(vec![g; (w * h) as usize]));
            let layer = Layer::new((w, h), [&grounds[0], &grounds[1]], &[Lens::Drop(at, look)]).unwrap();
            let glass: Vec<u32> = (0..w * h).map(|i| 0xFF20_2040 + ((i % w) as u32 / 2 * 0x01_0000) + ((i / w) as u32 * 0x0100)).collect();
            let (want, mut out) = (paint(glass.clone()), vec![0; glass.len()]);
            layer.over(&glass, &mut out, &mut Vec::new());
            let far: Vec<u32> = out.iter().zip(&want).map(|(a, b)| [0, 8, 16].iter().map(|s| (a >> s & 255).abs_diff(b >> s & 255)).max().unwrap()).collect();
            let off = far.iter().filter(|f| **f > 10).count();
            assert!(off < far.len() / 60 && *far.iter().max().unwrap() < 60, "{off} of {} px, up to {}", far.len(), far.iter().max().unwrap());
        }
    }

    #[test]
    fn bare_rows_are_the_glass() {
        let (black, grey) = (vec![GROUNDS[0]; 40], vec![GROUNDS[1]; 40]);
        let layer = Layer::new((10, 4), [&black, &grey], &[]).unwrap();
        assert!(layer.plain.iter().all(|p| *p));
        let (glass, mut out) = (vec![0xFF12_3456; 40], vec![0; 40]);
        layer.over(&glass, &mut out, &mut Vec::new());
        assert_eq!(out, glass);
    }
}
