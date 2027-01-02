//! Style-agnostic Win32 IME composition, candidate positioning, and TSF hooks for owner-drawn text inputs.

use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    UI::{
        Input::{
            Ime::{
                CANDIDATEFORM, CFS_CANDIDATEPOS, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, CPS_COMPLETE,
                GCS_COMPATTR, GCS_COMPCLAUSE, GCS_COMPSTR, GCS_CURSORPOS, GCS_RESULTSTR, HIMC,
                IMR_CANDIDATEWINDOW, IMR_COMPOSITIONWINDOW, ISC_SHOWUICOMPOSITIONWINDOW,
                NI_COMPOSITIONSTR, ImmGetCompositionStringW, ImmGetContext, ImmNotifyIME,
                ImmReleaseContext, ImmSetCandidateWindow, ImmSetCompositionWindow,
            },
            KeyboardAndMouse::GetFocus,
        },
        WindowsAndMessaging::SetCaretPos,
    },
};

/// How the IME candidate list is anchored relative to the caret/composition point.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum CandidateMode {
    /// Place the candidate list directly at `(x, candidate_y)` (`CFS_CANDIDATEPOS`).
    #[default]
    Point,
    /// Keep the candidate list clear of `(x, composition_y)..(x + 1, candidate_y)` (`CFS_EXCLUDE`).
    Exclude,
}

/// Client-coordinate anchor where the IME should place its composition text and candidate list.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ImeAnchor {
    pub x: i32,
    pub composition_y: i32,
    pub candidate_y: i32,
    pub mode: CandidateMode,
}

impl ImeAnchor {
    pub const fn point(x: i32, composition_y: i32, candidate_y: i32) -> Self {
        Self { x, composition_y, candidate_y, mode: CandidateMode::Point }
    }

    pub const fn exclude(x: i32, composition_y: i32, candidate_y: i32) -> Self {
        Self { x, composition_y, candidate_y, mode: CandidateMode::Exclude }
    }
}

/// One `WM_IME_COMPOSITION` update read from the window's input context.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Composition {
    pub result: String,
    pub preedit: String,
    pub caret_utf16: usize,
}

/// Masks out the default floating IME composition window on `WM_IME_SETCONTEXT` so owner-drawn fields paint preedit inline.
pub const fn mask_composition_ui(lp: LPARAM) -> LPARAM {
    lp & !(ISC_SHOWUICOMPOSITIONWINDOW as isize)
}

/// Builds a `COMPOSITIONFORM` for `ImmSetCompositionWindow` or `IMR_COMPOSITIONWINDOW`.
pub fn composition_form(anchor: ImeAnchor) -> COMPOSITIONFORM {
    COMPOSITIONFORM {
        dwStyle: CFS_POINT,
        ptCurrentPos: POINT { x: anchor.x, y: anchor.composition_y },
        rcArea: RECT {
            left: anchor.x,
            top: anchor.composition_y,
            right: anchor.x + 1,
            bottom: anchor.candidate_y,
        },
    }
}

/// Builds a `CANDIDATEFORM` for `ImmSetCandidateWindow` or `IMR_CANDIDATEWINDOW`.
pub fn candidate_form(anchor: ImeAnchor) -> CANDIDATEFORM {
    let area = RECT {
        left: anchor.x,
        top: anchor.composition_y,
        right: anchor.x + 1,
        bottom: anchor.candidate_y,
    };
    match anchor.mode {
        CandidateMode::Point => CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_CANDIDATEPOS,
            ptCurrentPos: POINT { x: anchor.x, y: anchor.candidate_y },
            rcArea: area,
        },
        CandidateMode::Exclude => CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_EXCLUDE,
            ptCurrentPos: POINT { x: anchor.x, y: anchor.composition_y },
            rcArea: area,
        },
    }
}

/// Updates the IMM composition and candidate window positions for `hwnd`.
///
/// # Safety
/// `hwnd` must be a valid window handle owned by the calling thread (or null, in which case this is a no-op).
pub unsafe fn set_window_pos(hwnd: HWND, anchor: ImeAnchor) {
    if hwnd.is_null() {
        return;
    }
    let imc = unsafe { ImmGetContext(hwnd) };
    if imc.is_null() {
        return;
    }
    let cf = composition_form(anchor);
    let cand = candidate_form(anchor);
    unsafe {
        ImmSetCompositionWindow(imc, &cf);
        ImmSetCandidateWindow(imc, &cand);
        ImmReleaseContext(hwnd, imc);
    }
}

/// Moves the hidden Win32 system caret so TSF clients that track caret coordinates follow the owner-drawn caret.
///
/// # Safety
/// `hwnd` must be a valid window handle owned by the calling thread (or null).
pub unsafe fn sync_system_caret(hwnd: HWND, anchor: ImeAnchor) {
    if !hwnd.is_null() && unsafe { GetFocus() } == hwnd {
        unsafe { SetCaretPos(anchor.x, anchor.composition_y) };
    }
}

