//! IDs for screenshot notices posted with the bar's SNIP message.
//! The other capture actions occupy 0..=13 (except upload completion at 4).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum NoticeMessage {
    UploadFinished = 4,
    AutoCopyReady = 14,
    UploadStarted = 15,
}

impl NoticeMessage {
    pub(crate) fn from_id(id: usize) -> Option<Self> {
        match id {
            id if id == Self::UploadFinished as usize => Some(Self::UploadFinished),
            id if id == Self::AutoCopyReady as usize => Some(Self::AutoCopyReady),
            id if id == Self::UploadStarted as usize => Some(Self::UploadStarted),
            _ => None,
        }
    }

    /// Execute only the handler selected by this notice.
    pub(crate) fn dispatch<R>(self, auto_copy: impl FnOnce() -> R, upload_started: impl FnOnce() -> R, upload_finished: impl FnOnce() -> R) -> R {
        match self {
            Self::AutoCopyReady => auto_copy(),
            Self::UploadStarted => upload_started(),
            Self::UploadFinished => upload_finished(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NoticeMessage::*;

    #[test]
    fn each_notice_routes_to_its_own_action() {
        for message in [AutoCopyReady, UploadStarted, UploadFinished] {
            assert_eq!(super::NoticeMessage::from_id(message as usize), Some(message));
        }
        // Keep completion on the existing ID; preserve auto-copy and give upload-start a new ID.
        assert_eq!((UploadFinished as usize, AutoCopyReady as usize, UploadStarted as usize), (4, 14, 15));
    }

    #[test]
    fn dispatch_runs_only_the_matching_handler() {
        use std::cell::RefCell;
        let calls = RefCell::new(Vec::new());
        for id in [15, 14, 4] {
            super::NoticeMessage::from_id(id).unwrap().dispatch(
                || calls.borrow_mut().push("auto-copy"),
                || calls.borrow_mut().push("upload-start"),
                || calls.borrow_mut().push("upload-finished"),
            );
        }
        assert_eq!(calls.into_inner(), ["upload-start", "auto-copy", "upload-finished"]);
    }

    #[test]
    fn notice_ids_do_not_intercept_other_snip_actions() {
        for id in (0..=13).filter(|&id| id != 4).chain([16, usize::MAX]) {
            assert_eq!(super::NoticeMessage::from_id(id), None);
        }
    }
}
