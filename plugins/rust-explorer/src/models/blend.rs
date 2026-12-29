//! Read only Blender's leading render info and TEST block. Never deserialize the scene or run Blender.
use super::Preview;
use std::io::{self, BufRead, BufReader, Read};

const PREFIX: u64 = 2 << 20; // bound both the compressed input and the decoded prefix

pub(super) fn read(input: impl Read) -> Option<Preview> {
    let mut input = BufReader::new(input.take(PREFIX));
    match input.fill_buf().ok()? {
        [0x28, 0xb5, 0x2f, 0xfd, ..] => {
            let mut decoder = zstd::Decoder::with_buffer(input).ok()?;
            decoder.window_log_max(23).ok()?; // at most 8 MiB of history per worker
            parse(decoder)
        }
        [0x1f, 0x8b, ..] => parse(flate2::bufread::GzDecoder::new(input)),
        _ => parse(input),
    }
}

fn parse(input: impl Read) -> Option<Preview> {
    let mut stream = input.take(PREFIX);
    let mut head = [0; 32];
    stream.read_exact(&mut head[..12]).ok()?;
    if &head[..7] != b"BLENDER" { return None; }
    // Legacy headers encode pointer size and endianness. Blender 5 uses a 17-byte
    // file header and 32-byte block headers with the length at offset 16.
    let (block, big) = if &head[7..12] == b"17-01" {
        stream.read_exact(&mut head[12..17]).ok()?;
        if head[12] != b'v' || !head[13..17].iter().all(u8::is_ascii_digit) { return None; }
        (32, false)
    } else {
        if !matches!(head[8], b'v' | b'V') || !head[9..12].iter().all(u8::is_ascii_digit) { return None; }
        (match head[7] { b'-' => 24, b'_' => 20, _ => return None }, head[8] == b'V')
    };
    let number = |b: [u8; 4]| if big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) };
    loop {
        stream.read_exact(&mut head[..block]).ok()?;
        let len = if block == 32 { u64::from_le_bytes(head[16..24].try_into().ok()?) }
            else { number(head[4..8].try_into().ok()?) as u64 };
        if len > stream.limit() { return None; }
        match &head[..4] {
            b"REND" => {
                if io::copy(&mut stream.by_ref().take(len), &mut io::sink()).ok()? != len { return None; }
            }
            b"TEST" => {
                stream.read_exact(&mut head[..8]).ok()?;
                let w = number(head[..4].try_into().ok()?);
                let h = number(head[4..8].try_into().ok()?);
                let bytes = Preview::bytes(w, h)?;
                if len != 8 + bytes as u64 { return None; }
                let mut pixels = vec![0; bytes];
                stream.read_exact(&mut pixels).ok()?;
                // Blender stores bottom-up RGBA. The image list expects premultiplied BGRA.
                for p in pixels.chunks_exact_mut(4) {
                    p.swap(0, 2);
                    let a = u16::from(p[3]);
                    if a != 255 {
                        for c in &mut p[..3] { *c = ((u16::from(*c) * a + 127) / 255) as u8; }
                    }
                }
                return Some(Preview { w, h, pixels });
            }
            _ => return None, // GLOB (or anything else) before TEST means no saved thumbnail
        }
    }
}
