//! Explorer-domain overrides layered over `UserOverrides`. All fields are `Option` with
//! `Default = None`, so adding them is a zero-regression change for the 15 original themes.

/// Navigation style for the Explorer shell.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ExplorerNavKind {
    #[default]
    Pane,
    Tabs,
    Bands,
}

/// Toolbar style for the Explorer shell.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ExplorerToolbarKind {
    #[default]
    Classic,
    Ribbon,
    Minimal,
}

/// Status bar style for the Explorer shell.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ExplorerStatusKind {
    #[default]
    None,
    Simple,
    Detailed,
}

/// Explorer-specific user overrides (opt-in).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ExplorerOverrides {
    pub nav_kind: Option<ExplorerNavKind>,
    pub toolbar_kind: Option<ExplorerToolbarKind>,
    pub status_kind: Option<ExplorerStatusKind>,
    pub taskmgr_classic_graph: Option<bool>,
}

impl ExplorerOverrides {
    /// Returns `true` when no explorer override is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
