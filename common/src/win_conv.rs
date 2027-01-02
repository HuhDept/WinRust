//! Centralized handle conversions between `windows-sys` and `windows` (0.62).
//!
//! Keeps raw handle bridging in one place so callers do not duplicate pointer casts
//! across DWrite, D2D, audio, radios, or future rendering backends.

#[cfg(any(feature = "dwrite", feature = "audio", feature = "apps", feature = "radios"))]
mod bridge {
    use windows::Win32::{Foundation as wf, Graphics::Gdi as wg};
    use windows_sys::Win32::{Foundation as sf, Graphics::Gdi as sg};

    /// Converts a `windows-sys` `HWND` into a `windows` `HWND`.
    #[inline]
    pub const fn hwnd_to_win(h: sf::HWND) -> wf::HWND {
        wf::HWND(h)
    }

    /// Converts a `windows` `HWND` into a `windows-sys` `HWND`.
    #[inline]
    pub const fn hwnd_from_win(h: wf::HWND) -> sf::HWND {
        h.0
    }

    /// Converts a `windows-sys` `HANDLE` into a `windows` `HANDLE`.
    #[inline]
    pub const fn handle_to_win(h: sf::HANDLE) -> wf::HANDLE {
        wf::HANDLE(h)
    }

    /// Converts a `windows` `HANDLE` into a `windows-sys` `HANDLE`.
    #[inline]
    pub const fn handle_from_win(h: wf::HANDLE) -> sf::HANDLE {
        h.0
    }

    /// Converts a `windows-sys` `HMONITOR` into a `windows` `HMONITOR`.
    #[inline]
    pub const fn hmonitor_to_win(h: sg::HMONITOR) -> wg::HMONITOR {
        wg::HMONITOR(h)
    }

    /// Converts a `windows` `HMONITOR` into a `windows-sys` `HMONITOR`.
    #[inline]
    pub const fn hmonitor_from_win(h: wg::HMONITOR) -> sg::HMONITOR {
        h.0
    }

    /// Converts a `windows-sys` `HDC` into a `windows` `HDC`.
    #[inline]
    pub const fn hdc_to_win(h: sg::HDC) -> wg::HDC {
        wg::HDC(h)
    }

    /// Converts a `windows` `HDC` into a `windows-sys` `HDC`.
    #[inline]
    pub const fn hdc_from_win(h: wg::HDC) -> sg::HDC {
        h.0
    }
}

#[cfg(any(feature = "dwrite", feature = "audio", feature = "apps", feature = "radios"))]
pub use bridge::*;

#[cfg(all(test, any(feature = "dwrite", feature = "audio", feature = "apps", feature = "radios")))]
mod tests {
    use super::*;
    use core::ffi::c_void;

    #[test]
    fn round_trip_handles_preserve_pointer_identity() {
        let p = 0x1234usize as *mut c_void;
        assert_eq!(hwnd_from_win(hwnd_to_win(p)), p);
        assert_eq!(handle_from_win(handle_to_win(p)), p);
        assert_eq!(hmonitor_from_win(hmonitor_to_win(p)), p);
        assert_eq!(hdc_from_win(hdc_to_win(p)), p);
    }
}
