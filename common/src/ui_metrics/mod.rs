//! Pure UI geometry metrics, DPI snapping, and per-window scaled metrics caching.
//!
//! Keeps `GeometrySpec` in device-independent pixels (DIPs) inside `ResolvedTheme`, while
//! per-window state (`WindowThemeState`) and physical pixels (`ScaledMetrics`) live on each window.

pub mod geometry;
pub mod scaled;
pub mod snap;

pub use geometry::{CornerRadiusClass, GeometrySpec, TitleAlignment};
pub use scaled::{ScaledMetrics, WindowMetricsCache, WindowThemeState};
pub use snap::{DpiSnap, PhysPoint, PhysRect, unpack_lparam_point};
