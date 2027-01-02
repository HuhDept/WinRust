//! Zero-temp-file HTTP/1.1 chunked Store-mode ZIP streamer for one-tap "Download all" over LAN.
use std::{
    collections::HashSet,
    io::{self, Read, Write},
    net::TcpStream,
    path::Path,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::{Duration, Instant},
};
use crate::{exact, zipx};
use super::{page::{percent_encode_utf8, sanitize_win_filename}, session::SharedFile};

const U32_MAX: u64 = 0xFFFF_FFFF;
const READ_BUF: usize = 256 * 1024;
const CHUNK_CAP: usize = 64 * 1024;
const WRITE_STEP_TIMEOUT: Duration = Duration::from_secs(2);
const WRITE_STALL_LIMIT: Duration = Duration::from_secs(15);

fn le16(v: &mut Vec<u8>, x: u16) { v.extend_from_slice(&x.to_le_bytes()); }
fn le32(v: &mut Vec<u8>, x: u32) { v.extend_from_slice(&x.to_le_bytes()); }
fn le64(v: &mut Vec<u8>, x: u64) { v.extend_from_slice(&x.to_le_bytes()); }

/// Socket writer that bounds stalled downloads and wakes promptly when `stop` is set.
pub(super) struct StoppableWriter<'a> {
    stream: &'a mut TcpStream,
    stop: &'a AtomicBool,
}

impl<'a> StoppableWriter<'a> {
    pub(super) fn new(stream: &'a mut TcpStream, stop: &'a AtomicBool) -> Self {
        let _ = stream.set_write_timeout(Some(WRITE_STEP_TIMEOUT));
        Self { stream, stop }
    }
}

impl Write for StoppableWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let start = Instant::now();
        loop {
            if self.stop.load(Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
            }
            match self.stream.write(buf) {
                Ok(n) => return Ok(n),
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                    if start.elapsed() >= WRITE_STALL_LIMIT {
                        return Err(io::Error::new(io::ErrorKind::TimedOut, "write stalled"));
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> { self.stream.flush() }
}

/// Picks a clean `.zip` download filename from the shared folder prefix or target directory.
pub(super) fn archive_name(items: &[SharedFile], save_dir: &Path) -> String {
    let common_root = items.first().and_then(|first| {
        let root = first.rel_name.split('/').next().filter(|r| !r.is_empty() && first.rel_name.contains('/'))?;
        items.iter().all(|it| it.rel_name.starts_with(root) && it.rel_name.as_bytes().get(root.len()) == Some(&b'/')).then_some(root)
    });
    let raw = common_root
        .map(str::to_string)
        .or_else(|| save_dir.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    match sanitize_win_filename(&raw, 180) {
        Some(base) => format!("{base}.zip"),
        None => "WinRust-LAN.zip".into(),
    }
}

/// Normalizes a relative ZIP entry path and deduplicates case-insensitive collisions.
pub(super) fn unique_entry_name(raw_rel: &str, used: &mut HashSet<String>) -> String {
    let norm = raw_rel.replace('\\', "/");
    let parts: Vec<&str> = norm.split('/').filter(|s| !s.is_empty() && *s != "." && *s != "..").collect();
    let candidate = if parts.is_empty() { "file".to_string() } else { parts.join("/") };
    if used.insert(candidate.to_lowercase()) { return candidate; }
    let (dir, leaf) = match candidate.rsplit_once('/') {
        Some((d, f)) => (Some(d), f),
        None => (None, candidate.as_str()),
    };
    let (stem, ext) = match leaf.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (leaf, String::new()),
    };
    for n in 2usize.. {
        let next = match dir {
            Some(d) => format!("{d}/{stem} ({n}){ext}"),
            None => format!("{stem} ({n}){ext}"),
        };
        if used.insert(next.to_lowercase()) { return next; }
    }
    unreachable!()
}

struct ChunkedWriter<'a, W: Write> {
    inner: &'a mut W,
    buf: Vec<u8>,
}

impl<'a, W: Write> ChunkedWriter<'a, W> {
    fn new(inner: &'a mut W) -> Self { Self { inner, buf: Vec::with_capacity(CHUNK_CAP) } }

    fn write_chunk(&mut self, data: &[u8]) -> io::Result<()> {
        if data.is_empty() { return Ok(()); }
        write!(self.inner, "{:x}\r\n", data.len())?;
        self.inner.write_all(data)?;
        self.inner.write_all(b"\r\n")
    }

    fn flush_buf(&mut self) -> io::Result<()> {
        if self.buf.is_empty() { return Ok(()); }
        write!(self.inner, "{:x}\r\n", self.buf.len())?;
        self.inner.write_all(&self.buf)?;
        self.inner.write_all(b"\r\n")?;
        self.buf.clear();
        Ok(())
    }

    fn finish(mut self) -> io::Result<()> {
        self.flush_buf()?;
        self.inner.write_all(b"0\r\n\r\n")?;
        self.inner.flush()
    }
}

impl<W: Write> Write for ChunkedWriter<'_, W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.is_empty() { return Ok(0); }
        if data.len() >= CHUNK_CAP {
            self.flush_buf()?;
            self.write_chunk(data)?;
            return Ok(data.len());
        }
        if self.buf.len() + data.len() > CHUNK_CAP { self.flush_buf()?; }
        self.buf.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flush_buf()?;
        self.inner.flush()
    }
}

