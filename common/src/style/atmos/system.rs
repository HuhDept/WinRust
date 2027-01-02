//! Shell preferences are independent of presets and of the legacy atmosphere file.
use super::Theme;
const FOLDER_COLORS: [u32;5] = [super::hex(0x53B559),super::hex(0x66B7EE),super::hex(0xE9A94C),super::hex(0xB192EE),super::hex(0xD97757)];
use std::{io::{self, Read}, sync::{OnceLock, atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}}};

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct Options {
    pub icons: bool,
    pub explorer: bool,
    /// Zero follows the preset. The remaining entries index FOLDER_COLORS starting at one.
    pub folder: u8,
}

impl Default for Options {
    fn default() -> Self { Self { icons:true, explorer:true, folder:0 } }
}

impl Options {
    fn pack(self) -> u32 {
        self.icons as u32 | ((self.explorer as u32)<<1) | ((self.folder as u32)<<8)
    }
    fn unpack(n:u32) -> Self {
        Self { icons:n&1!=0, explorer:n&2!=0, folder:(n>>8) as u8 }
    }
    fn text(self) -> String {
        format!("icons={}\nexplorer={}\nfolder={}\n",self.icons,self.explorer,self.folder)
    }
    fn parse(text:&str) -> Option<Self> {
        let mut opt=Self::default();
        for line in text.lines() {
            let (k,v)=line.split_once('=')?;
            match k {
                "icons"=>opt.icons=v.parse().ok()?,
                "explorer"=>opt.explorer=v.parse().ok()?,
                "folder"=>opt.folder=v.parse().ok()?,
                _=>continue,
            }
        }
        (opt.folder as usize<=FOLDER_COLORS.len()).then_some(opt)
    }
    pub fn folder_ink(self, accent:u32) -> u32 {
        self.folder.checked_sub(1).and_then(|i| FOLDER_COLORS.get(i as usize)).copied().unwrap_or(accent)
    }
}

fn path() -> Option<std::path::PathBuf> { Some(super::path()?.with_file_name("explorer-appearance.txt")) }
fn read() -> Option<Options> {
    let mut text=String::new();
    std::fs::File::open(path()?).ok()?.take(1025).read_to_string(&mut text).ok()?;
    if text.len()>1024 {return None;}
    Options::parse(&text)
}
fn slot() -> &'static AtomicU32 {
    static DATA:OnceLock<AtomicU32>=OnceLock::new();
    DATA.get_or_init(||AtomicU32::new(read().unwrap_or_default().pack()))
}
pub fn options() -> Options { Options::unpack(slot().load(Relaxed)) }
pub(super) fn reload() { slot().store(read().unwrap_or_default().pack(),Relaxed); }
pub fn save(opt:Options) -> io::Result<()> {
    if opt.folder as usize>FOLDER_COLORS.len() {return Err(io::ErrorKind::InvalidInput.into());}
    let file=path().ok_or(io::ErrorKind::NotFound)?;
    super::super::write_atomic_bytes(&file,opt.text().as_bytes())?;
    slot().store(opt.pack(),Relaxed);
    super::super::broadcast();
    Ok(())
}

static EXPLORER:AtomicBool=AtomicBool::new(false);
pub fn set_explorer_host() { EXPLORER.store(true,Relaxed); }
pub(super) fn hide_explorer() -> bool { EXPLORER.load(Relaxed) && !options().explorer }
pub fn icon_theme() -> Option<&'static Theme> {
    if options().icons { super::raw_theme() } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_switches_and_color_roundtrip() {
        for icons in [false,true] { for explorer in [false,true] {
            for folder in 0..=FOLDER_COLORS.len() as u8 {
                let v=Options {icons,explorer,folder};
                assert_eq!(Options::parse(&v.text()),Some(v));
                assert_eq!(Options::unpack(v.pack()),v);
                assert_eq!(v.folder_ink(42),if folder==0 {42} else {FOLDER_COLORS[folder as usize-1]});
            }
        }}
        assert_eq!(Options::parse(""),Some(Options::default()));
        assert!(Options::parse("icons=maybe").is_none());
        assert!(Options::parse("folder=255").is_none());
    }
}
