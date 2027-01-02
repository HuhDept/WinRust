//! Shared Developer Updates build discovery and GCM-authenticated artifact download.
//! Discovery is strictly anonymous against official `HuhDept/WinRust` `build.yml` `main` push runs.
//! Downloads require interactive user-context Git Credential Manager auth and never auto-execute unsigned installers.
use crate::tr;
use std::io::Write;

mod dialogs;
mod discovery;
mod download;
mod gcm;
mod manifest;
mod public_http;
mod progress;
pub use progress::progress_label;
#[cfg(feature = "ed25519-dalek")]
mod signed;
#[cfg(feature = "ed25519-dalek")]
pub use signed::{probe_signed_dev, verify_dev_manifest};
mod winhttp;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod gcm_tests;

pub use dialogs::{enable_dev_spec, gcm_missing_spec, gcm_signin_spec, stable_restore_spec, unsigned_install_spec};
pub use discovery::{discover_latest, find_build_by_ids, parse_eligible_runs, pick_artifact_for_arch, runs_api_url, validate_artifact_url, validate_artifact_url_for_id};
pub use download::{VerifiedArtifact, download_and_verify, extract_verified_installer_to, inspect_installer_archive};
pub use gcm::{AuthContext, AuthMode, CmdOutput, CmdRunner, GcmStatus, SystemCmdRunner, Token, active_credential_helpers, current_auth_context, detect_gcm, eval_auth_context, request_token};
pub use manifest::{DEV_MANIFEST_MAGIC, DEV_RELEASE_BASE, DEV_UPDATE_PUBKEY, DevManifest, dev_asset_name, dev_key_configured, dev_manifest_sig_url, dev_manifest_url, dev_signing_configured, dev_versioned_asset_name, parse_dev_manifest_body};
pub use public_http::{download_public_dev_asset, get_https, get_public_dev_bytes, is_allowed_dev_release_url};
pub use winhttp::{WinHttpClient, is_allowed_redirect_host, parse_https_url, should_send_auth};

pub const OFFICIAL_REPO: &str = "HuhDept/WinRust";
pub const WORKFLOW_FILE: &str = "build.yml";
pub const WORKFLOW_PATH: &str = ".github/workflows/build.yml";
pub const MAIN_BRANCH: &str = "main";
pub const PUSH_EVENT: &str = "push";
pub const INSTALLER_ENTRY: &str = "plugin-launcher.exe";
pub const MAX_API_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_ARCHIVE_BYTES: u64 = 150 * 1024 * 1024;
pub const MAX_INSTALLER_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_REDIRECTS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X64,
    Arm64,
}

impl Arch {
    /// Returns the matching developer artifact architecture for this binary, if supported.
    pub fn current() -> Option<Self> {
        if cfg!(target_arch = "x86_64") {
            Some(Self::X64)
        } else if cfg!(target_arch = "aarch64") {
            Some(Self::Arm64)
        } else {
            None
        }
    }

