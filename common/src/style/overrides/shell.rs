//! Shell-domain overrides layered over `UserOverrides`. All fields are `Option` with
//! `Default = None`, so adding them is a zero-regression change for the 15 original themes.

/// Kind of quick panel shown by the shell.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum QuickPanelKind {
    #[default]
    Compact,
    Expanded,
    Glass,
}

/// Backend used to render Flip 3D.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Flip3dBackend {
    #[default]
    Auto,
    DwmCascade25D,
    WgcPerspective3D,
}

/// Shell-specific user overrides (opt-in).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ShellOverrides {
    pub live_tiles_anim: Option<bool>,
    pub charms_bar_enabled: Option<bool>,
    pub hot_corners_enabled: Option<bool>,
    pub quick_panel_kind: Option<QuickPanelKind>,
    pub aero_peek_enabled: Option<bool>,
    pub flip3d_enabled: Option<bool>,
    pub flip3d_backend: Option<Flip3dBackend>,
}

impl ShellOverrides {
    /// Returns `true` when no shell override is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
