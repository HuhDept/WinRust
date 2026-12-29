//! Each window reads the same preference. The worker rechecks it before enforcing a limit,
//! so a change in a different window also applies to processes that are already running.
use super::{Cache, DEFAULT_BUDGET, measure, trim};
use std::{fs, io, path::{Path, PathBuf}, sync::{OnceLock, mpsc, atomic::{AtomicU64, Ordering::Relaxed}}, thread};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

pub(super) const MIB: u64 = 1 << 20;
pub(super) const UNITS: [(&str, u64); 4] = [("MiB", MIB), ("GiB", 1024 * MIB), ("MB", 1_000_000), ("GB", 1_000_000_000)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Limit { pub amount: u32, pub unit: usize }
pub(super) type Limits = [Limit; Cache::ALL.len()];

impl Limit {
    fn parse(text: &str) -> Option<Self> {
        let mut fields = text.split_whitespace();
        let amount = fields.next()?.parse().ok()?;
        let name = fields.next().unwrap_or("MiB");
        let unit = UNITS.iter().position(|&(s, _)| s == name)?;
        if fields.next().is_some() { return None; }
        Self::new(amount, unit)
    }

    pub(super) fn new(amount: u32, unit: usize) -> Option<Self> {
        (amount > 0 && amount <= i32::MAX as u32 && unit < UNITS.len()).then_some(Self { amount, unit })
    }

    pub(super) fn bytes(self) -> u64 { u64::from(self.amount) * UNITS[self.unit].1 }
    pub(super) fn label(self) -> String { format!("{} {}", self.amount, UNITS[self.unit].0) }
}

impl Default for Limit {
    fn default() -> Self { Self { amount: (DEFAULT_BUDGET / MIB) as u32, unit: 0 } }
}

impl Cache {
    fn preference(self) -> &'static str {
        match self {
            Self::Media => "media-cache-limit.txt",
            Self::Models => "3d-cache-limit.txt",
        }
    }
}

fn read(path: &Path) -> io::Result<Option<Limit>> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(Limit::parse(&s)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn read_setting(base: &Path, cache: Cache) -> io::Result<Limit> {
    if let Some(limit) = read(&base.with_file_name(cache.preference()))? { return Ok(limit); }
    let legacy = match cache {
        Cache::Media => read(&base.with_file_name("media-cache-mib.txt"))?,
        // Use the larger explicit limit until the user saves a shared one.
        Cache::Models => {
            let blend = read(&base.with_file_name("blend-cache-limit.txt"))?;
            let models = read(&base.with_file_name("models-cache-limit.txt"))?;
            blend.into_iter().chain(models).max_by_key(|limit| limit.bytes())
        }
    };
    Ok(legacy.unwrap_or_default())
}

fn write(path: &Path, value: Limit) -> io::Result<()> {
    if let Some(dir) = path.parent() { fs::create_dir_all(dir)?; }
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temp, value.label())?;
    if let Err(e) = fs::rename(&temp, path) {
        let _ = fs::remove_file(temp);
        return Err(e);
    }
    Ok(())
}

pub(super) fn limits() -> Limits {
    let base = crate::place_file();
    Cache::ALL.map(|cache| read_setting(&base, cache).unwrap_or_default())
}

/// Only update edited rows. Another window may have changed one of the other limits.
fn persist(base: &Path, original: Limits, values: Limits, mut apply: impl FnMut(Cache)) -> io::Result<()> {
    for cache in Cache::ALL {
        let i = cache as usize;
        if original[i] == values[i] { continue; }
        write(&base.with_file_name(cache.preference()), values[i])?;
        apply(cache);
    }
    Ok(())
}

pub(super) fn choose(original: Limits, values: Limits) -> io::Result<()> {
    persist(&crate::place_file(), original, values, |cache| { send(Job::Apply(cache)); })
}

enum Job { Written(Cache, u64), Apply(Cache), Usage(isize) }
static USED: [AtomicU64; Cache::ALL.len()] = [const { AtomicU64::new(u64::MAX) }; Cache::ALL.len()];

fn send(job: Job) -> bool {
    static WORKER: OnceLock<Option<mpsc::Sender<Job>>> = OnceLock::new();
    WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new().name("thumbnail cache".into()).spawn(move || run(rx)).ok()?;
        Some(tx)
    }).as_ref().is_some_and(|tx| tx.send(job).is_ok())
}

pub(super) fn written(cache: Cache, bytes: u64) { send(Job::Written(cache, bytes)); }
pub(super) fn usage(h: HWND) -> bool { send(Job::Usage(h as isize)) }
pub(super) fn used(cache: Cache) -> u64 { USED[cache as usize].load(Relaxed) }

/// Reconcile after at most 64 MiB of new writes (other processes can add files too).
/// Near capacity, batch a small fraction of the budget instead of walking thousands of files per save.
fn allowance(limit: u64, used: u64) -> u64 {
    limit.saturating_sub(used).clamp((limit / 128).min(32 * MIB), 64 * MIB)
}

fn enforce(dirs: &[PathBuf], base: &Path, cache: Cache) -> io::Result<u64> {
    let total = measure(dirs, |_, _| {})?;
    let limit = read_setting(base, cache)?.bytes();
    let used = if total > limit { trim(dirs, limit)? } else { total };
    Ok(allowance(limit, used))
}

