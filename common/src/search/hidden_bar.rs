//! What the search card does when it opens while the taskbar is hidden. The bar's settings write the choice, and two
//! programs act on it: topbar (shows the bar) and rs-launcher (puts the card at the bar's edge).

pub const FILE: &str = "topbar-search-hidden-bar.txt";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u32)]
pub enum HiddenBar {
    /// The bar stays hidden and the card opens where it always does.
    #[default]
    Leave = 0,
    /// The bar comes back for as long as the card is open.
    ShowBar = 1,
    /// The bar stays hidden and the card opens at the bar's edge of the screen.
    AtEdge = 2,
}

pub const ALL: [HiddenBar; 3] = [HiddenBar::Leave, HiddenBar::ShowBar, HiddenBar::AtEdge];

impl HiddenBar {
    pub fn from_opt(v: u32) -> HiddenBar {
        match v {
            1 => HiddenBar::ShowBar,
            2 => HiddenBar::AtEdge,
            _ => HiddenBar::Leave,
        }
    }

    /// The saved choice, read from the file each time.
    pub fn saved() -> HiddenBar {
        let text = std::env::var_os("APPDATA").and_then(|a| std::fs::read_to_string(std::path::PathBuf::from(a).join(FILE)).ok());
        HiddenBar::from_opt(text.and_then(|t| t.trim().parse().ok()).unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_survives_its_file_and_an_unknown_one_changes_nothing() {
        for c in ALL {
            assert_eq!(HiddenBar::from_opt(c as u32), c);
        }
        assert_eq!(HiddenBar::from_opt(7), HiddenBar::Leave);
    }
}
