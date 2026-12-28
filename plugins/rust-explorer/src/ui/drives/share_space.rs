//! Free space of mapped network drives (#3880). A dead share answers only after many seconds, so each one is asked on a
//! thread of its own and the window takes the answer when it is there.
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Space = (u64, u64); // (free, total) bytes
struct Share { asked: Option<Instant>, busy: bool, space: Option<Space> }

/// How long an answer is good for. The timer of the window is much faster.
const EVERY: Duration = Duration::from_secs(30);
/// By the drive's title: it names the share and the letter, so a letter that moves to another share starts afresh.
static SHARES: Mutex<BTreeMap<String, Share>> = Mutex::new(BTreeMap::new());

/// The last known space of a network drive, without waiting for it; asks again in the background when that is due.
/// A share that has not answered yet is not asked a second time.
pub(super) fn poll(root: &str, title: &str, read: fn(&str) -> Option<Space>) -> Option<Space> {
    let mut shares = SHARES.lock().ok()?;
    let share = shares.entry(title.into()).or_insert(Share { asked: None, busy: false, space: None });
    if !share.busy && share.asked.is_none_or(|t| t.elapsed() >= EVERY) {
        let (root, title) = (root.to_owned(), title.to_owned());
        share.asked = Some(Instant::now());
        share.busy = std::thread::Builder::new().name("share-space".into()).spawn(move || {
            let space = read(&root);
            if let Some(share) = SHARES.lock().ok().as_mut().and_then(|s| s.get_mut(&title)) {
                share.busy = false;
                share.asked = Some(Instant::now());
                share.space = space.or(share.space); // a failed read keeps the old value
            }
        }).is_ok();
    }
    share.space
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    fn wait(title: &str) {
        for _ in 0..500 {
            if SHARES.lock().unwrap().get(title).is_some_and(|s| !s.busy) { return; }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("{title}: no answer");
    }
    fn make_due(title: &str) { SHARES.lock().unwrap().get_mut(title).unwrap().asked = None; }

    #[test]
    fn a_slow_share_is_asked_once_and_never_waited_for() {
        static ASKED: AtomicU32 = AtomicU32::new(0);
        static ANSWER: Mutex<()> = Mutex::new(());
        fn slow(_: &str) -> Option<Space> { ASKED.fetch_add(1, SeqCst); let _go = ANSWER.lock().unwrap(); Some((1, 2)) }
        let hold = ANSWER.lock().unwrap();
        for _ in 0..3 {
            assert_eq!(poll("N:\\", "slow (N:)", slow), None); // would hang here if it waited
            make_due("slow (N:)");
        }
        drop(hold);
        wait("slow (N:)");
        assert_eq!(poll("N:\\", "slow (N:)", slow), Some((1, 2)));
        assert_eq!(ASKED.load(SeqCst), 1); // the answer is still fresh
    }

    #[test]
    fn a_share_that_went_away_keeps_its_last_space() {
        poll("O:\\", "gone (O:)", |_| Some((3, 4)));
        wait("gone (O:)");
        make_due("gone (O:)");
        assert_eq!(poll("O:\\", "gone (O:)", |_| None), Some((3, 4)));
        wait("gone (O:)");
        assert_eq!(poll("O:\\", "gone (O:)", |_| None), Some((3, 4)));
        assert_eq!(poll("O:\\", "other (O:)", |_| None), None); // the letter now belongs to another share
    }
}
