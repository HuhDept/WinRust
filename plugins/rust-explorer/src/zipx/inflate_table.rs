use super::*;
use super::inflate::{IN, IN_ROOM, bad, eof};
use std::io::{self, Read};

/// The next bits of the input: the lowest `n` of `acc`. Above them may stand some that `refill` will put there again.
#[derive(Clone, Copy, Default)]
pub(super) struct Bits {
    pub(super) acc: u64,
    pub(super) n: u32,
    pub(super) pos: usize, // of the next byte in the buffer
}

impl Bits {
    /// At least 56 bits from now on.
    #[inline(always)]
    pub(super) fn refill(&mut self, buf: &[u8; IN + IN_ROOM]) {
        self.acc |= u64::from_le_bytes(buf[self.pos..self.pos + 8].try_into().unwrap()) << self.n;
        self.pos += (63 - self.n as usize) >> 3;
        self.n |= 56;
    }
    #[inline(always)]
    pub(super) fn skip(&mut self, k: u32) {
        self.acc >>= k;
        self.n -= k;
    }
    #[inline(always)]
    pub(super) fn take(&mut self, k: u32) -> usize {
        let v = self.acc & ((1 << k) - 1);
        self.skip(k);
        v as usize
    }
}

pub(super) struct Input<R> {
    pub(super) r: R,
    pub(super) b: Bits,
    pub(super) end: usize, // of what was read into the buffer
    pub(super) last: bool, // nothing comes after `end`, zeros follow in the buffer
}

