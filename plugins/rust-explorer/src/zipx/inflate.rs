use super::*;
use super::huffman::WIN;
use super::inflate_table::{Bits, DIST, END, Input, LITERAL, LITLEN, STOP, SUB, Table, read_dynamic_tables, value};
use std::io::{self, Read, Write};

// ---------- inflate ----------
//
// Made to check as little as possible for each byte. One table entry gives a whole symbol with its extra bits, the input comes
// in eight bytes at a time and matches are copied in steps of 16. Both buffers therefore have room behind them: what was read
// past the end of the input (zeros) or written past the end of a match does not count.

/// How much is unpacked before it is written out, after the 32 KB a match can reach back.
pub(super) const OUT: usize = WIN + (1 << 19);
/// The most that one turn of the decoding loop adds: two literals and the longest match, rounded up to whole steps.
const OUT_ROOM: usize = 2 + 258 + 3 * STEP;
const STEP: usize = 16;
pub(super) const IN: usize = 1 << 16;
/// One turn reads at most 22 bytes on, and may start 7 behind the end.
pub(super) const IN_ROOM: usize = 64;

pub(super) fn eof() -> io::Error {
    io::Error::new(io::ErrorKind::UnexpectedEof, winrust_common::tr!("rust_explorer.compressed_data_ends_too_early"))
}

fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "cancelled")
}

pub(super) fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_string())
}

/// Writes `len` bytes that start `dist` back from `at` (1 ..= at), and up to `3 * STEP` more that do not count.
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
                    if at >= OUT {
                        flush(&mut out[..], &mut at, &mut kept)?;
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
                        read_dynamic_tables(&mut input, buf, lt, dt)?;
                    }
                    loop {
                        input.more(buf)?;
                        let limit = input.limit();
                        let ended = decode(&mut input.b, buf, limit, out, &mut at, lt, dt)?;
                        if at >= OUT { flush(&mut out[..], &mut at, &mut kept)?; }
                        if ended { break; }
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
