//! Start's icons kept on disk between runs: the shell needs up to seconds for one of them, all of them together ten.
//! A kept icon is shown at once and compared with the shell's later (`appicons`).

use super::*;
use std::io::Write;

const MAGIC: &[u8; 8] = b"WRICONS1";
const MOST: usize = 512; // pixels a side, and with it what a damaged file can ask for

/// The picture of one icon: the size it was asked for at, its own size and its BGRA pixels.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Kept {
    pub(super) asked: i32,
    pub(super) w: i32,
    pub(super) h: i32,
    pub(super) px: Vec<u8>,
}

impl Kept {
    pub(super) unsafe fn of(ic: HICON, asked: i32) -> Option<Kept> {
        let (w, h, px) = crate::mac::icon_pixels(ic)?;
        (w as usize <= MOST && h as usize <= MOST).then_some(Kept { asked, w, h, px })
    }

    pub(super) unsafe fn icon(&self) -> HICON {
        let mask = vec![0u8; (self.w as usize).div_ceil(16) * 2 * self.h as usize];
        let mask = CreateBitmap(self.w, self.h, 1, 1, mask.as_ptr() as _);
        let color = CreateBitmap(self.w, self.h, 1, 32, self.px.as_ptr() as _);
        let ic = if mask.is_null() || color.is_null() { null_mut() } else { CreateIconIndirect(&ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color }) };
        for b in [mask, color] {
            if !b.is_null() { DeleteObject(b); }
        }
        ic
    }
}

pub(super) type Pictures = HashMap<Vec<u16>, Kept>;

pub(super) fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("WinRust").join("start-icons.bin"))
}

/// The pictures in `data`; a damaged file gives what is whole before the damage.
pub(super) fn parse(data: &[u8]) -> Pictures {
    fn take<'a>(d: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (a, b) = d.split_at_checked(n)?;
        *d = b;
        Some(a)
    }
    fn num(d: &mut &[u8]) -> Option<usize> { Some(u32::from_le_bytes(take(d, 4)?.try_into().ok()?) as usize) }
    fn one(d: &mut &[u8]) -> Option<(Vec<u16>, Kept)> {
        let [n, asked, w, h] = [num(d)?, num(d)?, num(d)?, num(d)?];
        if n > 32768 || asked > MOST || !(1..=MOST).contains(&w) || !(1..=MOST).contains(&h) { return None; }
        let path = take(d, n * 2)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let px = take(d, w * h * 4)?.to_vec();
        Some((path, Kept { asked: asked as i32, w: w as i32, h: h as i32, px }))
    }
    let Some(mut d) = data.strip_prefix(MAGIC.as_slice()) else { return Pictures::new() };
    std::iter::from_fn(|| one(&mut d)).collect()
}

pub(super) fn load() -> Pictures {
    file().and_then(|f| std::fs::read(f).ok()).map(|d| parse(&d)).unwrap_or_default()
}

/// Puts `all` on the disk, without the shortcuts that are gone.
pub(super) fn keep(mut all: Pictures) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap();
    all.retain(|p, _| { let p = crate::wstr_of(p); p.starts_with("shell:") || std::path::Path::new(&p).exists() });
    if let Some(file) = file().filter(|_| !cfg!(test)) { let _ = save(&file, &all); }
}

/// Writes `all` beside `file` and puts it in its place, so a crash leaves the old one whole.
pub(super) fn save(file: &std::path::Path, all: &Pictures) -> std::io::Result<()> {
    if let Some(dir) = file.parent() { std::fs::create_dir_all(dir)?; }
    let new = file.with_extension("new");
    let mut f = std::io::BufWriter::new(std::fs::File::create(&new)?);
    f.write_all(MAGIC)?;
    for (path, k) in all {
        for n in [path.len() as i32, k.asked, k.w, k.h] { f.write_all(&n.to_le_bytes())?; }
        for c in path { f.write_all(&c.to_le_bytes())?; }
        f.write_all(&k.px)?;
    }
    f.into_inner().map_err(|e| e.into_error())?;
    std::fs::rename(new, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Pictures {
        (1..4u16).map(|i| (vec![i + 64, 0], Kept { asked: 48, w: 2, h: i as i32, px: vec![i as u8 * 40; 8 * i as usize] })).collect()
    }

    #[test]
    fn pictures_come_back_from_the_file_as_they_were() {
        let dir = std::env::temp_dir().join(format!("winrust-icons-{}", std::process::id()));
        let f = dir.join("i.bin");
        save(&f, &sample()).unwrap();
        save(&f, &sample()).unwrap(); // over the old one
        let data = std::fs::read(&f).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(parse(&data), sample());
        // cut anywhere: no panic, and only whole pictures
        for n in 0..data.len() {
            assert!(parse(&data[..n]).iter().all(|(p, k)| sample().get(p) == Some(k)));
        }
        assert!(parse(b"something else").is_empty());
        let mut huge = MAGIC.to_vec();
        huge.extend([255u8; 64]);
        assert!(parse(&huge).is_empty());
    }

    #[test]
    fn an_icon_made_from_a_picture_has_its_pixels() {
        let px: Vec<u8> = (0..16 * 16).flat_map(|i| [i as u8, 90, 200, if i % 3 == 0 { 0 } else { 255 }]).collect();
        let k = Kept { asked: 16, w: 16, h: 16, px };
        unsafe {
            let ic = k.icon();
            assert!(!ic.is_null());
            assert_eq!(Kept::of(ic, 16), Some(k));
            DestroyIcon(ic);
        }
    }
}
