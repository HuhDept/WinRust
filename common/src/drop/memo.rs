//! Glass that lies still over a still picture is not worked out again for every frame: what it made of the pixels under it
//! is kept, and used while those pixels are the same.

use std::hash::{DefaultHasher, Hash, Hasher};

const MOST: usize = 3 << 20; // bytes kept; what was used longest ago goes first

struct Piece { area: [i32; 4], key: u64, before: Vec<u32>, after: Vec<u32>, used: u64 }

#[derive(Default)]
pub struct Memo { all: Vec<Piece>, clock: u64 }

impl Memo {
    /// Does `make` on the picture `px` (`w` px wide), or puts in what it made last time. It may change only `area` (left,
    /// top, right, bottom, inside the picture), and by nothing but `key` and the pixels there.
    pub fn draw(&mut self, px: &mut [u32], w: i32, area: [i32; 4], key: impl Hash, make: impl FnOnce(&mut [u32])) {
        let [l, t, r, b] = area;
        if l >= r || t >= b { return; }
        let rows = move || (t..b).map(move |y| (y * w + l) as usize..(y * w + r) as usize);
        let mut h = DefaultHasher::new();
        key.hash(&mut h);
        let key = h.finish();
        self.clock += 1;
        let n = (r - l) as usize;
        if let Some(p) = self.all.iter_mut().find(|p| p.area == area && p.key == key && rows().zip(p.before.chunks_exact(n)).all(|(row, was)| px[row] == *was)) {
            p.used = self.clock;
            rows().zip(p.after.chunks_exact(n)).for_each(|(row, new)| px[row].copy_from_slice(new));
            return;
        }
        let copy = |px: &[u32]| rows().flat_map(|row| &px[row]).copied().collect::<Vec<u32>>();
        let before = copy(px);
        make(px);
        let after = copy(px);
        self.all.push(Piece { area, key, before, after, used: self.clock });
        let size = |p: &Piece| p.before.len() * 8;
        while self.all.iter().map(size).sum::<usize>() > MOST {
            let old = (0..self.all.len()).min_by_key(|&i| self.all[i].used).unwrap();
            self.all.swap_remove(old);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_is_made_once_until_something_under_it_changes() {
        let mut m = Memo::default();
        let mut go = |px: &mut [u32], key: u32| {
            let mut made = false;
            m.draw(px, 10, [2, 1, 6, 4], key, |px| { made = true; px[13] = px[14] + key; });
            made
        };
        let page: Vec<u32> = (0..50).collect();
        let (mut a, mut b) = (page.clone(), page.clone());
        assert!(go(&mut a, 5) && !go(&mut b, 5));
        assert_eq!((a[13], &a), (19, &b));
        b = page.clone();
        b[9] = 77; // beside it
        assert!(!go(&mut b, 5));
        assert_eq!((b[9], b[13]), (77, 19));
        b = page.clone();
        b[14] = 100; // under it
        assert!(go(&mut b, 5));
        assert_eq!(b[13], 105);
        b = page.clone();
        assert!(go(&mut b, 6)); // another look
        assert_eq!(b[13], 20);
    }

    #[test]
    fn what_is_kept_stays_small() {
        let mut m = Memo::default();
        let mut px = vec![0; 400 * 400];
        for i in 0..40 { m.draw(&mut px, 400, [0, 0, 400, 200], i, |_| {}); }
        assert!(!m.all.is_empty() && m.all.len() * 400 * 200 * 8 <= MOST);
        m.draw(&mut px, 400, [5, 5, 5, 9], 0, |_| panic!("nothing to draw"));
    }
}
