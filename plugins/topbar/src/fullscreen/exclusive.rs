//! Whether a game owns a screen exclusively, and Windows `SHQueryUserNotificationState` classification.

#[link(name = "gdi32")]
unsafe extern "system" {
    /// d3dkmthk.h: TRUE while any device owns a video present source exclusively. No arguments; any process may ask.
    fn D3DKMTCheckExclusiveOwnership() -> u8;
}

pub(crate) fn quns_is_fullscreen(state: i32) -> bool {
    matches!(state, 2..=4) // QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE
}

/// Exclusive Direct3D fullscreen or presentation mode only — borderless windowed games report `QUNS_BUSY` (2).
pub(crate) fn quns_is_exclusive_fullscreen(state: i32) -> bool {
    matches!(state, 3 | 4) // QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE
}

/// True when Windows reports a fullscreen game, video, or presentation via `SHQueryUserNotificationState`.
pub(crate) unsafe fn quns_fullscreen() -> bool {
    let mut q = 0;
    windows_sys::Win32::UI::Shell::SHQueryUserNotificationState(&mut q) >= 0 && quns_is_fullscreen(q)
}

/// True when Windows reports exclusive Direct3D fullscreen or presentation mode via `SHQueryUserNotificationState`.
pub(crate) unsafe fn quns_exclusive_fullscreen() -> bool {
    let mut q = 0;
    windows_sys::Win32::UI::Shell::SHQueryUserNotificationState(&mut q) >= 0 && quns_is_exclusive_fullscreen(q)
}

/// Whether asking the graphics kernel (`D3DKMTCheckExclusiveOwnership`) can still change the answer. As a defensive
/// guard (#4025: the reporter's wake premise did not reproduce in a controlled A/B, so this is not a proven cure for
/// the stutter) the kernel is not polled in the steady state: it runs only when QUNS itself is ambiguous
/// (`QUNS_BUSY` / `QUNS_PRESENTATION_MODE`) or the bar already sees a fullscreen window (QUNS gives no useful answer
/// under WinRust, with no Explorer tray, and never answers `QUNS_RUNNING_D3D_FULL_SCREEN` there), and never when QUNS
/// already confirms exclusive ownership. No adapter power state may suppress the question: an exclusive game can run
/// on a different adapter than a sleeping one, and skipping the kernel then would show popups over it (#723).
pub(super) fn should_query_kernel_ownership(quns: Option<i32>, fullscreen_window: bool) -> bool {
    match quns {
        Some(3) => false, // QUNS_RUNNING_D3D_FULL_SCREEN
        Some(q) if quns_is_fullscreen(q) => true,
        _ => fullscreen_window,
    }
}

/// `quns`: Windows' notification state, if it gave one; `kernel`: the graphics kernel says a screen is owned.
pub(super) fn owns_the_screen(quns: Option<i32>, kernel: bool) -> bool {
    kernel || quns == Some(3) // QUNS_RUNNING_D3D_FULL_SCREEN
}

/// A game owns a screen exclusively: not a borderless window, and not a game under "fullscreen optimizations", which
/// Windows composes like one. A window raised over such a game makes it lose full screen and minimize (#723), so what
/// is only shown, not needed, stays away. Two answers that do not depend on each other, and either is enough: Windows'
/// notification state and the graphics kernel's own.
pub(crate) unsafe fn exclusive_fullscreen() -> bool {
    let mut q = 0;
    let quns = (windows_sys::Win32::UI::Shell::SHQueryUserNotificationState(&mut q) >= 0).then_some(q);
    // No kernel poll on the idle desktop (#4025): ask it only when QUNS is ambiguous or a fullscreen window is in
    // front, so the steady state (e.g. QUNS=1 with no fullscreen window under WinRust) never reaches the kernel.
    let fullscreen_window = crate::FULLSCREEN.load(std::sync::atomic::Ordering::Relaxed);
    let kernel = should_query_kernel_ownership(quns, fullscreen_window) && D3DKMTCheckExclusiveOwnership() != 0;
    owns_the_screen(quns, kernel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_owns_the_screen_when_either_answer_says_so() {
        assert!(owns_the_screen(Some(3), false)); // Windows: a Direct3D app in exclusive full screen
        assert!(owns_the_screen(Some(5), true) && owns_the_screen(None, true)); // the graphics kernel
        // a fullscreen window, a presentation, nothing at all: none of them owns it
        for quns in [None, Some(1), Some(2), Some(4), Some(5), Some(6), Some(7)] {
            assert!(!owns_the_screen(quns, false), "{quns:?}");
        }
    }

    #[test]
    fn kernel_ownership_check_skips_desktop_and_known_exclusive_only() {
        // steady state: no fullscreen window and a desktop QUNS state never touch the kernel (#4025)
        for quns in [None, Some(0), Some(1), Some(5), Some(6), Some(7), Some(99)] {
            assert!(!should_query_kernel_ownership(quns, false), "{quns:?}");
        }
        // QUNS_RUNNING_D3D_FULL_SCREEN (3) already confirms exclusive ownership without the kernel
        assert!(!should_query_kernel_ownership(Some(3), false));
        assert!(!should_query_kernel_ownership(Some(3), true));
        // QUNS_BUSY (2) / QUNS_PRESENTATION_MODE (4): the kernel tells them from exclusive fullscreen
        for quns in [Some(2), Some(4)] {
            assert!(should_query_kernel_ownership(quns, false), "{quns:?}");
            assert!(should_query_kernel_ownership(quns, true), "{quns:?}");
        }
        // QUNS gives nothing useful (failure, or the tray's answer under WinRust, which is never 3): a fullscreen
        // window in front is the signal, so a real exclusive game still reaches the kernel
        for quns in [None, Some(1), Some(5)] {
            assert!(should_query_kernel_ownership(quns, true), "{quns:?}");
        }
    }
}
