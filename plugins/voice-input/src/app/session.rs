use crate::audio::{LIMIT_SECONDS, MIN_BYTES};
use std::time::Instant;

#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum View {
    Idle,
    Recording { elapsed: String, near_limit: bool },
    Processing,
}

pub(super) enum Session<R> {
    Idle,
    Recording(R, Instant),
    Processing,
    Exiting,
}

impl<R> Session<R> {
    #[cfg(test)]
    pub(super) fn view(&self, now: Instant) -> View {
        match self {
            Self::Idle => View::Idle,
            Self::Processing | Self::Exiting => View::Processing,
            Self::Recording(_, start) => {
                let seconds = now.duration_since(*start).as_secs().min(LIMIT_SECONDS);
                View::Recording {
                    elapsed: format!("{:02}:{:02}", seconds / 60, seconds % 60),
                    near_limit: LIMIT_SECONDS - seconds <= 5,
                }
            }
        }
    }

    pub(super) fn expired(&self, now: Instant) -> bool {
        matches!(self, Self::Recording(_, start) if now.duration_since(*start).as_secs() >= LIMIT_SECONDS)
    }

    pub(super) fn start(&mut self, open: impl FnOnce() -> Result<R, String>) -> Result<(), String> {
        if matches!(self, Self::Idle) {
            *self = Self::Recording(open()?, Instant::now());
        }
        Ok(())
    }

    pub(super) fn stop(
        &mut self,
        ready: impl FnOnce(&R) -> bool,
        finish: impl FnOnce(R) -> Vec<u8>,
    ) -> Result<Option<Vec<u8>>, String> {
        if let Self::Recording(rec, _) = self && ready(rec) {
            let Self::Recording(rec, _) = std::mem::replace(self, Self::Idle) else { unreachable!() };
            let samples = finish(rec);
            if samples.len() < MIN_BYTES {
                return Err(t!(
                    "Запись слишком короткая",
                    "Recording is too short",
                    tw: "錄音時間太短",
                    zh: "录音太短"
                ).into());
            }
            *self = Self::Processing;
            return Ok(Some(samples));
        }
        Ok(None)
    }

    // A pending Exit consumes the result without sending text to the foreground app.
    pub(super) fn complete(&mut self, result: Result<String, String>) -> Option<Result<String, String>> {
        let deliver = matches!(self, Self::Processing);
        *self = Self::Idle;
        deliver.then_some(result)
    }

    pub(super) fn shutdown(&mut self) -> bool {
        if matches!(self, Self::Processing | Self::Exiting) {
            *self = Self::Exiting;
            return false;
        }
        *self = Self::Idle;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn shutdown_releases_capture_without_submitting_audio() {
        let device = std::rc::Rc::new(());
        let mut session = Session::Idle;
        session.start(|| Ok(device.clone())).unwrap();
        assert_eq!(std::rc::Rc::strong_count(&device), 2);
        assert!(session.shutdown());
        assert_eq!(std::rc::Rc::strong_count(&device), 1);
        assert!(session.stop(|_| true, |_| panic!()).unwrap().is_none());
    }

    #[test]
    fn exit_during_processing_discards_text() {
        let mut session = Session::<()>::Processing;
        assert!(!session.shutdown());
        assert!(!session.shutdown());
        assert_eq!(session.complete(Ok("discard".into())), None);
        assert!(session.shutdown());
    }

    #[test]
    fn manual_and_full_buffer_stop_only_once() {
        for automatic in [false, true] {
            let mut session = Session::Idle;
            let len = if automatic { 960_000 } else { 3200 };
            session.start(|| Ok(vec![7; len])).unwrap();
            assert_eq!(session.stop(|_| false, |v| v).unwrap(), None);
            let samples = session.stop(|v| !automatic || v.len() == 960_000, |v| v).unwrap();
            assert_eq!(samples, Some(vec![7; len]));
            assert_eq!(session.stop(|_| true, |_| panic!()).unwrap(), None);
            session.start(|| panic!()).unwrap();
            assert_eq!(session.view(Instant::now()), View::Processing);
            let result = if automatic { Err("TinyASR".into()) } else { Ok("text".into()) };
            assert_eq!(session.complete(result.clone()), Some(result));
            assert_eq!(session.view(Instant::now()), View::Idle);
            session.start(|| Ok(vec![0; 3198])).unwrap();
            assert!(session.stop(|_| true, |v| v).is_err());
            assert!(session.start(|| Err("unavailable".into())).is_err());
            assert_eq!(session.view(Instant::now()), View::Idle);
        }
    }

    #[test]
    fn elapsed_tracks_capture_and_clamps_at_limit() {
        let start = Instant::now();
        let session = Session::Recording((), start);
        assert!(!session.expired(start + Duration::from_secs(1800)));
        assert!(!session.expired(start + Duration::from_secs(LIMIT_SECONDS - 1)));
        assert!(session.expired(start + Duration::from_secs(LIMIT_SECONDS)));
        for (sec, label, near_limit) in [
            (0, "00:00", false),
            (24, "00:24", false),
            (1800, "30:00", false),
            (3594, "59:54", false),
            (3595, "59:55", true),
            (3600, "60:00", true),
            (3601, "60:00", true),
        ] {
            assert_eq!(
                session.view(start + Duration::from_secs(sec)),
                View::Recording { elapsed: label.into(), near_limit }
            );
        }
    }
}
