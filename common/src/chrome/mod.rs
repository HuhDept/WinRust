//! Custom non-client window chrome (`caption_btns`, `nc_frame`) and hybrid DWM Chrome Lite (`lite`).
//!
//! Custom Chrome is opt-in and unconditionally bypassed when `use_native_window_frame == true`.
//! Hybrid apps with Win32 child HWNDs (Explorer, Task Manager) use `lite::apply_chrome_lite`.

pub mod caption_btns;
pub mod lite;
pub mod nc_frame;

pub use caption_btns::{
    CaptionButtonColors, CaptionButtonKind, CaptionClusterLayout, CaptionClusterStyle,
    hit_test_caption,
};
pub use lite::{
    ChromeLiteAttrs, apply_chrome_lite, apply_chrome_lite_attrs, chrome_lite_attrs,
    sync_chrome_lite_rgn,
};
pub use nc_frame::{
    AutoHideEdges, MaximizedInsets, NcButtonTracking, apply_nc_calc_size_rect,
    apply_top_rounded_rgn, compute_maximized_insets, handle_nc_activate, handle_nc_calc_size,
    handle_nc_lbutton_down, handle_nc_lbutton_up, handle_nc_mouse_leave, handle_nc_mouse_move,
    maximized_insets_for_hwnd, needs_top_rounded_rgn, query_autohide_edges_for_hwnd,
    should_bypass_custom_chrome, track_nc_mouse_leave, win10_top_border_px,
};