/// Answers `WM_IME_REQUEST` (`IMR_COMPOSITIONWINDOW` / `IMR_CANDIDATEWINDOW`) for TSF IMEs.
/// Returns `1` when answered, `0` when the caller should forward to `DefWindowProcW`.
///
/// # Safety
/// When `wp` is `IMR_COMPOSITIONWINDOW` or `IMR_CANDIDATEWINDOW` and `lp != 0`, `lp` must point to a valid
/// writable `COMPOSITIONFORM` or `CANDIDATEFORM` respectively, as guaranteed by Win32 `WM_IME_REQUEST`.
pub unsafe fn handle_ime_request(anchor: Option<ImeAnchor>, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(anchor) = anchor else { return 0 };
    if lp == 0 {
        return 0;
    }
    match wp as u32 {
        IMR_COMPOSITIONWINDOW => {
            let cf = lp as usize as *mut COMPOSITIONFORM;
            unsafe { *cf = composition_form(anchor) };
            1
        }
        IMR_CANDIDATEWINDOW => {
            let cand = lp as usize as *mut CANDIDATEFORM;
            unsafe { *cand = candidate_form(anchor) };
            1
        }
        _ => 0,
    }
}

/// Reads the committed result string, in-progress preedit string, and caret offset from `WM_IME_COMPOSITION`.
/// Returns `None` if no input context is attached or reading `GCS_RESULTSTR` fails (caller should call `DefWindowProcW`).
///
/// # Safety
/// `hwnd` must be a valid window handle owned by the calling thread.
pub unsafe fn read_composition(hwnd: HWND, flags: u32) -> Option<Composition> {
    unsafe fn read_utf16(imc: HIMC, kind: u32) -> Option<Vec<u16>> {
        let bytes = unsafe { ImmGetCompositionStringW(imc, kind, null_mut(), 0) };
        if bytes < 0 || bytes % 2 != 0 {
            return None;
        }
        if bytes == 0 {
            return Some(Vec::new());
        }
        let mut buf = vec![0u16; bytes as usize / 2];
        let got = unsafe { ImmGetCompositionStringW(imc, kind, buf.as_mut_ptr().cast(), bytes as u32) };
        if got < 0 || got > bytes || got % 2 != 0 {
            return None;
        }
        buf.truncate(got as usize / 2);
        Some(buf)
    }

    if hwnd.is_null() {
        return None;
    }
    let imc = unsafe { ImmGetContext(hwnd) };
    if imc.is_null() {
        return None;
    }
    let result = if flags & GCS_RESULTSTR != 0 { unsafe { read_utf16(imc, GCS_RESULTSTR) } } else { Some(Vec::new()) };
    let preedit = if flags & (GCS_COMPSTR | GCS_CURSORPOS | GCS_COMPATTR | GCS_COMPCLAUSE) != 0 {
        unsafe { read_utf16(imc, GCS_COMPSTR) }.unwrap_or_default()
    } else {
        Vec::new()
    };
    let caret_utf16 = usize::try_from(unsafe { ImmGetCompositionStringW(imc, GCS_CURSORPOS, null_mut(), 0) }).unwrap_or(usize::MAX);
    unsafe { ImmReleaseContext(hwnd, imc) };
    let result = result?;
    Some(Composition {
        result: String::from_utf16_lossy(&result),
        preedit: String::from_utf16_lossy(&preedit),
        caret_utf16,
    })
}

/// Asks the IME to commit its unfinished composition string before moving focus or closing the window.
///
/// # Safety
/// `hwnd` must be a valid window handle owned by the calling thread (or null).
pub unsafe fn complete_composition(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let imc = unsafe { ImmGetContext(hwnd) };
    if !imc.is_null() {
        unsafe {
            ImmNotifyIME(imc, NI_COMPOSITIONSTR, CPS_COMPLETE, 0);
            ImmReleaseContext(hwnd, imc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_composition_ui_clears_only_composition_window_bit() {
        let bit = ISC_SHOWUICOMPOSITIONWINDOW as isize;
        assert_eq!(mask_composition_ui(bit), 0);
        assert_eq!(mask_composition_ui(bit | 0x1), 0x1);
    }

    #[test]
    fn forms_and_tsf_requests_match_point_and_exclude_modes() {
        let pt = ImeAnchor::point(42, 18, 64);
        let mut cf: COMPOSITIONFORM = unsafe { std::mem::zeroed() };
        let mut cand: CANDIDATEFORM = unsafe { std::mem::zeroed() };
        unsafe {
            assert_eq!(handle_ime_request(None, IMR_COMPOSITIONWINDOW as WPARAM, &mut cf as *mut _ as LPARAM), 0);
            assert_eq!(handle_ime_request(Some(pt), IMR_COMPOSITIONWINDOW as WPARAM, 0), 0);
            assert_eq!(handle_ime_request(Some(pt), IMR_COMPOSITIONWINDOW as WPARAM, &mut cf as *mut _ as LPARAM), 1);
            assert_eq!(handle_ime_request(Some(pt), IMR_CANDIDATEWINDOW as WPARAM, &mut cand as *mut _ as LPARAM), 1);
            assert_eq!(handle_ime_request(Some(pt), 0xFFFF, &mut cand as *mut _ as LPARAM), 0);
        }
        assert_eq!((cf.dwStyle, cf.ptCurrentPos.x, cf.ptCurrentPos.y), (CFS_POINT, 42, 18));
        assert_eq!((cand.dwIndex, cand.dwStyle, cand.ptCurrentPos.x, cand.ptCurrentPos.y), (0, CFS_CANDIDATEPOS, 42, 64));

        let ex = ImeAnchor::exclude(10, 20, 48);
        let ex_cand = candidate_form(ex);
        assert_eq!((ex_cand.dwStyle, ex_cand.ptCurrentPos.x, ex_cand.ptCurrentPos.y), (CFS_EXCLUDE, 10, 20));
        assert_eq!((ex_cand.rcArea.left, ex_cand.rcArea.top, ex_cand.rcArea.right, ex_cand.rcArea.bottom), (10, 20, 11, 48));
    }
}
