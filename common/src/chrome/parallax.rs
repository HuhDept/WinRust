//! Re-export of the E12 dynamic parallax contract for chrome consumers.
//!
//! The pure implementation lives in `crate::materials::parallax`; this module only
//! exposes the `ParallaxBudget` type used by `nc_frame` helpers.

pub use crate::materials::parallax::ParallaxBudget;
