//! Pure HTTP/1.1 bidirectional request handling, filename sanitization, byte-range streaming, and staged uploads.
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    net::TcpStream,
    path::Path,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::{Duration, Instant},
};
use crate::{exact, wm::WM_QR_PENDING};
use super::{
    page::{escape_json, percent_decode_utf8, percent_encode_utf8, render_page, render_state_json, sanitize_win_filename},
    session::{PendingUpload, ShareSession, SharedFile, UploadReceipt, UploadState, UploadWorkerGuard, format_bytes, is_media},
    zip_stream::{self, StoppableWriter},
};

const MAX_PENDING: usize = 50;
const MAX_UPLOAD_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB per file
const MAX_UPLOAD_NAME_UNITS: usize = 200; // leaves room for ` (N)` suffix under Windows' 255-unit limit
const HEADER_DEADLINE: Duration = Duration::from_secs(10);
const UPLOAD_DEADLINE: Duration = Duration::from_secs(300);
const UPLOAD_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const UPLOAD_POLL_STEP: Duration = Duration::from_millis(500);
const DEFAULT_WRITE_TIMEOUT: Duration = Duration::from_secs(15);
const STREAM_BUF: usize = 256 * 1024;

static UPLOAD_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn sanitize_upload_name(raw: &str) -> Option<String> {
    let decoded = percent_decode_utf8(raw);
    let base = decoded.rsplit(['/', '\\']).next().unwrap_or("").trim();
    sanitize_win_filename(base, MAX_UPLOAD_NAME_UNITS)
}

fn read_headers(stream: &mut TcpStream) -> Option<(Vec<u8>, usize)> {
    let deadline = Instant::now() + HEADER_DEADLINE;
    let mut head_buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 2048];
    loop {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() { return None; }
        let _ = stream.set_read_timeout(Some(rem));
        match stream.read(&mut tmp) {
            Ok(0) | Err(_) => return None,
            Ok(n) => {
                head_buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = head_buf.windows(4).position(|w| w == b"\r\n\r\n") { return Some((head_buf, pos + 4)); }
                if head_buf.len() > 32768 { return None; }
            }
        }
    }
}

fn strip_session_path<'a>(path: &'a str, token: &str) -> Option<&'a str> {
    let s = path.strip_prefix("/s/")?;
    let (cand, rest) = s.split_once('/').unwrap_or((s, ""));
    let diff = cand.bytes().zip(token.bytes()).fold(0u8, |acc, (a, b)| acc | std::hint::black_box(a ^ b));
    (cand.len() == token.len() && diff == 0).then_some(rest)
}

