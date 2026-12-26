//! The frames of an animated GIF, put together one after the other (offsets, transparency, the ways a frame is taken away), for
//! the picture viewer and the explorer's hover preview.
use std::time::Duration;
use windows::{
    Win32::{Graphics::Imaging::*, System::Com::*},
    core::{Interface, PCWSTR, w},
};

/// What happens to the canvas before the next frame: the picture stays, its place is emptied, or it is as before the picture.
#[derive(Default)]
enum After { #[default] Stays, Empty(Part), Back(Vec<u8>) }

/// A GIF that moves. The thread that uses it has COM.
pub struct Gif {
    dec: IWICBitmapDecoder,
    all: IWICImagingFactory,
    canvas: Vec<u8>, // premultiplied BGRA, the picture shown last
    after: After,
    pub size: (usize, usize),
    most: u64,
    count: u32,
    next: u32,
    _file: Vec<u8>, // read by `dec` until it is dropped
}

unsafe fn number(q: &IWICMetadataQueryReader, name: PCWSTR) -> usize {
    let mut v = StructuredStorage::PROPVARIANT::default();
    unsafe { q.GetMetadataByName(name, &mut v) }.ok().and_then(|()| u16::try_from(&v).ok()).unwrap_or(0) as usize
}

/// A part of the canvas: left, top, width, height.
type Part = (usize, usize, usize, usize);

/// The rows of `part` that are on a canvas of this size: where each starts, in bytes, and how long it is.
fn rows((w, h): (usize, usize), (x, y, pw, ph): Part) -> impl Iterator<Item = (usize, usize)> {
    let len = pw.min(w.saturating_sub(x)) * 4;
    (y..(y + ph).min(h)).map(move |r| ((r * w + x) * 4, len)).filter(|r| r.1 > 0)
}

/// Draws `px`, a frame that fills `part`, over the canvas. A GIF's pixel is either there or not.
fn draw(canvas: &mut [u8], size: (usize, usize), part: Part, px: &[u8]) {
    for ((at, len), row) in rows(size, part).zip(px.chunks_exact(part.2 * 4)) {
        for (to, from) in canvas[at..at + len].as_chunks_mut::<4>().0.iter_mut().zip(row.as_chunks::<4>().0) {
            if from[3] != 0 {
                *to = *from;
            }
        }
    }
}

/// How long a frame stays. Files that ask for no time at all get what browsers give them.
fn delay(hundredths: usize) -> Duration {
    Duration::from_millis(if hundredths < 2 { 100 } else { hundredths as u64 * 10 })
}

impl Gif {
    /// None: not a GIF, or one with a single picture, or with more than `most` pixels.
    pub fn open(file: Vec<u8>, most: u64) -> Option<Gif> {
        if !file.starts_with(b"GIF8") {
            return None;
        }
        unsafe {
            let all: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let bytes = all.CreateStream().ok()?;
            bytes.InitializeFromMemory(&file).ok()?;
            let dec = all.CreateDecoderFromStream(&bytes, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
            let count = dec.GetFrameCount().ok().filter(|&n| n > 1)?;
            let q = dec.GetMetadataQueryReader().ok()?;
            let size = (number(&q, w!("/logscrdesc/Width")), number(&q, w!("/logscrdesc/Height")));
            let pixels = size.0 * size.1;
            (pixels > 0 && pixels as u64 <= most).then(|| Gif { dec, all, canvas: vec![0; pixels * 4], after: After::Stays, size, most, count, next: 0, _file: file })
        }
    }

    /// The next picture, premultiplied BGRA, and how long it stays. After the last one comes the first again.
    pub fn step(&mut self) -> windows::core::Result<(&[u8], Duration)> {
        unsafe {
            match std::mem::take(&mut self.after) {
                _ if self.next == 0 => self.canvas.fill(0),
                After::Stays => {}
                After::Empty(part) => rows(self.size, part).for_each(|(at, len)| self.canvas[at..at + len].fill(0)),
                After::Back(before) => self.canvas = before,
            }
            let frame = self.dec.GetFrame(self.next)?;
            self.next = (self.next + 1) % self.count;
            let q = frame.GetMetadataQueryReader()?;
            let conv = self.all.CreateFormatConverter()?;
            conv.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let src: IWICBitmapSource = conv.cast()?;
            let (mut fw, mut fh) = (0, 0);
            src.GetSize(&mut fw, &mut fh)?;
            let part = (number(&q, w!("/imgdesc/Left")), number(&q, w!("/imgdesc/Top")), fw as usize, fh as usize);
            // only what the file says: a few bytes may claim gigabytes, and a failed allocation ends the program
            if fw as u64 * fh as u64 > self.most {
                return Err(windows::Win32::Foundation::E_OUTOFMEMORY.into());
            }
            let mut px = vec![0; part.2 * part.3 * 4];
            src.CopyPixels(std::ptr::null(), fw * 4, &mut px)?;
            self.after = match number(&q, w!("/grctlext/Disposal")) {
                2 => After::Empty(part),
                3 => After::Back(self.canvas.clone()),
                _ => After::Stays,
            };
            draw(&mut self.canvas, self.size, part, &px);
            Ok((&self.canvas, delay(number(&q, w!("/grctlext/Delay")))))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOST: u64 = 1000;

    fn com_init() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    }

    // 4 x 2: all red, 50 ms; blue at (1, 1) and (2, 1), no time given, its place emptied afterwards; green at (0, 0),
    // 200 ms, taken back afterwards
    const FILE: &[u8] = &[
        71, 73, 70, 56, 57, 97, 4, 0, 2, 0, 240, 0, 0, 255, 0, 0, 0, 0, 0, 33, 255, 11, 78, 69, 84, 83, 67, 65, 80, 69, 50, 46, 48, 3, 1, 0, 0, 0,
        33, 249, 4, 4, 5, 0, 0, 0, 44, 0, 0, 0, 0, 4, 0, 2, 0, 0, 2, 3, 132, 111, 5, 0,
        33, 249, 4, 8, 0, 0, 0, 0, 44, 1, 0, 1, 0, 2, 0, 1, 0, 128, 0, 0, 255, 0, 0, 0, 2, 2, 4, 10, 0,
        33, 249, 4, 12, 20, 0, 0, 0, 44, 0, 0, 0, 0, 1, 0, 1, 0, 128, 0, 255, 0, 0, 0, 0, 2, 2, 68, 1, 0, 59,
    ];

    #[test]
    fn frames_build_on_what_the_ones_before_left() {
        com_init();
        let mut gif = Gif::open(FILE.to_vec(), MOST).unwrap();
        assert_eq!(gif.size, (4, 2));
        let mut next = || {
            let (bgra, stay) = gif.step().unwrap();
            let letter = |p: &[u8; 4]| match p { [0, 0, 255, 255] => 'r', [255, 0, 0, 255] => 'b', [0, 255, 0, 255] => 'g', [0, 0, 0, 0] => '.', _ => '?' };
            (bgra.as_chunks::<4>().0.iter().map(letter).collect::<String>(), stay.as_millis())
        };
        for _ in 0..2 {
            assert_eq!(next(), ("rrrrrrrr".into(), 50));
            assert_eq!(next(), ("rrrrrbbr".into(), 100));
            assert_eq!(next(), ("grrrr..r".into(), 200));
        }
    }

    #[test]
    fn a_frame_that_claims_to_be_huge_is_refused() {
        com_init();
        let mut file = FILE.to_vec();
        let at = file.windows(9).position(|w| w == [44, 1, 0, 1, 0, 2, 0, 1, 0]).unwrap(); // the second picture: left, top, width, height
        file[at + 5..at + 9].copy_from_slice(&[0x20, 0x4E, 0x20, 0x4E]); // 20000 x 20000
        let mut gif = Gif::open(file, MOST).unwrap();
        assert!(gif.step().is_ok());
        assert_eq!(gif.step().err().map(|e| e.code()), Some(windows::Win32::Foundation::E_OUTOFMEMORY));
    }

    #[test]
    fn a_picture_that_does_not_move_is_left_to_the_decoder() {
        com_init();
        let one = [&FILE[..62], &[59]].concat();
        assert!(Gif::open(one, MOST).is_none());
        assert!(Gif::open(b"\x89PNG".to_vec(), MOST).is_none());
        assert!(Gif::open(FILE[..30].to_vec(), MOST).is_none());
        assert!(Gif::open(FILE.to_vec(), 7).is_none(), "8 pixels");
    }

    #[test]
    fn a_frame_over_the_edge_is_cut() {
        let mut canvas = vec![0; 2 * 2 * 4];
        draw(&mut canvas, (2, 2), (1, 1, 2, 2), &[7; 16]);
        assert_eq!(canvas, [[0; 12].as_slice(), &[7; 4]].concat());
        draw(&mut canvas, (2, 2), (5, 5, 1, 1), &[8; 4]);
        assert_eq!(canvas[12..], [7; 4]);
    }
}
