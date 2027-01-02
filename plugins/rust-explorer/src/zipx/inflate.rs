use super::*;
use super::huffman::WIN;
use std::io::{self, Read, Write};

// ---------- inflate ----------
//
// Made to check as little as possible for each byte. One table entry gives a whole symbol with its extra bits, the input comes
// in eight bytes at a time and matches are copied in steps of 16. Both buffers therefore have room behind them: what was read
// past the end of the input (zeros) or written past the end of a match does not count.

/// How much is unpacked before it is written out, after the 32 KB a match can reach back.
const OUT: usize = WIN + (1 << 19);
/// The most that one turn of the decoding loop adds: two literals and the longest match, rounded up to whole steps.
const OUT_ROOM: usize = 2 + 258 + 3 * STEP;
const STEP: usize = 16;
const IN: usize = 1 << 16;
/// One turn reads at most 22 bytes on, and may start 7 behind the end.
const IN_ROOM: usize = 64;

fn eof() -> io::Error {
    io::Error::new(io::ErrorKind::UnexpectedEof, winrust_common::tr!("rust_explorer.compressed_data_ends_too_early"))
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "cancelled")
}

pub(super) fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_string())
}

/// The next bits of the input: the lowest `n` of `acc`. Above them may stand some that `refill` will put there again.
#[derive(Clone, Copy, Default)]
struct Bits {
    acc: u64,
    n: u32,
    pos: usize, // of the next byte in the buffer
}

impl Bits {
    /// At least 56 bits from now on.
    #[inline(always)]
    fn refill(&mut self, buf: &[u8; IN + IN_ROOM]) {
        self.acc |= u64::from_le_bytes(buf[self.pos..self.pos + 8].try_into().unwrap()) << self.n;
        self.pos += (63 - self.n as usize) >> 3;
        self.n |= 56;
    }
    #[inline(always)]
    fn skip(&mut self, k: u32) {
        self.acc >>= k;
        self.n -= k;
    }
    #[inline(always)]
    fn take(&mut self, k: u32) -> usize {
        let v = self.acc & ((1 << k) - 1);
        self.skip(k);
        v as usize
    }
}

struct Input<R> {
    r: R,
    b: Bits,
    end: usize, // of what was read into the buffer
    last: bool, // nothing comes after `end`, zeros follow in the buffer
}

impl<R: Read> Input<R> {
    /// The decoding loop can start a turn while `pos` is not above this.
    fn limit(&self) -> usize {
        if self.last { self.end + 7 } else { self.end.saturating_sub(IN_ROOM) }
    }
    /// Gets the buffer ready for a turn of the decoding loop. An error if more bits were taken than there are.
    fn more(&mut self, buf: &mut [u8; IN + IN_ROOM]) -> io::Result<()> {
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
    fn bits(&mut self, k: u32, buf: &mut [u8; IN + IN_ROOM]) -> io::Result<usize> {
        self.more(buf)?;
        self.b.refill(buf);
        Ok(self.b.take(k))
    }
}

// A table entry. Bits 0..6: how many bits the symbol takes with its extra bits; 8..13: how many without them (for SUB: how many
// bits choose the entry in the second table); 13..16: the kind, none for a length or a distance; 16..32: the value.
const LITERAL: u32 = 1 << 13;
const SUB: u32 = 1 << 14; // the code is longer than the main table's index: the value is where its second table begins
const STOP: u32 = 1 << 15; // the end of the block, or no such code
const END: u32 = STOP | 1 << 16;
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
static LITLEN: [u32; 288] = symbols(&LBASE, &LEXT, 257);
static DIST: [u32; 30] = symbols(&DBASE, &DEXT, 0);
static CODE_LEN: [u32; 19] = symbols(&[], &[], 19);

/// Entries by the next bits (`N` is a power of two), and those of longer codes by the bits after them.
struct Table<const N: usize> {
    main: [u32; N],
    sub: Vec<u32>,
}

impl<const N: usize> Table<N> {
    const BITS: usize = N.ilog2() as usize;