pub(super) fn handle_client(mut stream: TcpStream, sess: &ShareSession) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(DEFAULT_WRITE_TIMEOUT));
    let Some((head_buf, body_start)) = read_headers(&mut stream) else { return };
    let req_txt = String::from_utf8_lossy(&head_buf[..body_start]);
    let mut lines = req_txt.lines();
    let Some(first) = lines.next() else { return };
    let mut parts = first.split_whitespace();
    let (Some(method), Some(raw_target)) = (parts.next(), parts.next()) else { return };

    let (mut range_hdr, mut content_len, mut expect_100) = (None, None, false);
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let (k, v) = (k.trim(), v.trim());
            if k.eq_ignore_ascii_case("range") { range_hdr = Some(v.to_string()); }
            else if k.eq_ignore_ascii_case("content-length") { content_len = v.parse::<u64>().ok(); }
            else if k.eq_ignore_ascii_case("expect") && v.eq_ignore_ascii_case("100-continue") { expect_100 = true; }
        }
    }

    let (path, query) = raw_target.split_once('?').unwrap_or((raw_target, ""));
    let Some(sub) = strip_session_path(path, &sess.token) else {
        let _ = write_simple(&mut stream, "404 Not Found", "text/plain", b"Not Found", method == "HEAD");
        return;
    };

    if (method == "PUT" || method == "POST") && sub == "upload" {
        let raw_name = query.split('&').find_map(|kv| kv.strip_prefix("name=")).unwrap_or("upload.bin");
        let Some(clean_name) = sanitize_upload_name(raw_name) else { let _ = write_simple(&mut stream, "400 Bad Request", "application/json", br#"{"ok":false,"error":"bad name"}"#, false); return; };
        let Some(total_len) = content_len else { let _ = write_simple(&mut stream, "411 Length Required", "application/json", br#"{"ok":false,"error":"no length"}"#, false); return; };
        if total_len > MAX_UPLOAD_BYTES { let _ = write_simple(&mut stream, "413 Payload Too Large", "application/json", br#"{"ok":false,"error":"too large"}"#, false); return; }
        if sess.pending.lock().unwrap_or_else(|e| e.into_inner()).len() >= MAX_PENDING { let _ = write_simple(&mut stream, "429 Too Many Requests", "application/json", br#"{"ok":false,"error":"queue full"}"#, false); return; }
        if !sess.try_reserve_staged(total_len) { let _ = write_simple(&mut stream, "507 Insufficient Storage", "application/json", br#"{"ok":false,"error":"staging quota full"}"#, false); return; }
        if expect_100 { let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n"); }
        handle_upload(&mut stream, sess, &clean_name, total_len, &head_buf[body_start..]);
        return;
    }

    if method != "GET" && method != "HEAD" {
        let _ = write_simple(&mut stream, "405 Method Not Allowed", "text/plain", b"Method Not Allowed", false);
        return;
    }
    let head_only = method == "HEAD";
    if sub.is_empty() {
        const PAGE_CSP: &str = "Content-Security-Policy: default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'\r\n";
        let html = render_page(sess);
        let _ = write_response(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE_CSP, html.as_bytes(), head_only);
        return;
    }
    if sub == "state" {
        let json = render_state_json(sess);
        let _ = write_simple(&mut stream, "200 OK", "application/json; charset=utf-8", json.as_bytes(), head_only);
        return;
    }
    if sub == "all.zip" {
        let items = sess.items.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if items.is_empty() { let _ = write_simple(&mut stream, "404 Not Found", "text/plain", b"Not Found", head_only); }
        else { let _ = zip_stream::serve_zip(&mut stream, &items, &sess.save_dir, head_only, &sess.stop); }
        return;
    }
    if let Some(rest) = sub.strip_prefix("file/")
        && let Ok(idx) = rest.parse::<usize>()
        && let Some(item) = sess.items.lock().unwrap_or_else(|e| e.into_inner()).get(idx).cloned()
    {
        let inline = query.split('&').any(|kv| kv == "inline=1");
        let _ = serve_file_range(&mut stream, &item, range_hdr.as_deref(), inline, head_only, &sess.stop);
        return;
    }
    let _ = write_simple(&mut stream, "404 Not Found", "text/plain", b"Not Found", head_only);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum UploadFail { Timeout, Io, Stopped }

fn handle_upload(stream: &mut TcpStream, sess: &ShareSession, clean_name: &str, total_len: u64, initial_body: &[u8]) {
    let _worker = UploadWorkerGuard::enter(sess);
    let id = UPLOAD_SEQ.fetch_add(1, Relaxed);
    let staged_path = sess.stage_dir.join(format!("up-{id}.part"));
    let mut file = match File::create(&staged_path) {
        Ok(f) => f,
        Err(e) => {
            sess.release_staged(total_len);
            let msg = format!(r#"{{"ok":false,"error":"{}"}}"#, escape_json(&e.to_string()));
            let _ = write_simple(stream, "500 Internal Server Error", "application/json", msg.as_bytes(), false);
            return;
        }
    };
    let deadline = Instant::now() + UPLOAD_DEADLINE;
    let mut last_progress = Instant::now();
    let (mut written, mut fail) = (0u64, None);
    if !initial_body.is_empty() {
        let take = (initial_body.len() as u64).min(total_len) as usize;
        if file.write_all(&initial_body[..take]).is_err() { fail = Some(UploadFail::Io); } else { written += take as u64; }
    }
    let mut buf = vec![0u8; STREAM_BUF];
    while fail.is_none() && written < total_len {
        if sess.stop.load(Relaxed) { fail = Some(UploadFail::Stopped); break; }
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() || last_progress.elapsed() >= UPLOAD_IDLE_TIMEOUT { fail = Some(UploadFail::Timeout); break; }
        let _ = stream.set_read_timeout(Some(rem.min(UPLOAD_POLL_STEP)));
        let want = ((total_len - written) as usize).min(buf.len());
        match stream.read(&mut buf[..want]) {
            Ok(0) => { fail = Some(UploadFail::Timeout); break; }
            Ok(n) => {
                if file.write_all(&buf[..n]).is_err() { fail = Some(UploadFail::Io); break; }
                written += n as u64;
                last_progress = Instant::now();
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => continue,
            Err(_) => { fail = Some(UploadFail::Timeout); break; }
        }
    }
    if fail.is_none() && file.flush().is_err() { fail = Some(UploadFail::Io); }
    drop(file);

    if let Some(reason) = fail.or_else(|| sess.stop.load(Relaxed).then_some(UploadFail::Stopped)).or_else(|| (written != total_len).then_some(UploadFail::Timeout)) {
        sess.release_staged(total_len);
        let _ = fs::remove_file(&staged_path);
        let status = match reason {
            UploadFail::Stopped => "503 Service Unavailable",
            UploadFail::Io => "500 Internal Server Error",
            UploadFail::Timeout => "408 Request Timeout",
        };
        let _ = write_simple(stream, status, "application/json", br#"{"ok":false}"#, false);
        return;
    }

    let size_text = format_bytes(total_len);
    {
        let mut pend = sess.pending.lock().unwrap_or_else(|e| e.into_inner());
        if sess.stop.load(Relaxed) || pend.len() >= MAX_PENDING {
            let stopped = sess.stop.load(Relaxed);
            drop(pend);
            sess.release_staged(total_len);
            let _ = fs::remove_file(&staged_path);
            let status = if stopped { "503 Service Unavailable" } else { "429 Too Many Requests" };
            let _ = write_simple(stream, status, "application/json", br#"{"ok":false}"#, false);
            return;
        }
        pend.push(PendingUpload { id, name: clean_name.to_string(), size: total_len, size_text, staged_path });
    }
    sess.receipts.lock().unwrap_or_else(|e| e.into_inner()).push(UploadReceipt { id, state: UploadState::Pending });
    sess.post_qr(WM_QR_PENDING);

    let resp = format!(r#"{{"ok":true,"id":{id},"state":"pending"}}"#);
    let _ = write_simple(stream, "200 OK", "application/json; charset=utf-8", resp.as_bytes(), false);
}

fn write_response(stream: &mut TcpStream, status: &str, ct: &str, extra_hdr: &str, body: &[u8], head_only: bool) -> io::Result<()> {
    let hdr = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\n{extra_hdr}Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(hdr.as_bytes())?;
    if !head_only { stream.write_all(body)?; }
    Ok(())
}

pub(super) fn write_simple(stream: &mut TcpStream, status: &str, ct: &str, body: &[u8], head_only: bool) -> io::Result<()> {
    write_response(stream, status, ct, "", body, head_only)
}

pub fn parse_range(hdr: &str, total: u64) -> Option<(u64, u64)> {
    if total == 0 { return None; }
    let (s, e) = hdr.trim().strip_prefix("bytes=")?.split_once('-')?;
    let (s, e) = (s.trim(), e.trim());
    if !s.is_empty() {
        let start = s.parse::<u64>().ok()?;
        let end = if e.is_empty() { total - 1 } else { e.parse::<u64>().ok()?.min(total - 1) };
        (start <= end && start < total).then_some((start, end))
    } else if !e.is_empty() {
        let suf = e.parse::<u64>().ok()?;
        (suf > 0).then_some((total.saturating_sub(suf), total - 1))
    } else { None }
}

fn guess_mime(name: &str) -> &'static str {
    match Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg", "png" => "image/png", "gif" => "image/gif", "webp" => "image/webp",
        "mp4" => "video/mp4", "mov" => "video/quicktime", "webm" => "video/webm",
        "mp3" => "audio/mpeg", "wav" => "audio/wav", "pdf" => "application/pdf", "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn serve_file_range(stream: &mut TcpStream, item: &SharedFile, range_hdr: Option<&str>, inline: bool, head_only: bool, stop: &AtomicBool) -> io::Result<()> {
    let (mut f, total) = match exact::File::open(&item.full_path).and_then(|f| f.metadata().map(|m| (f, m.len()))) {
        Ok(pair) => pair,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return write_simple(stream, "404 Not Found", "text/plain", b"Not Found", head_only),
        Err(_) => return write_simple(stream, "500 Internal Server Error", "text/plain", b"File Unavailable", head_only),
    };
    let (status, start, end) = match range_hdr {
        Some(h) => match parse_range(h, total) {
            Some((s, e)) => ("206 Partial Content", s, e),
            None => return stream.write_all(format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n").as_bytes()),
        },
        None => ("200 OK", 0, total.saturating_sub(1)),
    };
    let len = if total == 0 { 0 } else { end - start + 1 };
    let allow_inline = inline && is_media(&item.name);
    let disp = if allow_inline { "inline" } else { "attachment" };
    let ct = if allow_inline { guess_mime(&item.name) } else { "application/octet-stream" };
    let mut hdr = format!(
        "HTTP/1.1 {status}\r\nAccept-Ranges: bytes\r\nContent-Type: {ct}\r\nContent-Disposition: {disp}; filename*=UTF-8''{}\r\nContent-Length: {len}\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; img-src 'self'; media-src 'self'; sandbox\r\nCache-Control: no-store\r\nConnection: close\r\n",
        percent_encode_utf8(&item.name)
    );
    if status.starts_with("206") { hdr.push_str(&format!("Content-Range: bytes {start}-{end}/{total}\r\n")); }
    hdr.push_str("\r\n");
    let mut sw = StoppableWriter::new(stream, stop);
    sw.write_all(hdr.as_bytes())?;
    if head_only || len == 0 { return Ok(()); }
    f.seek(SeekFrom::Start(start))?;
    let (mut rem, mut buf) = (len, vec![0u8; STREAM_BUF]);
    while rem > 0 && !stop.load(Relaxed) {
        let want = (rem as usize).min(buf.len());
        let n = f.read(&mut buf[..want])?;
        if n == 0 { break; }
        sw.write_all(&buf[..n])?;
        rem -= n as u64;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn sanitizes_upload_filenames_trailing_dots_spaces_and_reserved_names() {
        assert_eq!(sanitize_upload_name("../../evil.txt").as_deref(), Some("evil.txt"));
        assert_eq!(sanitize_upload_name("%E6%B5%8B%E8%AF%95%201.pdf").as_deref(), Some("测试 1.pdf"));
        assert_eq!(sanitize_upload_name("foo . ").as_deref(), Some("foo"));
        assert_eq!(sanitize_upload_name(".. ."), None);
        assert_eq!(sanitize_upload_name("CON.txt").as_deref(), Some("_CON.txt"));
        assert_eq!(sanitize_upload_name("nul  .").as_deref(), Some("_nul"));
        assert_eq!(sanitize_upload_name("CONIN$.txt").as_deref(), Some("_CONIN$.txt"));
        assert_eq!(sanitize_upload_name("CONOUT$").as_deref(), Some("_CONOUT$"));
        assert_eq!(sanitize_upload_name("COM0.bin").as_deref(), Some("_COM0.bin"));
        assert_eq!(sanitize_upload_name("COM\u{00B9}.txt").as_deref(), Some("_COM\u{00B9}.txt"));
        assert_eq!(sanitize_upload_name("LPT\u{00B2}.log").as_deref(), Some("_LPT\u{00B2}.log"));
        assert_eq!(sanitize_upload_name("con .txt").as_deref(), Some("_con .txt"));
        assert_eq!(sanitize_upload_name(".."), None);
        assert_eq!(sanitize_upload_name("   "), None);
        assert_eq!(escape_json("</script>\"'"), "\\u003c/script>\\\"'");

        let long = format!("{}.txt", "a".repeat(300));
        let capped = sanitize_upload_name(&long).unwrap();
        assert!(capped.encode_utf16().count() <= MAX_UPLOAD_NAME_UNITS);
        assert!(capped.ends_with(".txt"));
    }

    #[test]
    fn parses_http_byte_ranges_and_rejects_invalid() {
        assert_eq!(parse_range("bytes=0-15", 100), Some((0, 15)));
        assert_eq!(parse_range("bytes=50-", 100), Some((50, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=50-200", 100), Some((50, 99)));
        assert_eq!(parse_range("bytes=100-110", 100), None);
        assert_eq!(parse_range("bytes=20-10", 100), None);
    }

    #[test]
    fn upload_stages_until_pc_accepts_or_rejects_and_enforces_svg_and_size_limits() {
        let dir = env::temp_dir().join(format!("rx-lan-confirm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let seed = dir.join("seed.bin");
        let svg = dir.join("xss.svg");
        fs::write(&seed, b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ").unwrap();
        fs::write(&svg, b"<svg><script>alert(1)</script></svg>").unwrap();

        let running = crate::lan_qr::start(&[seed, svg], dir.clone(), 0).unwrap();
        let url = &running.payload.nics[0].url;
        let host_port = url.strip_prefix("http://").unwrap().split('/').next().unwrap();
        let port: u16 = host_port.rsplit(':').next().unwrap().parse().unwrap();
        let path = &url[url.find("/s/").unwrap()..];
        let stage_dir = running.session.stage_dir.clone();

        // 0. HTML transfer page sends CSP + nosniff
        let mut s_page = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s_page, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
        let mut page_resp = String::new();
        s_page.read_to_string(&mut page_resp).unwrap();
        assert!(page_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(page_resp.contains("X-Content-Type-Options: nosniff"));
        assert!(page_resp.contains("Content-Security-Policy: default-src 'self';"));

        // 1. Range download + nosniff
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {path}/file/0 HTTP/1.1\r\nHost: 127.0.0.1\r\nRange: bytes=10-19\r\nConnection: close\r\n\r\n").unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 206 Partial Content"));
        assert!(resp.contains("X-Content-Type-Options: nosniff"));
        assert!(resp.ends_with("ABCDEFGHIJ"));

        // 2. SVG with ?inline=1 must still be forced attachment + sandbox CSP
        let mut s_svg = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s_svg, "GET {path}/file/1?inline=1 HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
        let mut svg_resp = String::new();
        s_svg.read_to_string(&mut svg_resp).unwrap();
        assert!(svg_resp.contains("Content-Disposition: attachment"));
        assert!(svg_resp.contains("Content-Type: application/octet-stream"));
        assert!(svg_resp.contains("Content-Security-Policy:"));

        // 3. Oversized Content-Length rejected with 413
        let mut s_big = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s_big, "PUT {path}/upload?name=huge.bin HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", MAX_UPLOAD_BYTES + 1).unwrap();
        let mut big_resp = String::new();
        s_big.read_to_string(&mut big_resp).unwrap();
        assert!(big_resp.starts_with("HTTP/1.1 413 Payload Too Large"));

        // 4. Upload stages in %TEMP%, NOT in target folder; Reject cleans it up
        let mut u = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(u, "PUT {path}/upload?name=rejected.txt HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 4\r\nConnection: close\r\n\r\nNOPE").unwrap();
        let mut up_resp = String::new();
        u.read_to_string(&mut up_resp).unwrap();
        assert!(up_resp.contains(r#""state":"pending""#));
        assert!(!dir.join("rejected.txt").exists());
        assert_eq!(running.session.pending_summary().unwrap().count, 1);

        running.session.reject_pending();
        assert!(running.session.pending_summary().is_none());
        assert!(!dir.join("rejected.txt").exists());
        assert_eq!(running.session.staged_bytes.load(Relaxed), 0);

        // 5. Second upload moves into target folder only after PC Save
        let body = b"hello from phone";
        let mut u2 = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(u2, "PUT {path}/upload?name=%E6%89%8B%E6%9C%BA.txt HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
        u2.write_all(body).unwrap();
        let mut up_resp2 = String::new();
        u2.read_to_string(&mut up_resp2).unwrap();
        assert!(up_resp2.contains(r#""ok":true"#));
        assert!(!dir.join("手机.txt").exists());

        let outcome = running.session.accept_pending();
        assert_eq!(outcome.saved, 1);
        assert!(outcome.error.is_none());
        assert_eq!(fs::read(dir.join("手机.txt")).unwrap(), body);
        assert_eq!(running.session.staged_bytes.load(Relaxed), 0);

        // 6. Missing shared file returns HTTP 404 instead of closing with 0 bytes
        fs::remove_file(dir.join("seed.bin")).unwrap();
        let mut s_gone = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s_gone, "GET {path}/file/0 HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
        let mut gone_resp = String::new();
        s_gone.read_to_string(&mut gone_resp).unwrap();
        assert!(gone_resp.starts_with("HTTP/1.1 404 Not Found"));

        running.session.shutdown();
        assert!(!stage_dir.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn serves_trailing_dot_file_via_exact_path_without_reading_neighbor() {
        let dir = env::temp_dir().join(format!("rx-lan-exact-{}", std::process::id()));
        let _ = fs::remove_dir_all(format!(r"\\?\{}", dir.display()));
        fs::create_dir_all(&dir).unwrap();
        let plain = dir.join("foo");
        let dotted = dir.join("foo.");
        fs::write(&plain, b"neighbor-plain").unwrap();
        fs::write(exact::exact(&dotted), b"exact-trailing-dot").unwrap();

        let running = crate::lan_qr::start(&[dotted], dir.clone(), 0).unwrap();
        let url = &running.payload.nics[0].url;
        let host_port = url.strip_prefix("http://").unwrap().split('/').next().unwrap();
        let port: u16 = host_port.rsplit(':').next().unwrap().parse().unwrap();
        let path = &url[url.find("/s/").unwrap()..];

        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {path}/file/0 HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK"));
        assert!(resp.ends_with("exact-trailing-dot"));

        running.session.shutdown();
        let _ = fs::remove_dir_all(format!(r"\\?\{}", dir.display()));
    }

    #[test]
    fn strip_session_path_validates_token_and_subroutes() {
        assert_eq!(strip_session_path("/s/AbcDef123456", "AbcDef123456"), Some(""));
        assert_eq!(strip_session_path("/s/AbcDef123456/", "AbcDef123456"), Some(""));
        assert_eq!(strip_session_path("/s/AbcDef123456/state", "AbcDef123456"), Some("state"));
        assert_eq!(strip_session_path("/s/AbcDef123456/file/0", "AbcDef123456"), Some("file/0"));
        assert_eq!(strip_session_path("/s/AbcDef123457/state", "AbcDef123456"), None);
        assert_eq!(strip_session_path("/s/AbcDef12345", "AbcDef123456"), None);
        assert_eq!(strip_session_path("/s/AbcDef1234567", "AbcDef123456"), None);
        assert_eq!(strip_session_path("/other/AbcDef123456", "AbcDef123456"), None);
    }
}