    pub const fn artifact_name(self) -> &'static str {
        match self {
            Self::X64 => "WinRust",
            Self::Arm64 => "WinRust-arm64",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::X64 => "x64",
            Self::Arm64 => "arm64",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevBuild {
    pub run_id: u64,
    pub run_number: u64,
    pub commit_sha: String,
    pub arch: Arch,
    pub artifact_id: u64,
    pub artifact_name: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub download_url: String,
    pub expires_at: Option<String>,
}

impl DevBuild {
    pub fn short_sha(&self) -> &str {
        self.commit_sha.get(..7).unwrap_or(&self.commit_sha)
    }

    pub fn commit_url(&self) -> String {
        format!("https://github.com/{OFFICIAL_REPO}/commit/{}", self.commit_sha)
    }

    pub fn run_url(&self) -> String {
        format!("https://github.com/{OFFICIAL_REPO}/actions/runs/{}", self.run_id)
    }
}

#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// Transport abstraction so discovery and download logic can run against mock responses in tests.
pub trait HttpClient {
    /// Performs an anonymous HTTPS GET against a GitHub API URL (never attaches credentials).
    fn get_json(&self, url: &str) -> Result<HttpResponse, DevError>;

    /// Downloads an Actions artifact zip using `token` on the initial API hop only; strips auth on redirects.
    fn download_artifact(&self, url: &str, token: &Token, max_bytes: u64, dst: &mut dyn Write) -> Result<u64, DevError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DevError {
    UnsupportedArch,
    GitMissing,
    GcmMissing,
    AuthRequired,
    AuthCancelled,
    ElevatedContextBlocked,
    SystemContextBlocked,
    AuthContextUnknown(String),
    Unauthorized,
    Forbidden(String),
    NotFound,
    Expired,
    RateLimited(Option<String>),
    Network(String),
    InvalidResponse(String),
    InvalidRedirect(String),
    NoEligibleBuild,
    SizeMismatch { expected: u64, actual: u64 },
    DigestMismatch,
    InvalidArchive(String),
    SigningKeyMissing,
    Io(String),
}

impl DevError {
    pub fn message(&self) -> String {
        match self {
            Self::UnsupportedArch => tr!("common_lib.this_cpu_architecture_is_not_supported_f").into(),
            Self::GitMissing => tr!("common_lib.git_for_windows_is_required_to_download").into(),
            Self::GcmMissing => tr!("common_lib.git_credential_manager_gcm_is_required").into(),
            Self::AuthRequired => tr!("common_lib.github_sign_in_through_gcm_is_required").into(),
            Self::AuthCancelled => tr!("common_lib.github_sign_in_was_canceled").into(),
            Self::ElevatedContextBlocked => tr!("common_lib.gcm_authentication_cannot_run_inside_an").into(),
            Self::SystemContextBlocked => tr!("common_lib.gcm_authentication_cannot_run_as_system").into(),
            Self::AuthContextUnknown(d) => trf!("common_lib.could_not_verify_windows_security_contex", d = d),
            Self::Unauthorized => tr!("common_lib.github_rejected_the_credential_http_401").into(),
            Self::Forbidden(d) if d.is_empty() => tr!("common_lib.insufficient_permissions_to_download_the").into(),
            Self::Forbidden(d) => trf!("common_lib.access_denied_http_403", d = d),
            Self::NotFound => tr!("common_lib.build_or_artifact_not_found_on_github_ht").into(),
            Self::Expired => tr!("common_lib.the_build_artifact_has_expired").into(),
            Self::RateLimited(Some(reset)) => trf!("common_lib.github_rate_limit_reached_resets_at", reset = reset),
            Self::RateLimited(None) => tr!("common_lib.github_rate_limit_reached_try_again_late").into(),
            Self::Network(d) => trf!("common_lib.network_error", d = d),
            Self::InvalidResponse(d) => trf!("common_lib.invalid_github_api_response", d = d),
            Self::InvalidRedirect(d) => trf!("common_lib.rejected_redirect", d = d),
            Self::NoEligibleBuild => tr!("common_lib.no_eligible_successful_main_branch_build").into(),
            Self::SizeMismatch { expected, actual } => trf!("common_lib.archive_size_mismatch_expected_bytes_got", actual = actual, expected = expected),
            Self::DigestMismatch => tr!("common_lib.archive_sha_256_does_not_match_github_s").into(),
            Self::InvalidArchive(d) => trf!("common_lib.invalid_build_archive", d = d),
            Self::SigningKeyMissing => tr!("common_lib.developer_signing_key_is_not_configured").into(),
            Self::Io(d) => trf!("common_lib.file_error", d = d),
        }
    }
}

pub fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn is_valid_commit_sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn parse_sha256_digest(s: &str) -> Option<String> {
    let hex = s.strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.to_ascii_lowercase())
}

pub fn map_http_status(status: u16, headers: &[(String, String)], body_hint: &str) -> DevError {
    let hdr = |n: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(n)).map(|(_, v)| v.as_str());
    match status {
        401 => DevError::Unauthorized,
        404 => DevError::NotFound,
        410 => DevError::Expired,
        429 => DevError::RateLimited(hdr("Retry-After").or_else(|| hdr("X-RateLimit-Reset")).map(str::to_string)),
        403 => {
            let lower = body_hint.to_ascii_lowercase();
            let exhausted = hdr("X-RateLimit-Remaining").is_some_and(|v| v.trim() == "0")
                || lower.contains("rate limit");
            if exhausted {
                DevError::RateLimited(hdr("X-RateLimit-Reset").map(str::to_string))
            } else {
                DevError::Forbidden(body_hint.chars().take(160).collect())
            }
        }
        _ => DevError::Network(format!("HTTP {status}")),
    }
}
