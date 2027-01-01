//! Materials-domain overrides layered over `UserOverrides`. All fields are `Option` with
//! `Default = None`, so adding them is a zero-regression change for the 15 original themes.

/// Materials-specific user overrides (opt-in).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MaterialsOverrides {
    pub aero_reflection_parallax: Option<bool>,
    pub texture_pack_id: Option<String>,
    pub reveal_highlight: Option<bool>,
    pub internal_shadows: Option<bool>,
}

impl MaterialsOverrides {
    /// Returns `true` when no materials override is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
