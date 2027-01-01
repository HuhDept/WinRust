//! Free space of mapped network drives (#3880). A dead share answers only after many seconds, so each one is asked on a
//! thread of its own and the window takes the answer when it is there.
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Space = (u64, u64); // (free, total) bytes
struct Share { asked: Option<Instant>, busy: bool, space: Option<Space> }

/// How long an answer is good for. The timer of the window is much faster.
pub(super) static SHARES: Shares = Shares::new(Duration::from_secs(30));

pub(super) struct Shares { every: Duration, known: Mutex<BTreeMap<String, Share>> }

impl Shares {
    const fn new(every: Duration) -> Self { Self { every, known: Mutex::new(BTreeMap::new()) } }

    /// The last known space of a network drive, without waiting for it; asks again in the background when that is due.
    /// A share that has not answered yet is not asked a second time. `share` is the key, see `Drive::share`.
    pub(super) fn poll(&'static self, root: &str, share: &str, read: fn(&str) -> Option<Space>) -> Option<Space> {
        let mut known = self.known.lock().ok()?;
        let s = known.entry(share.into()).or_insert(Share { asked: None, busy: false, space: None });
        if !s.busy && s.asked.is_none_or(|t| t.elapsed() >= self.every) {
            let (root, share) = (root.to_owned(), share.to_owned());
            s.asked = Some(Instant::now());
            s.busy = std::thread::Builder::new().name("share-space".into()).spawn(move || {
                let space = read(&root);
                if let Some(s) = self.known.lock().ok().as_mut().and_then(|k| k.get_mut(&share)) {
                    s.busy = false;
                    s.asked = Some(Instant::now());
                    s.space = space.or(s.space); // a failed read keeps the old value
                }
            }).is_ok();
        }
        s.space
    }

    /// Forgets the shares that are no longer mapped.
    pub(super) fn retain(&self, mapped: impl Fn(&str) -> bool) {
        if let Ok(mut known) = self.known.lock() { known.retain(|share, _| mapped(share)); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    const LONG: Duration = Duration::from_secs(3600);

    fn wait(shares: &Shares, share: &str) {
        for _ in 0..500 {
            if shares.known.lock().unwrap().get(share).is_some_and(|s| !s.busy) { return; }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("{share}: no answer");
    }

    #[test]
    fn a_slow_share_is_asked_once_and_never_waited_for() {
        static SHARES: Shares = Shares::new(Duration::ZERO); // always due: only `busy` holds the second question back
        static ASKED: AtomicU32 = AtomicU32::new(0);
        static ANSWER: Mutex<()> = Mutex::new(());
        fn slow(_: &str) -> Option<Space> { ASKED.fetch_add(1, SeqCst); let _go = ANSWER.lock().unwrap(); Some((1, 2)) }
        let hold = ANSWER.lock().unwrap();
        for _ in 0..3 {
            assert_eq!(SHARES.poll("N:\\", r"\\nas\slow", slow), None); // would hang here if it waited
        }
        drop(hold);
        wait(&SHARES, r"\\nas\slow");
        assert_eq!(ASKED.load(SeqCst), 1);
        assert_eq!(SHARES.poll("N:\\", r"\\nas\slow", slow), Some((1, 2)));
    }

    #[test]
    fn an_answer_is_good_for_its_time_and_then_asked_again() {
        static FRESH: Shares = Shares::new(LONG);
        static DUE: Shares = Shares::new(Duration::from_millis(50));
        for (shares, second) in [(&FRESH, (1, 9)), (&DUE, (2, 9))] {
            shares.poll("N:\\", "s", |_| Some((1, 9)));
            wait(shares, "s");
            std::thread::sleep(Duration::from_millis(60));
            assert_eq!(shares.poll("N:\\", "s", |_| Some((2, 9))), Some((1, 9))); // what is known, while it asks
            wait(shares, "s");
            assert_eq!(shares.poll("N:\\", "s", |_| None), Some(second));
        }
    }

    #[test]
    fn a_share_that_went_away_keeps_its_last_space() {
        static SHARES: Shares = Shares::new(Duration::ZERO);
        SHARES.poll("O:\\", r"\\nas\gone", |_| Some((3, 4)));
        for _ in 0..2 {
            wait(&SHARES, r"\\nas\gone");
            assert_eq!(SHARES.poll("O:\\", r"\\nas\gone", |_| None), Some((3, 4)));
        }
        assert_eq!(SHARES.poll("O:\\", r"\\nas\other", |_| None), None); // the letter now belongs to another share
    }

    #[test]
    fn an_unmapped_share_is_forgotten() {
        static SHARES: Shares = Shares::new(LONG);
        for share in ["kept", "unmapped"] {
            SHARES.poll("P:\\", share, |_| Some((5, 6)));
            wait(&SHARES, share);
        }
        SHARES.retain(|s| s == "kept");
        assert_eq!(SHARES.poll("P:\\", "kept", |_| None), Some((5, 6)));
        assert_eq!(SHARES.poll("P:\\", "unmapped", |_| None), None);
    }
}
