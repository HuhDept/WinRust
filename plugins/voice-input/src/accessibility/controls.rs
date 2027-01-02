use super::*;

const COMBO: i32 = 50003;
const EDIT: i32 = 50004;
const DOCUMENT: i32 = 50030;
const GROUP: i32 = 50026;

#[derive(Debug, PartialEq)]
pub(super) enum Access {
    Blocked,
    Unknown,
    Writable,
}

pub(super) struct Properties {
    pub kind: Option<i32>,
    pub password: Option<bool>,
    pub enabled: Option<bool>,
    pub offscreen: Option<bool>,
    pub value_ro: Option<bool>,
    pub focusable: Option<bool>,
}

impl Properties {
    pub fn access(&self, text_ro: impl FnOnce() -> Option<bool>) -> Access {
        if self.password == Some(true) || self.enabled == Some(false)
            || self.offscreen == Some(true) || self.value_ro == Some(true)
        {
            return Access::Blocked;
        }
        if !matches!(self.kind, Some(EDIT | DOCUMENT | COMBO | GROUP)) {
            return Access::Unknown;
        }
        // Chromium exposes some contenteditable fields as focusable groups.
        // Require an explicitly writable text range for these controls.
        if self.kind == Some(GROUP) && self.focusable != Some(true) {
            return Access::Unknown;
        }
        let text = text_ro();
        if text == Some(true) {
            return Access::Blocked;
        }
        // An Edit has text entry semantics even without either pattern.
        // A selection-only combo or a readable document is insufficient.
        if self.password == Some(false)
            && (self.kind == Some(EDIT)
                || (self.kind != Some(GROUP) && self.value_ro == Some(false))
                || text == Some(false))
        {
            Access::Writable
        } else {
            Access::Unknown
        }
    }
}

// Bound cross-process work on each timer tick. ControlView excludes raw layout nodes.
pub(super) unsafe fn neighbors(a: *mut c_void, e: *mut c_void) -> Vec<Rect> {
    unsafe {
        let walker: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(method(a, 14)); // IUIAutomation::get_ControlViewWalker
        let mut tree = std::ptr::null_mut();
        let mut rects = Vec::new();
        if walker(a, &mut tree) < 0 || tree.is_null() {
            return rects;
        }
        for slot in [6, 7] { // GetNextSiblingElement, GetPreviousSiblingElement
            let sibling: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32 =
                std::mem::transmute(method(tree, slot));
            let mut current = e;
            for step in 0..3 {
                let mut next = std::ptr::null_mut();
                let hr = sibling(tree, current, &mut next);
                if current != e {
                    release(current);
                }
                if hr < 0 || next.is_null() {
                    break;
                }
                if let Some(rect) = bounds(next) {
                    rects.push(rect);
                }
                current = next;
                if step == 2 || current == e {
                    release(next);
                    break;
                }
            }
        }
        release(tree);
        rects
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Access::*;

    fn field(kind: i32) -> Properties {
        Properties { kind: Some(kind), password: Some(false), enabled: Some(true),
            offscreen: Some(false), value_ro: None, focusable: Some(true) }
    }

    #[test]
    fn chromium_search_combo() {
        let mut combo = field(COMBO);
        combo.value_ro = Some(false);
        assert_eq!(combo.access(|| None), Writable);
        assert_eq!(combo.access(|| Some(true)), Blocked);
        combo.value_ro = None;
        assert_eq!(combo.access(|| Some(false)), Writable);
        assert_eq!(combo.access(|| None), Unknown);
    }

    #[test]
    fn browser_editors_and_static_content() {
        assert_eq!(field(EDIT).access(|| None), Writable);
        assert_eq!(field(DOCUMENT).access(|| Some(false)), Writable);
        assert_eq!(field(DOCUMENT).access(|| None), Unknown);
        for kind in [50020, 50033] {
            assert_eq!(field(kind).access(|| Some(false)), Unknown);
        }
        assert_eq!(Properties { password: None, ..field(EDIT) }.access(|| Some(false)), Unknown);
    }

    #[test]
    fn explicit_denials_prevent_native_fallback() {
        for props in [
            Properties { password: Some(true), ..field(EDIT) },
            Properties { enabled: Some(false), ..field(COMBO) },
            Properties { offscreen: Some(true), ..field(DOCUMENT) },
            Properties { value_ro: Some(true), ..field(EDIT) },
        ] {
            assert_eq!(props.access(|| Some(false)), Blocked);
        }
    }

    #[test]
    fn chromium_focusable_contenteditable_group() {
        let group = field(GROUP);
        assert_eq!(group.access(|| Some(false)), Writable);
        assert_eq!(group.access(|| Some(true)), Blocked);
        assert_eq!(group.access(|| None), Unknown);
        assert_eq!(Properties { focusable: Some(false), ..field(GROUP) }.access(|| Some(false)), Unknown);
        assert_eq!(Properties { password: Some(true), ..field(GROUP) }.access(|| Some(false)), Blocked);
    }
}
