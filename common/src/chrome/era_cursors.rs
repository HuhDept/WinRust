//! Era-based cursor roles for Chrome Lite (Layer 1, in-process).
//! Pure mapping only: never overrides the resize cursors of window borders.

/// The cursor roles the shell can show for a hit-test region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorRole {
    Arrow,
    Hand,
    IBeam,
    Wait,
    SizeNs,
    SizeWe,
    SizeNwse,
    SizeNesw,
}

/// Maps a `WM_NCHITTEST` code to a cursor role.
/// `HTCLIENT` -> `Arrow`; the border codes keep their resize roles so the
/// window edges keep working while the era scheme is active.
pub fn role_for_hittest(ht: isize) -> Option<CursorRole> {
    const HTERROR: isize = -2;
    const HTTRANSPARENT: isize = -1;
    const HTNOWHERE: isize = 0;
    const HTCLIENT: isize = 1;
    const HTCAPTION: isize = 2;
    const HTSYSMENU: isize = 3;
    const HTGROWBOX: isize = 4;
    const HTMENU: isize = 5;
    const HTHSCROLL: isize = 6;
    const HTVSCROLL: isize = 7;
    const HTLEFT: isize = 10;
    const HTRIGHT: isize = 11;
    const HTTOP: isize = 12;
    const HTTOPLEFT: isize = 13;
    const HTTOPRIGHT: isize = 14;
    const HTBOTTOM: isize = 15;
    const HTBOTTOMLEFT: isize = 16;
    const HTBOTTOMRIGHT: isize = 17;
    match ht {
        HTERROR | HTTRANSPARENT | HTNOWHERE => None,
        HTCLIENT => Some(CursorRole::Arrow),
        HTCAPTION | HTSYSMENU | HTGROWBOX | HTMENU | HTHSCROLL | HTVSCROLL => Some(CursorRole::Arrow),
        HTLEFT | HTRIGHT => Some(CursorRole::SizeWe),
        HTTOP | HTBOTTOM => Some(CursorRole::SizeNs),
        HTTOPLEFT | HTBOTTOMRIGHT => Some(CursorRole::SizeNwse),
        HTTOPRIGHT | HTBOTTOMLEFT => Some(CursorRole::SizeNesw),
        _ => Some(CursorRole::Arrow),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_is_arrow() {
        assert_eq!(role_for_hittest(1), Some(CursorRole::Arrow));
        assert_eq!(role_for_hittest(0), None, "HTNOWHERE has no role");
    }

    #[test]
    fn borders_keep_resize_roles() {
        assert_eq!(role_for_hittest(10), Some(CursorRole::SizeWe), "HTLEFT");
        assert_eq!(role_for_hittest(11), Some(CursorRole::SizeWe), "HTRIGHT");
        assert_eq!(role_for_hittest(12), Some(CursorRole::SizeNs), "HTTOP");
        assert_eq!(role_for_hittest(15), Some(CursorRole::SizeNs), "HTBOTTOM");
        assert_eq!(role_for_hittest(13), Some(CursorRole::SizeNwse), "HTTOPLEFT");
        assert_eq!(role_for_hittest(17), Some(CursorRole::SizeNwse), "HTBOTTOMRIGHT");
        assert_eq!(role_for_hittest(14), Some(CursorRole::SizeNesw), "HTTOPRIGHT");
        assert_eq!(role_for_hittest(16), Some(CursorRole::SizeNesw), "HTBOTTOMLEFT");
    }

    #[test]
    fn caption_and_menu_stay_arrow() {
        assert_eq!(role_for_hittest(2), Some(CursorRole::Arrow), "HTCAPTION");
        assert_eq!(role_for_hittest(3), Some(CursorRole::Arrow), "HTSYSMENU");
        assert_eq!(role_for_hittest(5), Some(CursorRole::Arrow), "HTMENU");
    }
}
