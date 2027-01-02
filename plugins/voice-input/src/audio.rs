pub const LIMIT_SECONDS: u64 = 60 * 60;
const RATE: u32 = 16_000;
const FRAME: usize = size_of::<i16>();
const BYTES_PER_SECOND: usize = RATE as usize * FRAME;
const CAPACITY: usize = BYTES_PER_SECOND * LIMIT_SECONDS as usize;
pub const MIN_BYTES: usize = BYTES_PER_SECOND / 10;
const BLOCK_BYTES: usize = BYTES_PER_SECOND / 25;
const BLOCK_COUNT: usize = 24;

use std::{cell::UnsafeCell, collections::VecDeque, sync::atomic::{fence, Ordering}};

#[repr(C)]
struct Format {
    tag: u16,
    channels: u16,
    rate: u32,
    bytes: u32,
    align: u16,
    bits: u16,
    extra: u16,
}
#[repr(C)]
struct Header {
    data: *mut u8,
    len: u32,
    recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: *mut Header,
    reserved: usize,
}
#[link(name = "winmm")]
unsafe extern "system" {
    fn waveInOpen(h: *mut isize, id: u32, f: *const Format, cb: usize, inst: usize, flags: u32) -> u32;
    fn waveInPrepareHeader(h: isize, p: *mut Header, n: u32) -> u32;
    fn waveInAddBuffer(h: isize, p: *mut Header, n: u32) -> u32;
    fn waveInStart(h: isize) -> u32;
    fn waveInReset(h: isize) -> u32;
    fn waveInUnprepareHeader(h: isize, p: *mut Header, n: u32) -> u32;
    fn waveInClose(h: isize) -> u32;
}

struct Block {
    header: Box<UnsafeCell<Header>>,
    data: Box<[UnsafeCell<u8>]>,
    queued: bool,
}

impl Block {
    fn new() -> Self {
        let data: Box<[_]> = (0..BLOCK_BYTES).map(|_| UnsafeCell::new(0u8)).collect();
        let header = Box::new(UnsafeCell::new(Header {
            data: data.as_ptr().cast::<u8>().cast_mut(),
            len: BLOCK_BYTES as u32, recorded: 0, user: 0, flags: 0, loops: 0,
            next: std::ptr::null_mut(), reserved: 0,
        }));
        Self { header, data, queued: false }
    }

    fn header(&self) -> *mut Header { self.header.get() }

    fn done(&self) -> bool {
        // WinMM owns the header and data until WHDR_DONE is set.
        let flags = unsafe { std::ptr::read_volatile(std::ptr::addr_of!((*self.header()).flags)) };
        if flags & 1 == 0 { return false; }
        fence(Ordering::Acquire);
        true
    }

    fn append_returned(&self, out: &mut Vec<u8>) -> f32 {
        // Only called after WHDR_DONE or waveInReset has returned the buffer.
        let recorded = unsafe { std::ptr::read_volatile(std::ptr::addr_of!((*self.header()).recorded)) };
        let len = usable_bytes(recorded, self.data.len().min(CAPACITY - out.len()));
        let bytes = unsafe { std::slice::from_raw_parts(self.data.as_ptr().cast::<u8>(), len) };
        let level = pcm_level(bytes);
        out.extend_from_slice(bytes);
        level
    }
}

pub struct Recording {
    h: isize,
    blocks: VecDeque<Block>,
    data: Vec<u8>,
    level: f32,
    failed: bool,
}

