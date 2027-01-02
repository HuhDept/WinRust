//! A segmented window owns its individual rounded regions; DWM must not outline their bounding box.

pub(super) fn corner(dock: bool, mac: bool, square: bool, segmented: bool) -> i32 {
    if segmented || mac || (dock && square) { 1 } else if dock { 2 } else { 0 }
}

pub(super) fn border(mac: bool, segmented: bool) -> u32 {
    if mac || segmented { 0xFFFF_FFFE } else { 0xFFFF_FFFF }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segmented_floating_windows_have_no_outer_frame() {
        for dock in [false, true] {
            for square in [false, true] {
                assert_eq!(corner(dock, false, square, true), 1); // DWMWCP_DONOTROUND
                assert_eq!(border(false, true), 0xFFFF_FFFE); // DWMWA_COLOR_NONE
            }
        }
        assert_eq!(corner(true, false, false, false), 2);
        assert_eq!(corner(false, false, false, false), 0);
        assert_eq!(corner(true, false, true, false), 1);
        assert_eq!(border(false, false), 0xFFFF_FFFF); // DWMWA_COLOR_DEFAULT
        assert_eq!(corner(true, true, false, false), 1);
        assert_eq!(border(true, false), 0xFFFF_FFFE);
    }
}
