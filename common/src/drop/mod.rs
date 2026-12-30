//! The drop of glass that slider knobs, switches and choices are in the Oxid style. It looks and moves like the one in
//! Oxid's own settings, which rust-glass draws on the graphics card (its `widgets/thumb.rs`, `Material::LENS`): this one is
//! made from the pixels already painted, on the processor, for windows that paint themselves. A drop is a few thousand
//! pixels, so that takes a fraction of a millisecond and needs no graphics device.

mod lens;
mod memo;
mod motion;
mod shape;
pub use lens::{Look, bends, draw, room};
pub use memo::Memo;
pub use motion::{Glide, Seen, Spring, Thumb};

/// A slider's knob at rest and lifted, and the height of its line, logical px.
pub const SLIDER: [(f32, f32); 2] = [(37.0, 24.0), (50.4, 34.6)];
pub const LINE: f32 = 7.2;

/// The knob of a switch `w` x `h` px large: at rest and lifted. `k`: the scale.
pub fn switch(w: f32, h: f32, k: f32) -> [(f32, f32); 2] {
    [(w * 0.6, h - 4.0 * k), (w * 0.867, h * 1.296)]
}

/// A choice in a row of `h` px, its cell `w` px wide: at rest and lifted, px at the scale `k`.
pub fn choice(w: f32, h: f32, k: f32) -> [(f32, f32); 2] {
    [(w, h - 2.0 * k.round().max(1.0)), (w * 1.07 + 4.0 * k, h * 1.34)]
}
