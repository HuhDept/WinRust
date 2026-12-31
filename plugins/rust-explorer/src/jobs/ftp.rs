//! Native Rust FTP downloads for files copied from an `ftp://` folder.
//! Shell's `IFileOperation` FTP transfer can corrupt the heap on long copies, so bytes go through our own client.

use super::*;
use super::walk::{JobError, JobProduct, spawn};
use std::collections::HashSet;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;
use winrust_common::{tr, trf};

struct Remote { url: PathBuf, local: PathBuf, size_known: bool }

struct Reply { code: u16, text: String }

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\']) && !name.chars().any(char::is_control)
}

fn collect_children(url: &Path, local: &Path, out: &mut Vec<Remote>, p: &Arc<Progress>) -> Result<(), JobError> {
    let entries = crate::ftp::rows(url).map_err(|_| JobError::from(trf!("rust_explorer.couldn_t_open", url.to_string_lossy())))?;
    for e in entries {
        if !valid_name(&e.name) { continue; }
        let child = crate::ftp::join(url, &e.name);
        let lp = local.join(&e.name);
        if e.dir {
            std::fs::create_dir_all(&lp).map_err(|e| JobError::from(e.to_string()))?;
            collect_children(&child, &lp, out, p)?;
        } else {
            let size = e.size.unwrap_or(0);
            p.total_files.fetch_add(1, Ordering::Relaxed);
            p.total_bytes.fetch_add(size, Ordering::Relaxed);
            out.push(Remote { url: child, local: lp, size_known: e.size.is_some() });
        }
    }
    Ok(())
}

fn collect(sources: &[PathBuf], dir: &Path, out: &mut Vec<Remote>, p: &Arc<Progress>) -> Result<(), JobError> {
    let mut taken = HashSet::new();
    for src in sources {
        let is_dir = crate::ftp::is_dir(src).ok_or_else(|| JobError::from(trf!("rust_explorer.couldn_t_open", src.to_string_lossy())))?;
        let name = crate::ftp::file_name(src).ok_or_else(|| JobError::from(trf!("rust_explorer.couldn_t_open", src.to_string_lossy())))?;
        if !valid_name(&name) { continue; }
        let local = super::walk::free_name_beside(dir, &name, is_dir, &mut taken);
        if is_dir {
            std::fs::create_dir_all(&local).map_err(|e| JobError::from(e.to_string()))?;
            collect_children(src, &local, out, p)?;
        } else {
            p.total_files.fetch_add(1, Ordering::Relaxed);
            out.push(Remote { url: src.clone(), local, size_known: false });
        }
    }
    Ok(())
}

struct FtpClient { stream: TcpStream, reader: BufReader<TcpStream> }

