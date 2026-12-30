//! Square or round corners in every style, over the style's own (#1741).
use super::{CachedU8, CornerMode, Style};
use std::io;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Corners {
    /// As the style has them.
    Style,
    Round,
    Square,
}

pub const CORNERS: [Corners; 3] = [Corners::Style, Corners::Round, Corners::Square];

static CORNER: CachedU8 = CachedU8::new("corners.txt", 0);

#[cfg(test)]
fn parse(text: Option<&str>) -> u8 {
    match text.map(str::trim) {
        Some("round") => 1,
        Some("square") => 2,
        _ => 0,
    }
}

/// The user's choice (overrides.txt / corners.txt: round, square, or nothing for the style's own). Re-read once a second.
pub fn corners() -> Corners {
    match super::user_overrides().corners {
        Some(CornerMode::Round) => Corners::Round,
        Some(CornerMode::Square) => Corners::Square,
        None => Corners::Style,
    }
}

/// The caller announces it with `broadcast()`.
pub fn try_set_corners(c: Corners) -> io::Result<()> {
    CORNER.set(c as u8, ["", "round", "square"][c as usize])?;
    let next = match c {
        Corners::Style => None,
        Corners::Round => Some(CornerMode::Round),
        Corners::Square => Some(CornerMode::Square),
    };
    let _ = super::try_update_overrides(|o| o.corners = next);
    Ok(())
}

pub(super) fn invalidate_corners() {
    CORNER.invalidate();
}

/// Whether `s` has square corners with the choice `c`. Explicit `Round`/`Square` overrides every style, including Win98.
pub(super) fn square_with(s: Style, c: Corners) -> bool {
    match c {
        Corners::Style => super::preset_for(s).chrome.corners == CornerMode::Square,
        Corners::Round => false,
        Corners::Square => true,
    }
}

#[cfg(test)]
mod tests {
    use super::super::ALL;
    use super::*;

    #[test]
    fn explicit_corner_override_wins_in_every_style_including_win98() {
        for s in ALL {
            assert_eq!(
                square_with(s, Corners::Style),
                matches!(
                    s,
                    Style::Terminal
                        | Style::Win98
                        | Style::WinXpClassic
                        | Style::Win8Classic
                        | Style::Win81Classic
                        | Style::Win10Classic
                ),
                "{s:?}"
            );
            assert!(!square_with(s, Corners::Round), "round must win in {s:?}");
            assert!(square_with(s, Corners::Square), "square must win in {s:?}");
        }
    }

    #[test]
    fn the_file_is_read_and_anything_else_is_the_styles_own() {
        assert_eq!([parse(Some("round\r\n")), parse(Some(" square ")), parse(Some("")), parse(Some("oval")), parse(None)], [1, 2, 0, 0, 0]);
        assert!(CORNERS.iter().enumerate().all(|(i, &c)| c as usize == i));
    }
}
