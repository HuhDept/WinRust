//! Pictures of icons kept on disk between runs: the shell needs up to seconds for one icon, all of a list together ten.
//! A kept picture is shown at once and compared with the shell's later.
use std::{collections::HashMap, io::Write, path::{Path, PathBuf}};

const MAGIC: &[u8; 8] = b"WRICONS1";
pub const MOST: usize = 512; // pixels a side, and with it what a damaged file can ask for

/// The picture of one icon: the size it was asked for at, its own size and its BGRA pixels.
#[derive(Clone, PartialEq, Debug)]
pub struct Kept {
    pub asked: i32,
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}

/// By path, as UTF-16 (with or without the closing zero, as the caller has it).
pub type Pictures = HashMap<Vec<u16>, Kept>;

/// %LOCALAPPDATA%\WinRust\`name`.
pub fn file(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("WinRust").join(name))
}

/// The pictures in `data`; a damaged file gives what is whole before the damage.
pub fn parse(data: &[u8]) -> Pictures {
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

pub fn load(name: &str) -> Pictures {
    file(name).and_then(|f| std::fs::read(f).ok()).map(|d| parse(&d)).unwrap_or_default()
}

/// Writes `all` beside `file` and puts it in its place, so a crash leaves the old one whole.
pub fn save(file: &Path, all: &Pictures) -> std::io::Result<()> {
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
}
