//! What the network service (plugins/net-watch) tells the bar once a second, and how the bar knows that it is the service.
//! Only numbers: a process, the bytes that came in and the bytes that went out.

/// The service's name.
pub const SERVICE: &str = "WinRustNet";
/// Its pipe: the bar reads, the service never does.
pub const PIPE: &str = r"\\.\pipe\WinRust.NetWatch";
/// The most processes in one second's news, so that it always fits into the pipe.
pub const MAX: usize = 1024;
const MAGIC: u32 = 0x314E_5257; // "WRN1"
pub const HEAD: usize = 12;
const ROW: usize = 20;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Row {
    pub pid: u32,
    pub down: u64,
    pub up: u64,
}

/// One second's news: over how many ms, and who. Past `MAX` the busiest are told.
pub fn encode(ms: u32, mut rows: Vec<Row>) -> Vec<u8> {
    if rows.len() > MAX {
        rows.sort_by_key(|r| std::cmp::Reverse(r.down.saturating_add(r.up)));
        rows.truncate(MAX);
    }
    let mut v = Vec::with_capacity(HEAD + rows.len() * ROW);
    for n in [MAGIC, ms, rows.len() as u32] {
        v.extend(n.to_le_bytes());
    }
    for r in rows {
        v.extend(r.pid.to_le_bytes());
        v.extend(r.down.to_le_bytes());
        v.extend(r.up.to_le_bytes());
    }
    v
}

/// The ms of the news and the bytes that follow its head. None when it is not one of ours.
pub fn head(b: &[u8; HEAD]) -> Option<(u32, usize)> {
    let n = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    (n(0) == MAGIC && n(8) as usize <= MAX).then(|| (n(4), n(8) as usize * ROW))
}

pub fn rows(b: &[u8]) -> Vec<Row> {
    b.chunks_exact(ROW)
        .map(|r| {
            let long = |at: usize| u64::from_le_bytes(r[at..at + 8].try_into().unwrap());
            Row { pid: u32::from_le_bytes(r[..4].try_into().unwrap()), down: long(4), up: long(12) }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(v: &[u8]) -> ([u8; HEAD], &[u8]) {
        (v[..HEAD].try_into().unwrap(), &v[HEAD..])
    }

    #[test]
    fn the_news_arrives_as_it_was_sent() {
        let sent = vec![Row { pid: 7, down: 5_000_000_000, up: 3 }, Row { pid: u32::MAX, down: 0, up: 9 }];
        let v = encode(1007, sent.clone());
        let (h, body) = split(&v);
        assert_eq!(head(&h), Some((1007, body.len())));
        assert_eq!(rows(body), sent);
        assert_eq!(head(&split(&encode(1000, vec![])).0), Some((1000, 0)));
    }

    #[test]
    fn broken_news_is_refused() {
        let mut h = split(&encode(1, vec![])).0;
        h[8..12].copy_from_slice(&(MAX as u32 + 1).to_le_bytes()); // more than ever is sent
        assert_eq!(head(&h), None);
        assert_eq!(head(&[0; HEAD]), None);
        assert_eq!(rows(&[1; 19]), []); // cut short
    }

    #[test]
    fn too_many_processes_leave_the_quiet_ones_out() {
        let all = (0..MAX as u32 + 5).map(|i| Row { pid: i, down: i as u64, up: 0 }).collect();
        let v = encode(1, all);
        let got = rows(&v[HEAD..]);
        assert_eq!((got.len(), got.iter().map(|r| r.down).min()), (MAX, Some(5)));
    }
}
