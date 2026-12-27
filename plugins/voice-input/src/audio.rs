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
    fn waveInOpen(
        h: *mut isize,
        id: u32,
        f: *const Format,
        cb: usize,
        inst: usize,
        flags: u32,
    ) -> u32;
    fn waveInPrepareHeader(h: isize, p: *mut Header, n: u32) -> u32;
    fn waveInAddBuffer(h: isize, p: *mut Header, n: u32) -> u32;
    fn waveInStart(h: isize) -> u32;
    fn waveInReset(h: isize) -> u32;
    fn waveInUnprepareHeader(h: isize, p: *mut Header, n: u32) -> u32;
    fn waveInClose(h: isize) -> u32;
}
pub struct Recording {
    h: isize,
    header: Box<Header>,
    data: Vec<u8>,
}
impl Recording {
    pub fn start() -> Result<Self, String> {
        unsafe {
            let f = Format {
                tag: 1,
                channels: 1,
                rate: 16000,
                bytes: 32000,
                align: 2,
                bits: 16,
                extra: 0,
            };
            let mut h = 0;
            if waveInOpen(&mut h, u32::MAX, &f, 0, 0, 0) != 0 {
                return Err(t!("Microphone unavailable", "Microphone unavailable", tw: "麥克風無法使用").into());
            }
            let mut data = vec![0u8; 32000 * 30];
            let mut header = Box::new(Header {
                data: data.as_mut_ptr(),
                len: data.len() as u32,
                recorded: 0,
                user: 0,
                flags: 0,
                loops: 0,
                next: std::ptr::null_mut(),
                reserved: 0,
            });
            let size = std::mem::size_of::<Header>() as u32;
            if waveInPrepareHeader(h, &mut *header, size) != 0 {
                waveInClose(h);
                return Err(t!("Cannot prepare audio", "Cannot prepare audio", tw: "無法準備音訊").into());
            }
            if waveInAddBuffer(h, &mut *header, size) != 0 || waveInStart(h) != 0 {
                waveInReset(h);
                waveInUnprepareHeader(h, &mut *header, size);
                waveInClose(h);
                return Err(t!("Cannot start microphone", "Cannot start microphone", tw: "無法啟動麥克風").into());
            }
            Ok(Self { h, header, data })
        }
    }
    pub fn full(&self) -> bool {
        unsafe { std::ptr::read_volatile(std::ptr::addr_of!(self.header.flags)) & 1 != 0 }
    }
    pub fn finish(mut self) -> Vec<u8> {
        unsafe {
            waveInReset(self.h);
            let n = (self.header.recorded as usize).min(self.data.len());
            waveInUnprepareHeader(
                self.h,
                &mut *self.header,
                std::mem::size_of::<Header>() as u32,
            );
            waveInClose(self.h);
            self.data.truncate(n);
            self.data
        }
    }
}