impl<R: Read> Input<R> {
    /// The decoding loop can start a turn while `pos` is not above this.
    pub(super) fn limit(&self) -> usize {
        if self.last { self.end + 7 } else { self.end.saturating_sub(IN_ROOM) }
    }
    /// Gets the buffer ready for a turn of the decoding loop. An error if more bits were taken than there are.
    pub(super) fn more(&mut self, buf: &mut [u8; IN + IN_ROOM]) -> io::Result<()> {
        if !self.last && self.b.pos + IN_ROOM > self.end {
            buf.copy_within(self.b.pos..self.end, 0);
            (self.end, self.b.pos) = (self.end - self.b.pos, 0);
            while !self.last && self.end < IN_ROOM {
                match self.r.read(&mut buf[self.end..IN]) {
                    Ok(0) => self.last = true,
                    Ok(k) => self.end += k,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
            buf[self.end..self.end + IN_ROOM].fill(0);
        }
        if self.last && self.b.pos * 8 > self.end * 8 + self.b.n as usize { Err(eof()) } else { Ok(()) }
    }
    /// The next `k` bits (at most 32).
    pub(super) fn bits(&mut self, k: u32, buf: &mut [u8; IN + IN_ROOM]) -> io::Result<usize> {
        self.more(buf)?;
        self.b.refill(buf);
        Ok(self.b.take(k))
    }
}

// A table entry. Bits 0..6: how many bits the symbol takes with its extra bits; 8..13: how many without them (for SUB: how many
// bits choose the entry in the second table); 13..16: the kind, none for a length or a distance; 16..32: the value.
pub(super) const LITERAL: u32 = 1 << 13;
pub(super) const SUB: u32 = 1 << 14; // the code is longer than the main table's index: the value is where its second table begins
pub(super) const STOP: u32 = 1 << 15; // the end of the block, or no such code
pub(super) const END: u32 = STOP | 1 << 16;
const NO_LENGTH: u32 = STOP | 2 << 16;

const fn symbols<const N: usize>(base: &[u16], extra: &[u8], first: usize) -> [u32; N] {
    let mut t = [0; N];
    let mut i = 0;
    while i < N {
        t[i] = if i < first && i == 256 { END } else if i < first { LITERAL | (i as u32) << 16 }
            else if i - first < base.len() { (base[i - first] as u32) << 16 | extra[i - first] as u32 } else { NO_LENGTH };
        i += 1;
    }
    t
}
pub(super) static LITLEN: [u32; 288] = symbols(&LBASE, &LEXT, 257);
pub(super) static DIST: [u32; 30] = symbols(&DBASE, &DEXT, 0);
static CODE_LEN: [u32; 19] = symbols(&[], &[], 19);

/// Entries by the next bits (`N` is a power of two), and those of longer codes by the bits after them.
pub(super) struct Table<const N: usize> {
    main: [u32; N],
    sub: Vec<u32>,
}

impl<const N: usize> Table<N> {
    const BITS: usize = N.ilog2() as usize;

    pub(super) fn new() -> Self {
        Table { main: [STOP; N], sub: Vec::new() }
    }
    pub(super) fn build(&mut self, len: &[u8], symbols: &[u32]) -> io::Result<()> {
        let mut count = [0usize; 16];
        for &l in len {
            count[l as usize] += 1;
        }
        count[0] = 0;
        let (mut at, mut code) = ([0usize; 17], 0);
        for b in 1..16 {
            at[b + 1] = at[b] + count[b];
            code = (code + count[b - 1]) << 1;
            if count[b] > 0 && code + count[b] > 1 << b {
                return Err(bad(winrust_common::tr!("rust_explorer.oversubscribed_huffman_code")));
            }
        }
        let mut sorted = [0u16; 288]; // by length, then by symbol: the order of the codes
        let mut next = at;
        for (s, &l) in len.iter().enumerate().filter(|&(_, &l)| l > 0) {
            sorted[next[l as usize]] = s as u16;
            next[l as usize] += 1;
        }
        let entry = |s: u16, l: usize| symbols[s as usize] + (l as u32) + ((l as u32) << 8);
        let reversed = |code: usize, l: usize| (code as u32).reverse_bits() as usize >> (32 - l);
        // the table for codes of up to `l` bits is the one for `l - 1` bits twice, and the codes of `l` bits
        self.main[0] = STOP;
        let mut code = 0;
        for l in 1..=Self::BITS {
            code <<= 1;
            self.main.copy_within(..1 << (l - 1), 1 << (l - 1));
            for &s in &sorted[at[l]..at[l + 1]] {
                self.main[reversed(code, l)] = entry(s, l);
                code += 1;
            }
        }
        self.sub.clear();
        let mut long = [(0u16, 0usize, 0usize); 288]; // symbol, reversed code, its length
        let mut n = 0;
        for l in Self::BITS + 1..16 {
            code <<= 1;
            for &s in &sorted[at[l]..at[l + 1]] {
                long[n] = (s, reversed(code, l), l);
                (n, code) = (n + 1, code + 1);
            }
        }
        // codes that begin alike stand together, the longest last
        for group in long[..n].chunk_by(|a, b| a.1 & (N - 1) == b.1 & (N - 1)) {
            let (start, bits) = (self.sub.len(), group[group.len() - 1].2 - Self::BITS);
            self.main[group[0].1 & (N - 1)] = SUB | (start as u32) << 16 | (bits as u32) << 8 | Self::BITS as u32;
            self.sub.resize(start + (1 << bits), STOP);
            for &(s, code, l) in group {
                for e in self.sub[start + (code >> Self::BITS)..].iter_mut().step_by(1 << (l - Self::BITS)) {
                    *e = entry(s, l - Self::BITS);
                }
            }
        }
        Ok(())
    }
    #[inline(always)]
    pub(super) fn main(&self, b: &Bits) -> u32 {
        self.main[b.acc as usize & (N - 1)]
    }
    /// The entry in the second table for `e`, one of the main table; takes the bits that led there.
    #[inline(always)]
    pub(super) fn long(&self, e: u32, b: &mut Bits) -> u32 {
        b.skip(Self::BITS as u32);
        self.sub[(e >> 16) as usize + (b.acc as usize & ((1 << (e >> 8 & 31)) - 1))]
    }
}

/// The length or distance of entry `e`, whose bits are taken.
#[inline(always)]
pub(super) fn value(e: u32, b: &mut Bits) -> usize {
    let bits = b.acc & ((1 << (e & 63)) - 1);
    b.skip(e & 63);
    (e >> 16) as usize + (bits >> (e >> 8 & 31)) as usize
}

/// Reads the header of a dynamic Huffman block and builds its literal/length and distance tables.
pub(super) fn read_dynamic_tables<R: Read>(input: &mut Input<R>, buf: &mut [u8; IN + IN_ROOM], lt: &mut Table<2048>, dt: &mut Table<512>) -> io::Result<()> {
    let (hlit, hdist, hclen) = (input.bits(5, buf)? + 257, input.bits(5, buf)? + 1, input.bits(4, buf)? + 4);
    if hlit > 286 || hdist > 30 {
        return Err(bad(winrust_common::tr!("rust_explorer.too_many_codes")));
    }
    let mut cl = [0u8; 19];
    for &o in &CL_ORDER[..hclen] {
        cl[o] = input.bits(3, buf)? as u8;
    }
    let mut ct = Table::<128>::new();
    ct.build(&cl, &CODE_LEN)?;
    let mut lens = [0u8; 286 + 30];
    let (lens, mut i) = (&mut lens[..hlit + hdist], 0);
    while i < lens.len() {
        input.more(buf)?;
        input.b.refill(buf);
        let e = ct.main(&input.b);
        if e & STOP != 0 {
            return Err(bad(winrust_common::tr!("rust_explorer.bad_huffman_code")));
        }
        input.b.skip(e & 63);
        let (v, rep) = match e >> 16 {
            s @ 0..=15 => (s as u8, 1),
            16 => (*lens[..i].last().ok_or_else(|| bad(winrust_common::tr!("rust_explorer.repeat_with_nothing_before")))?, 3 + input.b.take(2)),
            17 => (0, 3 + input.b.take(3)),
            _ => (0, 11 + input.b.take(7)),
        };
        if i + rep > lens.len() {
            return Err(bad(winrust_common::tr!("rust_explorer.code_lengths_overrun")));
        }
        lens[i..i + rep].fill(v);
        i += rep;
    }
    lt.build(&lens[..hlit], &LITLEN)?;
    dt.build(&lens[hlit..], &DIST)
}
