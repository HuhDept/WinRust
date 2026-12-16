//! Mod manifests and the fail-closed permission bitmask. An unknown permission name rejects the
//! whole manifest: an update to the host must never silently grant a permission a mod asked for.

use serde::Deserialize;

/// Host functions a mod may call, as bits (fail-closed: absence means denied).
pub const PERM_LOG: u32 = 1 << 0; // winrust::log
pub const PERM_BAR_TEXT: u32 = 1 << 1; // winrust::set_bar_text
pub const PERM_CLIPBOARD: u32 = 1 << 2; // winrust::read_clipboard
pub const PERM_FOCUS: u32 = 1 << 3; // winrust::focus_window

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ModManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    /// exported function called by the host buttons
    pub entry: String,
    /// wasmi fuel granted to each call; a tight loop dies well inside it
    pub fuel_per_call: u64,
    /// ceiling on linear memory growth, KiB
    pub max_memory_kb: u32,
    pub permissions: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub struct ManifestError(pub String);

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl ModManifest {
    pub fn parse(toml_text: &str) -> Result<ModManifest, ManifestError> {
        let m: ModManifest =
            toml::from_str(toml_text).map_err(|e| ManifestError(format!("manifest: {e}")))?;
        m.validate()?;
        Ok(m)
    }

    fn validate(&self) -> Result<(), ManifestError> {
        if self.id.is_empty() || self.entry.is_empty() {
            return Err(ManifestError("id and entry are required".into()));
        }
        if self.fuel_per_call == 0 || self.fuel_per_call > 8_000_000_000 {
            return Err(ManifestError("fuel_per_call out of range".into()));
        }
        if !(4..=4096).contains(&self.max_memory_kb) {
            return Err(ManifestError("max_memory_kb out of range".into()));
        }
        Ok(())
    }

    /// Fail-closed: an unknown permission name makes the manifest invalid, not merely ignored.
    pub fn permission_set(&self) -> Result<PermissionSet, ManifestError> {
        PermissionSet::from_names(&self.permissions)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PermissionSet(u32);

impl PermissionSet {
    /// Unknown names fail the whole set instead of being skipped (fail-closed).
    pub fn from_names(names: &[String]) -> Result<PermissionSet, ManifestError> {
        let mut out = PermissionSet::default();
        for n in names {
            match n.as_str() {
                "log" => out.0 |= PERM_LOG,
                "set_bar_text" => out.0 |= PERM_BAR_TEXT,
                "read_clipboard" => out.0 |= PERM_CLIPBOARD,
                "focus_window" => out.0 |= PERM_FOCUS,
                other => return Err(ManifestError(format!("unknown permission: {other}"))),
            }
        }
        Ok(out)
    }

    #[must_use]
    pub const fn allows(&self, bit: u32) -> bool {
        self.0 & bit == bit
    }

    #[must_use]
    pub const fn bits(&self) -> u32 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_permission_fails_closed() {
        let m = ModManifest::parse(
            "id = \"x\"\nname = \"x\"\nversion = \"1\"\nentry = \"run\"\nfuel_per_call = 1000\nmax_memory_kb = 512\npermissions = [\"log\", \"become_admin\"]\n",
        )
        .expect("manifest parses");
        assert!(
            m.permission_set().is_err(),
            "unknown permission must reject the manifest"
        );
    }

    #[test]
    fn bits_are_explicit() {
        let m = ModManifest::parse(
            "id = \"x\"\nname = \"x\"\nversion = \"1\"\nentry = \"run\"\nfuel_per_call = 1000\nmax_memory_kb = 512\npermissions = [\"log\", \"read_clipboard\"]\n",
        )
        .unwrap();
        let p = m.permission_set().unwrap();
        assert!(p.allows(PERM_LOG) && p.allows(PERM_CLIPBOARD));
        assert!(!p.allows(PERM_FOCUS) && !p.allows(PERM_BAR_TEXT));
    }
}