impl FtpClient {
    fn read_reply(&mut self) -> io::Result<Reply> {
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 { return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "FTP connection closed")); }
        let code: u16 = line.get(..3).and_then(|s| s.parse().ok()).ok_or_else(|| io::Error::other("bad FTP reply"))?;
        let mut text = line.clone();
        let mut first = true;
        while line.as_bytes().get(3) == Some(&b'-') {
            line.clear();
            if self.reader.read_line(&mut line)? == 0 { break; }
            text = line.clone();
            first = false;
        }
        let _ = first;
        if line.as_bytes().first() == Some(&b'-') { return Err(io::Error::other("bad FTP reply")); }
        Ok(Reply { code, text: text.trim_end().to_string() })
    }

    fn cmd(&mut self, cmd: &str) -> io::Result<Reply> {
        if cmd.contains(['\r', '\n']) { return Err(io::Error::other("invalid FTP command")); }
        self.stream.write_all(cmd.as_bytes())?;
        self.stream.write_all(b"\r\n")?;
        self.stream.flush()?;
        self.read_reply()
    }

    fn connect(t: &crate::ftp::Target) -> io::Result<Self> {
        let addrs: Vec<SocketAddr> = (t.host.as_str(), t.port).to_socket_addrs()?.collect();
        let mut stream = None;
        let mut last = None;
        for addr in addrs {
            match TcpStream::connect_timeout(&addr, Duration::from_secs(8)) {
                Ok(s) => { stream = Some(s); break; }
                Err(e) => last = Some(e),
            }
        }
        let stream = stream.ok_or_else(|| last.unwrap_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "FTP connection failed")))?;
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        stream.set_write_timeout(Some(Duration::from_secs(30)))?;
        let reader = BufReader::new(stream.try_clone()?);
        let mut c = FtpClient { stream, reader };
        let r = c.read_reply()?;
        if r.code != 220 { return Err(io::Error::other(format!("FTP: {}", r.text))); }
        let r = c.cmd(&format!("USER {}", t.user))?;
        match r.code {
            230 | 202 => {}
            331 => {
                let r = c.cmd(&format!("PASS {}", t.pass))?;
                if r.code != 230 && r.code != 202 { return Err(io::Error::other(format!("FTP login: {}", r.text))); }
            }
            _ => return Err(io::Error::other(format!("FTP login: {}", r.text))),
        }
        let r = c.cmd("TYPE I")?;
        if !(200..300).contains(&r.code) { return Err(io::Error::other(format!("FTP TYPE: {}", r.text))); }
        Ok(c)
    }

    fn data(&mut self) -> io::Result<TcpStream> {
        let ip = self.stream.peer_addr()?.ip();
        let r = self.cmd("EPSV")?;
        let port = if r.code == 229 {
            parse_epsv(&r.text).ok_or_else(|| io::Error::other(format!("FTP EPSV: {}", r.text)))?
        } else {
            let r = self.cmd("PASV")?;
            if r.code != 227 { return Err(io::Error::other(format!("FTP PASV: {}", r.text))); }
            parse_pasv(&r.text).ok_or_else(|| io::Error::other(format!("FTP PASV: {}", r.text)))?
        };
        TcpStream::connect_timeout(&SocketAddr::new(ip, port), Duration::from_secs(8))
    }

    fn size(&mut self, path: &str) -> Option<u64> {
        let r = self.cmd(&format!("SIZE {path}")).ok()?;
        if r.code != 213 { return None; }
        r.text.split_whitespace().last()?.parse().ok()
    }

    fn download(&mut self, path: &str, local: &Path, p: &Progress, _size: u64) -> io::Result<bool> {
        let part = local.with_file_name(format!("{}.winrust-part", local.file_name().unwrap_or_default().to_string_lossy()));
        let mut data = self.data()?;
        let r = self.cmd(&format!("RETR {path}"))?;
        if r.code != 125 && r.code != 150 {
            let _ = data.shutdown(std::net::Shutdown::Both);
            return Err(io::Error::other(format!("FTP RETR: {}", r.text)));
        }
        let mut file = BufWriter::new(std::fs::File::create(&part)?);
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            if !p.wait() {
                drop(file);
                let _ = data.shutdown(std::net::Shutdown::Both);
                let _ = std::fs::remove_file(&part);
                return Ok(false);
            }
            let n = data.read(&mut buf)?;
            if n == 0 { break; }
            file.write_all(&buf[..n])?;
            p.bytes.fetch_add(n as u64, Ordering::Relaxed);
        }
        drop(data);
        file.flush()?;
        drop(file);
        let r = self.read_reply()?;
        if r.code != 226 && r.code != 250 {
            let _ = std::fs::remove_file(&part);
            return Err(io::Error::other(format!("FTP transfer: {}", r.text)));
        }
        if let Err(e) = std::fs::rename(&part, local) {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        Ok(true)
    }
}

fn parse_epsv(text: &str) -> Option<u16> {
    let start = text.find("|||")? + 3;
    let end = text[start..].find('|')?;
    text[start..start + end].parse().ok()
}

fn parse_pasv(text: &str) -> Option<u16> {
    let open = text.find('(')?;
    let close = text[open..].find(')')? + open;
    let nums: Vec<u16> = text[open + 1..close].split(',').filter_map(|s| s.trim().parse().ok()).collect();
    (nums.len() == 6).then(|| (nums[4] << 8) | nums[5])
}

pub fn download_ftp(h: isize, paths: Vec<PathBuf>, dir: PathBuf) -> bool {
    let what = tr!("rust_explorer.copying").to_string();
    spawn(h, what, move |p| {
        let mut items = Vec::new();
        collect(&paths, &dir, &mut items, p)?;
        if items.is_empty() { return Ok(JobProduct::None); }
        let mut client: Option<FtpClient> = None;
        let mut key = String::new();
        for item in &items {
            let t = crate::ftp::target(&item.url).ok_or_else(|| JobError::from(trf!("rust_explorer.couldn_t_open", item.url.to_string_lossy())))?;
            let k = format!("{}:{}:{}:{}", t.host, t.port, t.user, t.pass);
            if key != k {
                client = Some(FtpClient::connect(&t).map_err(|e| JobError::from(e.to_string()))?);
                key = k;
            }
            let c = client.as_mut().unwrap();
            let size = if item.size_known { 0 } else { c.size(&t.path).unwrap_or(0) };
            if size > 0 { p.total_bytes.fetch_add(size, Ordering::Relaxed); }
            p.set_current(&item.local);
            match c.download(&t.path, &item.local, p, size) {
                Ok(true) => { p.files.fetch_add(1, Ordering::Relaxed); }
                Ok(false) if p.cancelled() => return Ok(JobProduct::None),
                Ok(false) => {}
                Err(_) if p.cancelled() => { let _ = std::fs::remove_file(&item.local); return Ok(JobProduct::None); }
                Err(e) => return Err(JobError::from(e.to_string())),
            }
        }
        Ok(JobProduct::None)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passive_replies_parse_the_data_port() {
        assert_eq!(parse_epsv("229 Entering Extended Passive Mode (|||12345|)"), Some(12345));
        assert_eq!(parse_pasv("227 Entering Passive Mode (127,0,0,1,48,57)"), Some(12345));
        assert_eq!(parse_epsv("229 broken"), None);
    }
}
