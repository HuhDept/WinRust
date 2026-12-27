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
    fn notice_ids_do_not_intercept_other_snip_actions() {
        for id in (0..=13).filter(|&id| id != 4).chain([16, usize::MAX]) {
            assert_eq!(super::NoticeMessage::from_id(id), None);
        }
    }
}