fn run(rx: mpsc::Receiver<Job>) {
    let dirs = Cache::ALL.map(Cache::directories);
    let base = crate::place_file();
    let mut remaining = [0; Cache::ALL.len()];
    for job in rx {
        let cache = match job {
            Job::Usage(h) => {
                for cache in Cache::ALL {
                    let i = cache as usize;
                    let used = dirs[i].as_deref().and_then(|d| measure(d, |_, _| {}).ok()).unwrap_or(u64::MAX);
                    USED[i].store(used, Relaxed);
                    unsafe { PostMessageW(h as HWND, crate::wm::WM_CACHE_USAGE, i, 0); }
                }
                continue;
            }
            Job::Written(cache, n) if n < remaining[cache as usize] => { remaining[cache as usize] -= n; continue; }
            Job::Written(cache, _) | Job::Apply(cache) => cache,
        };
        let i = cache as usize;
        let Some(folders) = dirs[i].as_deref() else { continue };
        // On a transient failure, keep thumbnails and retry after a small batch of writes.
        remaining[i] = enforce(folders, &base, cache).unwrap_or(MIB);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arbitrary_limits_keep_their_units_and_round_trip_above_four_gib() {
        let dir = std::env::temp_dir().join(format!("rx-budget-{}", std::process::id()));
        let path = dir.join("limit.txt");
        assert_eq!(read(&path).unwrap(), None);
        for (text, bytes) in [("2 GB", 2_000_000_000), ("7 GiB", 7 << 30), ("93 MB", 93_000_000), ("451 MiB", 451 * MIB)] {
            let setting = Limit::parse(text).unwrap();
            assert_eq!(setting.bytes(), bytes);
            write(&path, setting).unwrap();
            assert_eq!(read(&path).unwrap().unwrap().label(), text);
        }
        assert_eq!(Limit::parse("4096").unwrap().bytes(), 4 << 30);
        for bad in ["", "0", "-1", "4294967296", "broken", "1 GB bad", "42 TB", "0 MB"] {
            fs::write(&path, bad).unwrap();
            assert_eq!(read(&path).unwrap(), None);
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn limits_inherit_explicit_settings_until_the_shared_limit_is_saved() {
        let dir = std::env::temp_dir().join(format!("rx-budgets-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let base = dir.join("window.txt");
        let legacy = dir.join("media-cache-mib.txt");
        fs::write(&legacy, "4096").unwrap();
        let limits = || Cache::ALL.map(|c| read_setting(&base, c).unwrap());
        let original = limits();
        assert_eq!(original.map(Limit::bytes), [4 << 30, DEFAULT_BUDGET]);
        let blend = dir.join("blend-cache-limit.txt");
        let models = dir.join("models-cache-limit.txt");
        fs::write(&blend, "32 MiB").unwrap();
        assert_eq!(limits()[1].label(), "32 MiB");
        fs::write(&models, "2 GB").unwrap();
        assert_eq!(limits()[1].label(), "2 GB");
        fs::write(&blend, "2 GiB").unwrap();
        assert_eq!(limits()[1].label(), "2 GiB");
        let edited = ["2 GB", "1 MiB"].map(|t| Limit::parse(t).unwrap());
        let mut applied = Vec::new();
        persist(&base, original, edited, |c| applied.push(c)).unwrap();
        assert_eq!(applied, Cache::ALL);
        assert_eq!(limits(), edited);
        // A second dialog left open on the old settings edits just the 3D row.
        let mut other = original;
        other[1] = Limit::parse("133 MB").unwrap();
        persist(&base, original, other, |c| assert_eq!(c, Cache::Models)).unwrap();
        assert_eq!(limits(), [edited[0], other[1]]);
        for c in Cache::ALL { fs::remove_file(base.with_file_name(c.preference())).unwrap(); }
        for path in [legacy, blend, models] { fs::remove_file(path).unwrap(); }
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn both_model_folders_share_one_oldest_first_budget() {
        let dir = std::env::temp_dir().join(format!("rx-3d-budget-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let base = dir.join("window.txt");
        let pref = dir.join(Cache::Models.preference());
        fs::write(&pref, "1 MiB").unwrap();
        let folders = |cache: Cache| cache.stores().iter().map(|s| dir.join(s.folder())).collect::<Vec<_>>();
        let models = folders(Cache::Models);
        let media = folders(Cache::Media);
        let make = |name: &str| {
            let folder = dir.join(name);
            fs::create_dir(&folder).unwrap();
            let path = super::super::entry(&folder, Path::new("test"), 1, 5);
            fs::File::create(&path).unwrap().set_len(3 * MIB / 4).unwrap();
            path
        };
        let image = make("media-v1");
        for (older, newer) in [("blend-v1", "models-v1"), ("models-v1", "blend-v1")] {
            let old = make(older);
            assert_eq!(measure(&models, |_, _| {}).unwrap(), 3 * MIB / 4);
            let new = make(newer);
            fs::File::options().write(true).open(&old).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
            assert_eq!(measure(&models, |_, _| {}).unwrap(), 3 * MIB / 2);
            enforce(&models, &base, Cache::Models).unwrap();
            assert!(!old.exists() && new.exists());
            assert_eq!(measure(&media, |_, _| {}).unwrap(), 3 * MIB / 4);
            fs::remove_file(new).unwrap();
            for folder in &models { fs::remove_dir(folder).unwrap(); }
        }
        fs::remove_file(image).unwrap();
        fs::remove_dir(&media[0]).unwrap();
        fs::remove_file(pref).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn large_caches_batch_writes_and_rescan_near_capacity() {
        assert_eq!(allowance(4 << 30, 0), 64 * MIB);
        assert_eq!(allowance(DEFAULT_BUDGET, 127 * MIB), MIB);
        assert_eq!(allowance(DEFAULT_BUDGET, 200 * MIB), MIB);
        assert_eq!(allowance(16 << 30, 16 << 30), 32 * MIB);
    }
}