impl Recording {
    pub fn start() -> Result<Self, String> {
        let f = Format {
            tag: 1, channels: 1, rate: RATE, bytes: BYTES_PER_SECOND as u32,
            align: FRAME as u16, bits: i16::BITS as u16, extra: 0,
        };
        let mut h = 0;
        if unsafe { waveInOpen(&mut h, u32::MAX, &f, 0, 0, 0) } != 0 {
            return Err(t!("Микрофон недоступен", "Microphone unavailable", tw: "麥克風無法使用", zh: "麦克风不可用").into());
        }
        let mut rec = Self { h, blocks: VecDeque::new(), data: Vec::new(), level: 0.0, failed: false };
        let size = size_of::<Header>() as u32;
        for _ in 0..BLOCK_COUNT {
            let mut block = Block::new();
            if unsafe { waveInPrepareHeader(h, block.header(), size) } != 0 {
                return Err(t!("Не удалось подготовить аудио", "Cannot prepare audio", tw: "無法準備音訊", zh: "无法准备音频").into());
            }
            let added = unsafe { waveInAddBuffer(h, block.header(), size) } == 0;
            block.queued = added;
            rec.blocks.push_back(block);
            if !added {
                return Err(t!("Не удалось подготовить аудио", "Cannot prepare audio", tw: "無法準備音訊", zh: "无法准备音频").into());
            }
        }
        if unsafe { waveInStart(h) } != 0 {
            return Err(t!("Не удалось запустить микрофон", "Cannot start microphone", tw: "無法啟動麥克風", zh: "无法启动麦克风").into());
        }
        Ok(rec)
    }

    pub fn level(&mut self) -> f32 {
        let mut latest = None;
        for _ in 0..self.blocks.len() {
            if !self.blocks.front().is_some_and(Block::done) || self.data.len() >= CAPACITY { break; }
            let mut block = self.blocks.pop_front().unwrap();
            block.queued = false;
            latest = Some(block.append_returned(&mut self.data));
            if self.data.len() < CAPACITY {
                unsafe {
                    (*block.header()).recorded = 0;
                    (*block.header()).flags &= !1;
                }
                block.queued = unsafe { waveInAddBuffer(self.h, block.header(), size_of::<Header>() as u32) } == 0;
                if !block.queued {
                    self.failed = true;
                }
            }
            self.blocks.push_back(block);
            if self.failed { break; }
        }
        if let Some(level) = latest { self.level = level; }
        self.level
    }

    pub fn full(&self) -> bool { self.failed || self.data.len() >= CAPACITY }

    pub fn finish(mut self) -> Vec<u8> {
        self.close();
        std::mem::take(&mut self.data)
    }

    fn close(&mut self) {
        if self.h == 0 { return; }
        unsafe { waveInReset(self.h); }
        for block in self.blocks.drain(..) {
            if block.queued && block.done() && self.data.len() < CAPACITY {
                block.append_returned(&mut self.data);
            }
            unsafe { waveInUnprepareHeader(self.h, block.header(), size_of::<Header>() as u32); }
        }
        unsafe { waveInClose(self.h); }
        self.h = 0;
    }
}

impl Drop for Recording {
    fn drop(&mut self) { self.close(); }
}

fn usable_bytes(recorded: u32, capacity: usize) -> usize {
    let bytes = (recorded as usize).min(capacity);
    bytes - bytes % FRAME
}

fn pcm_level(bytes: &[u8]) -> f32 {
    let mut count = 0usize;
    let mut energy = 0.0f64;
    for frame in bytes.chunks_exact(FRAME) {
        let sample = i16::from_le_bytes([frame[0], frame[1]]) as f64 / 32768.0;
        energy += sample * sample;
        count += 1;
    }
    if count == 0 || energy == 0.0 { return 0.0; }
    let db = 20.0 * (energy / count as f64).sqrt().log10();
    ((db + 55.0) / 43.0).clamp(0.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finish_keeps_only_complete_pcm_frames() {
        assert_eq!(CAPACITY, 115_200_000);
        assert_eq!(MIN_BYTES, 3_200);
        assert_eq!(usable_bytes(115_199_999, CAPACITY), 115_199_998);
        assert_eq!(usable_bytes(115_200_002, CAPACITY), CAPACITY);
    }
    #[test]
    fn rms_tracks_signal_and_ignores_silence() {
        let signal = |v: i16| v.to_le_bytes().repeat(100);
        assert_eq!(pcm_level(&[]), 0.0);
        assert_eq!(pcm_level(&signal(0)), 0.0);
        assert_eq!(pcm_level(&signal(1)), 0.0);
        assert!(pcm_level(&signal(1000)) > pcm_level(&signal(100)));
        assert!(pcm_level(&signal(30000)) > 0.95);
        assert_eq!(pcm_level(&[1]), 0.0);
    }
}