    fn new() -> Self {
        Table { main: [STOP; N], sub: Vec::new() }
    }
    fn build(&mut self, len: &[u8], symbols: &[u32]) -> io::Result<()> {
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
    fn main(&self, b: &Bits) -> u32 {
        self.main[b.acc as usize & (N - 1)]
    }
    /// The entry in the second table for `e`, one of the main table; takes the bits that led there.
    #[inline(always)]
    fn long(&self, e: u32, b: &mut Bits) -> u32 {
        b.skip(Self::BITS as u32);
        self.sub[(e >> 16) as usize + (b.acc as usize & ((1 << (e >> 8 & 31)) - 1))]
    }
}

/// The length or distance of entry `e`, whose bits are taken.
#[inline(always)]
fn value(e: u32, b: &mut Bits) -> usize {
    let bits = b.acc & ((1 << (e & 63)) - 1);
    b.skip(e & 63);
    (e >> 16) as usize + (bits >> (e >> 8 & 31)) as usize
}

/// Writes `len` bytes that start `dist` back from `at` (1 ..= at), and up to STEP more that do not count.
#[inline(always)]
pub(super) fn copy_match(out: &mut [u8], mut at: usize, dist: usize, len: usize) {
    let end = at + len;
    let mut from = at - dist;
    if dist < STEP { // overlaps within a step: after the first bytes, go back by several distances
        for _ in 0..STEP {
            out[at] = out[from];
            (at, from) = (at + 1, from + 1);
        }
        from = at - STEP.next_multiple_of(dist);
    }
    loop {
        for _ in 0..2 {
            let step: [u8; STEP] = out[from..from + STEP].try_into().unwrap();
            out[at..at + STEP].copy_from_slice(&step);
            (at, from) = (at + STEP, from + STEP);
        }
        if at >= end { break; }
    }
}

/// Decodes a block until it ends (true), or until the input or the room for the output runs out.
fn decode(b: &mut Bits, buf: &[u8; IN + IN_ROOM], limit: usize, out: &mut [u8; OUT + OUT_ROOM], n: &mut usize, lt: &Table<2048>, dt: &Table<512>) -> io::Result<bool> {
    let (mut s, mut at) = (*b, *n);
    let mut ended = false;
    while s.pos <= limit && at < OUT {
        s.refill(buf);
        let mut e = lt.main(&s);
        if e & LITERAL != 0 {
            s.skip(e & 63);
            out[at] = (e >> 16) as u8;
            at += 1;
            e = lt.main(&s);
            if e & LITERAL != 0 {
                s.skip(e & 63);
                out[at] = (e >> 16) as u8;
                at += 1;
                e = lt.main(&s);
                if e & LITERAL != 0 {
                    s.skip(e & 63);
                    out[at] = (e >> 16) as u8;
                    at += 1;
                    continue;
                }
            }
        }
        if e & (SUB | STOP) != 0 {
            if e & SUB != 0 { e = lt.long(e, &mut s); }
            if e & LITERAL != 0 {
                s.skip(e & 63);
                out[at] = (e >> 16) as u8;
                at += 1;
                continue;
            }
            if e & STOP != 0 {
                if e & !0xFFFF != END & !0xFFFF {
                    return Err(bad(if e == STOP { winrust_common::tr!("rust_explorer.bad_huffman_code") } else { winrust_common::tr!("rust_explorer.bad_length_code") }));
                }
                s.skip(e & 63);
                ended = true;
                break;
            }
        }
        let len = value(e, &mut s);
        if s.n < 28 { s.refill(buf); }
        let mut e = dt.main(&s);
        if e & (SUB | STOP) != 0 {
            if e & SUB != 0 { e = dt.long(e, &mut s); }
            if e & STOP != 0 { return Err(bad(winrust_common::tr!("rust_explorer.bad_distance_code"))); }
        }
        let dist = value(e, &mut s);
        if dist > at {
            return Err(bad(winrust_common::tr!("rust_explorer.distance_reaches_before_the_start")));
        }
        copy_match(out, at, dist, len);
        at += len;
    }
    (*b, *n) = (s, at);
    Ok(ended)
}

/// Keeps its buffers from one file to the next.
pub struct Inflater {
    buf: Box<[u8; IN + IN_ROOM]>,
    out: Box<[u8; OUT + OUT_ROOM]>,
    lt: Box<Table<2048>>,
    dt: Box<Table<512>>,
}

impl Inflater {
    pub fn new() -> Self {
        fn zeros<const N: usize>() -> Box<[u8; N]> { vec![0; N].try_into().unwrap() }
        Inflater { buf: zeros(), out: zeros(), lt: Box::new(Table::new()), dt: Box::new(Table::new()) }
    }

