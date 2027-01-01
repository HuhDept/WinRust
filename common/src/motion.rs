//! Windows' "Animation effects" switch (Settings -> Accessibility -> Visual effects), SPI_GETCLIENTAREAANIMATION.
//! Every self-drawn WinRust animation follows `enabled()`: when it is off, hover and press highlights, slides, fades,
//! the island's spring and the search card's glide jump straight to their end state.
//!
//! In this build WinRust's animations are removed: `enabled` always answers false, so the search card opens and
//! changes height at once (no fade, slide, selection glide or menu fade), and the bar, panels, explorer, settings,
//! wintools and lyrics draw their end states directly.

/// Whether WinRust animations are on. Removed in this build: always false.
pub fn enabled() -> bool {
    false
}
