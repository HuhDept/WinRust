//! Translated text of the Caelestia bar and dashboard.

use winrust_common::tr;

pub(crate) fn desktop() -> &'static str {
    tr!("topbar.desktop")
}
pub(crate) fn nothing_playing() -> &'static str {
    tr!("topbar.nothing_playing_3")
}
pub(crate) fn up() -> &'static str {
    tr!("topbar.up")
}
pub(crate) fn hours() -> &'static str {
    tr!("topbar.hours")
}
pub(crate) fn minutes() -> &'static str {
    tr!("topbar.minutes")
}
pub(crate) fn mon() -> &'static str {
    tr!("topbar.mon")
}
pub(crate) fn tue() -> &'static str {
    tr!("topbar.tue")
}
pub(crate) fn wed() -> &'static str {
    tr!("topbar.wed")
}
pub(crate) fn thu() -> &'static str {
    tr!("topbar.thu")
}
pub(crate) fn fri() -> &'static str {
    tr!("topbar.fri")
}
pub(crate) fn sat() -> &'static str {
    tr!("topbar.sat")
}
pub(crate) fn sun() -> &'static str {
    tr!("topbar.sun")
}
/// Monday first.
pub(crate) fn days() -> [&'static str; 7] {
    [mon(), tue(), wed(), thu(), fri(), sat(), sun()]
}
