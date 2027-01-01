//! Core main-bar state, window procedure, timers, input, wheel, and click dispatch.

pub(crate) mod state;
pub(crate) mod click;
pub(crate) mod proc;
mod reload;
mod style_cleanup;
pub(crate) mod timer;
pub(crate) mod hover;
pub(crate) mod input;
pub(crate) mod wheel;