struct CdEntry {
    name: String,
    time: (u16, u16),
    crc: u32,
    size: u64,
    offset: u64,
    z64_dd: bool,
}

fn put<W: Write>(w: &mut W, pos: &mut u64, data: &[u8]) -> io::Result<()> {
    w.write_all(data)?;
    *pos += data.len() as u64;
    Ok(())
}

/// Streams a Store-mode (method 0) ZIP archive straight into `w` with zero temporary disk usage.
pub(super) fn write_stored_zip<W: Write>(w: &mut W, items: &[SharedFile], stop: &AtomicBool) -> io::Result<()> {
    let (mut pos, mut cd, mut used) = (0u64, Vec::with_capacity(items.len()), HashSet::new());
    let mut buf = vec![0u8; READ_BUF];

    for item in items {
        if stop.load(Relaxed) { return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped")); }
        let Ok(mut f) = exact::File::open(&item.full_path) else { continue };
        let expected_len = f.metadata().map(|m| m.len()).unwrap_or(item.size);
        let time = zipx::dos_time(&item.full_path);
        let name = unique_entry_name(&item.rel_name, &mut used);
        let offset = pos;
        let z64_dd = expected_len >= U32_MAX;

        let mut lh = Vec::with_capacity(64 + name.len());
        le32(&mut lh, 0x0403_4b50);
        le16(&mut lh, if z64_dd { 45 } else { 20 });
        le16(&mut lh, 0x0808); // UTF-8 names + data descriptor
        le16(&mut lh, 0);      // Store (no compression)
        le16(&mut lh, time.0);
        le16(&mut lh, time.1);
        le32(&mut lh, 0);
        le32(&mut lh, if z64_dd { U32_MAX as u32 } else { 0 });
        le32(&mut lh, if z64_dd { U32_MAX as u32 } else { 0 });
        le16(&mut lh, name.len() as u16);
        le16(&mut lh, if z64_dd { 20 } else { 0 });
        lh.extend_from_slice(name.as_bytes());
        if z64_dd {
            le16(&mut lh, 1); le16(&mut lh, 16); le64(&mut lh, 0); le64(&mut lh, 0);
        }
        put(w, &mut pos, &lh)?;

        let (mut crc, mut total) = (0u32, 0u64);
        loop {
            if stop.load(Relaxed) { return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped")); }
            let cap = if z64_dd { buf.len() } else { ((U32_MAX - 1).saturating_sub(total) as usize).min(buf.len()) };
            if cap == 0 { break; }
            let n = f.read(&mut buf[..cap])?;
            if n == 0 { break; }
            crc = zipx::crc32(crc, &buf[..n]);
            put(w, &mut pos, &buf[..n])?;
            total += n as u64;
        }

        let mut dd = Vec::with_capacity(24);
        le32(&mut dd, 0x0807_4b50);
        le32(&mut dd, crc);
        if z64_dd { le64(&mut dd, total); le64(&mut dd, total); }
        else { le32(&mut dd, total as u32); le32(&mut dd, total as u32); }
        put(w, &mut pos, &dd)?;
        cd.push(CdEntry { name, time, crc, size: total, offset, z64_dd });
    }

    write_central_directory(w, &mut pos, &cd)
}

fn write_central_directory<W: Write>(w: &mut W, pos: &mut u64, cd: &[CdEntry]) -> io::Result<()> {
    let start = *pos;
    let mut v = Vec::new();
    for e in cd {
        let (big_sz, big_off) = (e.size >= U32_MAX, e.offset >= U32_MAX);
        let mut extra = Vec::new();
        if big_sz { le64(&mut extra, e.size); le64(&mut extra, e.size); }
        if big_off { le64(&mut extra, e.offset); }
        le32(&mut v, 0x0201_4b50);
        le16(&mut v, 45 | (10 << 8));
        le16(&mut v, if e.z64_dd || !extra.is_empty() { 45 } else { 20 });
        le16(&mut v, 0x0808);
        le16(&mut v, 0);
        le16(&mut v, e.time.0);
        le16(&mut v, e.time.1);
        le32(&mut v, e.crc);
        le32(&mut v, if big_sz { U32_MAX as u32 } else { e.size as u32 });
        le32(&mut v, if big_sz { U32_MAX as u32 } else { e.size as u32 });
        le16(&mut v, e.name.len() as u16);
        le16(&mut v, if extra.is_empty() { 0 } else { extra.len() as u16 + 4 });
        le16(&mut v, 0); le16(&mut v, 0); le16(&mut v, 0);
        le32(&mut v, 0x20);
        le32(&mut v, if big_off { U32_MAX as u32 } else { e.offset as u32 });
        v.extend_from_slice(e.name.as_bytes());
        if !extra.is_empty() {
            le16(&mut v, 1); le16(&mut v, extra.len() as u16); v.extend_from_slice(&extra);
        }
    }
    let (n, size) = (cd.len() as u64, v.len() as u64);
    let z64 = n >= 0xFFFF || start >= U32_MAX || size >= U32_MAX;
    if z64 {
        let z_off = start + size;
        le32(&mut v, 0x0606_4b50); le64(&mut v, 44); le16(&mut v, 45); le16(&mut v, 45);
        le32(&mut v, 0); le32(&mut v, 0);
        le64(&mut v, n); le64(&mut v, n); le64(&mut v, size); le64(&mut v, start);
        le32(&mut v, 0x0706_4b50); le32(&mut v, 0); le64(&mut v, z_off); le32(&mut v, 1);
    }
    le32(&mut v, 0x0605_4b50); le16(&mut v, 0); le16(&mut v, 0);
    let sat = |x: u64, m: u64| if z64 { m } else { x };
    le16(&mut v, sat(n, 0xFFFF) as u16); le16(&mut v, sat(n, 0xFFFF) as u16);
    le32(&mut v, sat(size, U32_MAX) as u32); le32(&mut v, sat(start, U32_MAX) as u32);
    le16(&mut v, 0);
    put(w, pos, &v)
}

/// Serves all shared files as a single streamed Store-mode `.zip` download over chunked HTTP/1.1.
pub(super) fn serve_zip(stream: &mut TcpStream, items: &[SharedFile], save_dir: &Path, head_only: bool, stop: &AtomicBool) -> io::Result<()> {
    let zip_name = archive_name(items, save_dir);
    let hdr = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Disposition: attachment; filename*=UTF-8''{}\r\nTransfer-Encoding: chunked\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; sandbox\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        percent_encode_utf8(&zip_name)
    );
    let mut sw = StoppableWriter::new(stream, stop);
    sw.write_all(hdr.as_bytes())?;
    if head_only { return Ok(()); }
    let mut cw = ChunkedWriter::new(&mut sw);
    write_stored_zip(&mut cw, items, stop)?;
    cw.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs};

    fn decode_chunked(mut body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let nl = body.windows(2).position(|w| w == b"\r\n").expect("chunk size line");
            let len = usize::from_str_radix(std::str::from_utf8(&body[..nl]).unwrap().trim(), 16).unwrap();
            body = &body[nl + 2..];
            if len == 0 { break; }
            out.extend_from_slice(&body[..len]);
            assert_eq!(&body[len..len + 2], b"\r\n");
            body = &body[len + 2..];
        }
        out
    }

    #[test]
    fn deduplicates_colliding_names_and_picks_clean_archive_name() {
        let mut used = HashSet::new();
        assert_eq!(unique_entry_name(r"Photos\A.jpg", &mut used), "Photos/A.jpg");
        assert_eq!(unique_entry_name("Photos/a.jpg", &mut used), "Photos/a (2).jpg");
        assert_eq!(unique_entry_name("../../evil/note.txt", &mut used), "evil/note.txt");
        assert_eq!(unique_entry_name("../..", &mut used), "file");

        let mk = |rel: &str| SharedFile {
            index: 0, name: "x".into(), rel_name: rel.into(), full_path: Path::new("x").into(),
            size: 1, size_text: "1 B".into(), is_media: false,
        };
        assert_eq!(archive_name(&[mk("Album/1.jpg"), mk("Album/sub/2.jpg")], Path::new(r"C:\Dir")), "Album.zip");
        assert_eq!(archive_name(&[mk("a.txt"), mk("b.txt")], Path::new(r"C:\My Docs")), "My Docs.zip");
        assert_eq!(archive_name(&[mk("a.txt")], Path::new(r"C:\")), "WinRust-LAN.zip");
        assert_eq!(archive_name(&[mk("CON/a.txt")], Path::new(r"C:\Dir")), "_CON.zip");
    }

    #[test]
    fn streams_valid_stored_zip_over_http_extractable_by_zipx_including_unicode_and_exact_paths() {
        let dir = env::temp_dir().join(format!("rx-lan-zip-{}", std::process::id()));
        let _ = fs::remove_dir_all(format!(r"\\?\{}", dir.display()));
        let src = dir.join("ShareRoot");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.txt"), b"hello root").unwrap();
        fs::write(src.join("sub").join("中文.txt"), "你好世界".as_bytes()).unwrap();
        let dotted = src.join("foo.");
        fs::write(src.join("foo"), b"neighbor-plain").unwrap();
        fs::write(exact::exact(&dotted), b"exact-dot-data").unwrap();

        let running = crate::lan_qr::start(std::slice::from_ref(&src), dir.clone(), 0).unwrap();
        let url = &running.payload.nics[0].url;
        let host_port = url.strip_prefix("http://").unwrap().split('/').next().unwrap();
        let port: u16 = host_port.rsplit(':').next().unwrap().parse().unwrap();
        let path = &url[url.find("/s/").unwrap()..];

        // 1. Transfer page links "Download all" directly to /all.zip
        let mut s_page = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s_page, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
        let mut page_txt = String::new();
        s_page.read_to_string(&mut page_txt).unwrap();
        assert!(page_txt.contains(&format!(r#"href="{path}/all.zip""#)));

        // 2. HEAD /all.zip returns headers only
        let mut s_head = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s_head, "HEAD {path}/all.zip HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
        let mut head_raw = Vec::new();
        s_head.read_to_end(&mut head_raw).unwrap();
        let head_str = String::from_utf8_lossy(&head_raw);
        assert!(head_str.starts_with("HTTP/1.1 200 OK"));
        assert!(head_str.contains("Content-Type: application/zip"));
        assert!(head_str.contains("filename*=UTF-8''ShareRoot.zip"));
        assert!(head_str.ends_with("\r\n\r\n"));

        // 3. GET /all.zip streams chunked Store-mode ZIP that zipx::extract unpacks cleanly
        let mut s_zip = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s_zip, "GET {path}/all.zip HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
        let mut raw = Vec::new();
        s_zip.read_to_end(&mut raw).unwrap();
        let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let hdr = std::str::from_utf8(&raw[..split]).unwrap();
        assert!(hdr.starts_with("HTTP/1.1 200 OK"));
        assert!(hdr.contains("Transfer-Encoding: chunked"));
        assert!(hdr.contains("X-Content-Type-Options: nosniff"));
        assert!(hdr.contains("Content-Security-Policy: default-src 'none'; sandbox"));

        let zip_bytes = decode_chunked(&raw[split + 4..]);
        assert!(zip_bytes.windows(14).any(|w| w == b"exact-dot-data"));
        let zip_path = dir.join("downloaded.zip");
        fs::write(&zip_path, &zip_bytes).unwrap();
        let out_dir = dir.join("unpacked");
        fs::create_dir_all(&out_dir).unwrap();
        zipx::extract(&zip_path, &out_dir, |_| {}, |_| true).unwrap();
        assert_eq!(fs::read(out_dir.join("ShareRoot").join("a.txt")).unwrap(), b"hello root");
        assert_eq!(fs::read(out_dir.join("ShareRoot").join("sub").join("中文.txt")).unwrap(), "你好世界".as_bytes());
        assert_eq!(fs::read(out_dir.join("ShareRoot").join("foo")).unwrap(), b"neighbor-plain");

        running.session.shutdown();

        // 4. Empty session returns 404 for /all.zip
        let empty = crate::lan_qr::start(&[], dir.clone(), 0).unwrap();
        let eurl = &empty.payload.nics[0].url;
        let eport: u16 = eurl.strip_prefix("http://").unwrap().split('/').next().unwrap().rsplit(':').next().unwrap().parse().unwrap();
        let epath = &eurl[eurl.find("/s/").unwrap()..];
        let mut s_empty = TcpStream::connect(("127.0.0.1", eport)).unwrap();
        write!(s_empty, "GET {epath}/all.zip HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
        let mut eresp = String::new();
        s_empty.read_to_string(&mut eresp).unwrap();
        assert!(eresp.starts_with("HTTP/1.1 404 Not Found"));
        empty.session.shutdown();

        let _ = fs::remove_dir_all(format!(r"\\?\{}", dir.display()));
    }
}