    /// Copies `r`, which is stored as it is, into `w`. Returns and reports the same as `run`.
    pub fn copy<R: Read, W: Write>(&mut self, mut r: R, w: &mut W, progress: &mut dyn FnMut(u64) -> bool) -> io::Result<(u32, u64)> {
        let (mut crc, mut total) = (0, 0);
        loop {
            let n = match r.read(&mut self.out[..]) {
                Ok(0) => return Ok((crc, total)),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                r => r?,
            };
            crc = crc32(crc, &self.out[..n]);
            total += n as u64;
            w.write_all(&self.out[..n])?;
            if !progress(n as u64) { return Err(cancelled()); }
        }
    }

    /// Inflates `r` into `w`; returns the CRC-32 and the size of the output. `progress` gets the bytes written in each step:
    /// answering false stops with an Interrupted error.
    pub fn run<R: Read, W: Write>(&mut self, r: R, w: &mut W, progress: &mut dyn FnMut(u64) -> bool) -> io::Result<(u32, u64)> {
        let Inflater { buf, out, lt, dt } = self;
        let mut input = Input { r, b: Bits::default(), end: 0, last: false };
        let (mut at, mut kept, mut crc, mut total) = (0, 0, 0u32, 0u64); // out[..kept] is written already
        let mut flush = |out: &mut [u8], at: &mut usize, kept: &mut usize| -> io::Result<()> {
            let new = &out[*kept..*at];
            if new.is_empty() { return Ok(()); }
            let n = new.len() as u64;
            crc = crc32(crc, new);
            total += n;
            w.write_all(new)?;
            let from = at.saturating_sub(WIN);
            out.copy_within(from..*at, 0);
            *at -= from;
            *kept = *at;
            if progress(n) { Ok(()) } else { Err(cancelled()) }
        };
        loop {
            let last = input.bits(1, buf)? == 1;
            match input.bits(2, buf)? {
                0 => {
                    input.b.skip(input.b.n % 8);
                    let len = input.bits(16, buf)?;
                    if input.bits(16, buf)? != !len & 0xFFFF {
                        return Err(bad(winrust_common::tr!("rust_explorer.stored_block_length")));
                    }
                    let mut left = len;
                    while left > 0 && input.b.n > 0 { // at most 7 bytes were read ahead
                        out[at] = input.b.take(8) as u8;
                        (at, left) = (at + 1, left - 1);
                    }
                    if left > 0 { input.b.acc = 0; }
                    while left > 0 {
                        input.more(buf)?;
                        let k = left.min(input.end - input.b.pos).min(OUT.saturating_sub(at));
                        out[at..at + k].copy_from_slice(&buf[input.b.pos..input.b.pos + k]);
                        (at, left, input.b.pos) = (at + k, left - k, input.b.pos + k);
                        if at >= OUT {
                            flush(&mut out[..], &mut at, &mut kept)?;
                        } else if k == 0 {
                            return Err(eof());
                        }
                    }
                }
                t @ (1 | 2) => {
                    if t == 1 {
                        let mut l = [8u8; 288];
                        l[144..256].fill(9);
                        l[256..280].fill(7);
                        lt.build(&l, &LITLEN)?;
                        dt.build(&[5; 30], &DIST)?;
                    } else {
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
                        dt.build(&lens[hlit..], &DIST)?;
                    }
                    loop {
                        input.more(buf)?;
                        let limit = input.limit();
                        if decode(&mut input.b, buf, limit, out, &mut at, lt, dt)? { break; }
                        if at >= OUT { flush(&mut out[..], &mut at, &mut kept)?; }
                    }
                }
                _ => return Err(bad(winrust_common::tr!("rust_explorer.bad_block_type"))),
            }
            input.more(buf)?; // the block's last bits were there
            if last {
                break;
            }
        }
        flush(&mut out[..], &mut at, &mut kept)?;
        Ok((crc, total))
    }
}

#[cfg(test)]
pub fn inflate<R: Read, W: Write>(r: R, w: &mut W, progress: &mut dyn FnMut(u64) -> bool) -> io::Result<(u32, u64)> {
    Inflater::new().run(r, w, progress)
}
