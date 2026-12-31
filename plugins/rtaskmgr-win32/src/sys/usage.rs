//! What every process uses, from one call into the kernel. Opening them one by one costs three calls each, and says nothing
//! about the protected ones.
use std::{collections::HashMap, mem::size_of, sync::OnceLock};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Usage {
    /// When it was started; tells a PID used again from the process that had it before.
    pub born: u64,
    /// Kernel and user time since then, in 100 ns units.
    pub cpu: u64,
    /// Private working set, bytes: what Windows' Task Manager calls memory. The whole working set has the shared pages too,
    /// so a group of processes would count them once per process.
    pub private_ws: u64,
    pub commit: u64,
    /// Bytes read and written since it was started: on the disk itself when we run elevated, like Windows' Task Manager,
    /// else what it asked for: that has its pipes and cached files too, but not the pages read from mapped files.
    pub io: u64,
}

const BASIC: u32 = 5; // SystemProcessInformation
const FULL: u32 = 148; // SystemFullProcessInformation: the same and the disk counters, only for administrators

/// The extended thread entries that stand between a process and its disk counters in `FULL`.
const THREAD: usize = 136;

/// Every process by PID. Empty: the kernel did not answer.
pub fn process_usage() -> HashMap<u32, Usage> {
    // chosen once: the two count different bytes, and a change between two samples would look like a burst
    static CLASS: OnceLock<u32> = OnceLock::new();
    snapshot(*CLASS.get_or_init(|| if snapshot(FULL).is_empty() { BASIC } else { FULL }))
}

/// Bytes read from and written to the disk by the process whose entry is `entry`, None if the entry ends before them.
fn disk_bytes(entry: &[u8], header: usize, threads: usize) -> Option<u64> {
    let at = header.checked_add(threads.checked_mul(THREAD)?)?;
    let word = |at: usize| Some(u64::from_le_bytes(entry.get(at..at.checked_add(8)?)?.try_into().ok()?));
    Some(word(at)?.saturating_add(word(at + 8)?))
}

fn snapshot(class: u32) -> HashMap<u32, Usage> {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQuerySystemInformation(class: u32, info: *mut std::ffi::c_void, len: u32, ret: *mut u32) -> i32;
    }
    /// SYSTEM_PROCESS_INFORMATION without the threads that follow it.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Spi5 {
        next: u32,
        threads: u32,
        private_ws: u64,
        faults: [u32; 2],
        cycles: u64,
        created: u64,
        user: u64,
        kernel: u64,
        name: (usize, usize),
        priority: usize,
        pid: usize,
        parent: usize,
        handles: [u32; 2], // and the session
        key: usize,
        virt: [usize; 2],
        page_faults: usize,
        ws: [usize; 2],
        pools: [usize; 4],
        pagefile: usize,
        pagefile_peak: usize,
        private_pages: usize,
        ops: [u64; 3],
        read: u64,
        written: u64,
        other: u64,
    }
    let mut buf = vec![0u64; 1 << 17]; // 1 MB: `FULL` needs over half of it for 200 processes
    for _ in 0..4 {
        let (len, mut need) = (buf.len() * 8, 0u32);
        let st = unsafe { NtQuerySystemInformation(class, buf.as_mut_ptr().cast(), len as u32, &mut need) };
        if st as u32 == 0xC000_0004 /*STATUS_INFO_LENGTH_MISMATCH*/ {
            buf = vec![0; need as usize / 8 + (1 << 13)]; // more may start before the next try
            continue;
        }
        if st < 0 {
            break;
        }
        let (mut out, mut at) = (HashMap::with_capacity(256), 0);
        while at + size_of::<Spi5>() <= len {
            let p = unsafe { buf.as_ptr().cast::<u8>().add(at).cast::<Spi5>().read_unaligned() };
            let cpu = p.kernel.saturating_add(p.user);
            let io = if class == FULL {
                let end = if p.next == 0 { len } else { len.min(at + p.next as usize) };
                let entry = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>().add(at), end - at) };
                let Some(io) = disk_bytes(entry, size_of::<Spi5>(), p.threads as usize) else { return HashMap::new() };
                io
            } else {
                p.read.saturating_add(p.written)
            };
            out.insert(p.pid as u32, Usage { born: p.created, cpu, private_ws: p.private_ws, commit: p.pagefile as u64, io });
            if p.next == 0 {
                break;
            }
            at += p.next as usize;
        }
        return out;
    }
    HashMap::new()
}

/// The processes of `now` that were not there before.
pub fn started(was: &HashMap<u32, Usage>, now: &HashMap<u32, Usage>) -> Vec<u32> {
    now.iter().filter(|(pid, x)| was.get(pid).is_none_or(|y| x.born != y.born)).map(|(&pid, _)| pid).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernel_and_the_process_itself_say_the_same() {
        use winapi::{shared::minwindef::FILETIME, um::processthreadsapi::{GetCurrentProcess, GetProcessTimes}};
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let times = || unsafe {
            let (mut born, mut exit, mut kernel, mut user) = (zero, zero, zero, zero);
            assert_ne!(GetProcessTimes(GetCurrentProcess(), &mut born, &mut exit, &mut kernel, &mut user), 0);
            let [born, kernel, user] = [born, kernel, user].map(|t| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64);
            (born, kernel + user)
        };
        let me = std::process::id();
        // written through to the disk: elevated, a file that the cache answers does not count
        let file = std::env::temp_dir().join(format!("rtaskmgr-usage-{me}.tmp"));
        let mut f = std::fs::File::create(&file).unwrap();
        std::io::Write::write_all(&mut f, &vec![7; 1 << 20]).and_then(|()| f.sync_all()).unwrap();
        drop(f);
        std::fs::remove_file(&file).unwrap();
        let (born, before) = times();
        let all = process_usage();
        let (u, after) = (all[&me], times().1);
        assert_eq!(u.born, born);
        assert!((before..=after).contains(&u.cpu), "{before} {} {after}", u.cpu);
        assert!(u.private_ws > 0 && u.commit > u.private_ws / 4 && u.io > 100_000, "{u:?}");
        assert!(all.len() > 20 && all[&4].cpu > 0, "the kernel's own process answers too");
    }

    #[test]
    fn the_disk_counters_follow_the_threads() {
        let mut entry = vec![0u8; 256 + 2 * THREAD + 16];
        entry[256 + 2 * THREAD] = 5;
        entry[256 + 2 * THREAD + 8] = 7;
        assert_eq!(disk_bytes(&entry, 256, 2), Some(12));
        assert_eq!(disk_bytes(&entry, 256, 3), None, "the entry ends before them");
        assert_eq!(disk_bytes(&entry, 256, usize::MAX), None);
    }

    #[test]
    fn a_pid_used_again_is_another_process() {
        let list = |v: &[(u32, u64)]| v.iter().map(|&(pid, born)| (pid, Usage { born, ..Default::default() })).collect::<HashMap<_, _>>();
        let was = list(&[(1, 10), (2, 20)]);
        assert!(started(&was, &list(&[(2, 20), (1, 10)])).is_empty());
        assert!(started(&was, &list(&[(1, 10)])).is_empty());
        assert_eq!(started(&was, &list(&[(1, 10), (2, 21)])), [2]);
        assert_eq!(started(&was, &list(&[(1, 10), (2, 20), (3, 30)])), [3]);
    }
}
