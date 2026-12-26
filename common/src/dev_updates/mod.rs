//! Shared Developer Updates build discovery and GCM-authenticated artifact download.
//! Discovery is strictly anonymous against official `HuhDept/WinRust` `build.yml` `main` push runs.
//! Downloads require interactive user-context Git Credential Manager auth and never auto-execute unsigned installers.
use crate::{t, tf};
use std::io::Write;

mod dialogs;
mod discovery;
mod download;
mod gcm;
mod winhttp;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod gcm_tests;

pub use dialogs::{enable_dev_spec, gcm_missing_spec, gcm_signin_spec, stable_restore_spec};
pub use discovery::{discover_latest, parse_eligible_runs, pick_artifact_for_arch, runs_api_url, validate_artifact_url, validate_artifact_url_for_id};
pub use download::{VerifiedArtifact, download_and_verify, inspect_installer_archive};
pub use gcm::{AuthContext, AuthMode, CmdOutput, CmdRunner, GcmStatus, SystemCmdRunner, Token, active_credential_helpers, current_auth_context, detect_gcm, eval_auth_context, request_token};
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
    Io(String),
}

impl DevError {
    pub fn message(&self) -> String {
        match self {
            Self::UnsupportedArch => t!("Архитектура не поддерживается для dev-сборок.", "This CPU architecture is not supported for developer builds.", tw: "此處理器架構不支援開發者建置。").into(),
            Self::GitMissing => t!("Для загрузки dev-сборок требуется Git for Windows.", "Git for Windows is required to download developer builds.", tw: "下載開發者建置需要安裝 Git for Windows。").into(),
            Self::GcmMissing => t!("Требуется Git Credential Manager (GCM).", "Git Credential Manager (GCM) is required.", tw: "需要 Git Credential Manager (GCM)。").into(),
            Self::AuthRequired => t!("Требуется вход в GitHub через GCM.", "GitHub sign-in through GCM is required.", tw: "需要透過 GCM 登入 GitHub。").into(),
            Self::AuthCancelled => t!("Вход в GitHub отменён.", "GitHub sign-in was canceled.", tw: "已取消登入 GitHub。").into(),
            Self::ElevatedContextBlocked => t!("Аутентификация GCM запрещена в процессе с правами администратора.", "GCM authentication cannot run inside an elevated process.", tw: "禁止在系統管理員權限的程序中執行 GCM 驗證。").into(),
            Self::SystemContextBlocked => t!("Аутентификация GCM запрещена от имени SYSTEM.", "GCM authentication cannot run as SYSTEM.", tw: "禁止以 SYSTEM 身分執行 GCM 驗證。").into(),
            Self::AuthContextUnknown(d) => tf!("Не удалось определить контекст безопасности Windows: {d}", "Could not verify Windows security context: {d}", tw: "無法驗證 Windows 安全性內容：{d}"),
            Self::Unauthorized => t!("GitHub отклонил токен (HTTP 401). Войдите снова через GCM.", "GitHub rejected the credential (HTTP 401). Sign in again via GCM.", tw: "GitHub 拒絕了驗證資訊 (HTTP 401)。請透過 GCM 重新登入。").into(),
            Self::Forbidden(d) if d.is_empty() => t!("Недостаточно прав для загрузки артефакта GitHub (HTTP 403).", "Insufficient permissions to download the GitHub artifact (HTTP 403).", tw: "沒有足夠權限下載 GitHub 產物 (HTTP 403)。").into(),
            Self::Forbidden(d) => tf!("Доступ запрещён (HTTP 403): {d}", "Access denied (HTTP 403): {d}", tw: "存取遭拒 (HTTP 403)：{d}"),
            Self::NotFound => t!("Сборка или артефакт не найдены на GitHub (HTTP 404).", "Build or artifact not found on GitHub (HTTP 404).", tw: "在 GitHub 上找不到建置或產物 (HTTP 404)。").into(),
            Self::Expired => t!("Срок хранения артефакта истёк.", "The build artifact has expired.", tw: "此建置產物已過期。").into(),
            Self::RateLimited(Some(reset)) => tf!("Превышен лимит запросов GitHub. Сброс: {reset}.", "GitHub rate limit reached. Resets at: {reset}.", tw: "已達 GitHub 請求頻率限制。重設時間：{reset}。"),
            Self::RateLimited(None) => t!("Превышен лимит запросов GitHub. Попробуйте позже.", "GitHub rate limit reached. Try again later.", tw: "已達 GitHub 請求頻率限制，請稍後再試。").into(),
            Self::Network(d) => tf!("Ошибка сети: {d}", "Network error: {d}", tw: "網路錯誤：{d}"),
            Self::InvalidResponse(d) => tf!("Неверный ответ GitHub API: {d}", "Invalid GitHub API response: {d}", tw: "無效的 GitHub API 回應：{d}"),
            Self::InvalidRedirect(d) => tf!("Небезопасное перенаправление: {d}", "Rejected redirect: {d}", tw: "已拒絕不安全的重新導向：{d}"),
            Self::NoEligibleBuild => t!("Подходящая успешная сборка main не найдена.", "No eligible successful main-branch build was found.", tw: "找不到符合條件的成功 main 分支建置。").into(),
            Self::SizeMismatch { expected, actual } => tf!("Размер архива не совпадает (ожидалось {expected}, получено {actual}).", "Archive size mismatch (expected {expected} bytes, got {actual}).", tw: "壓縮檔大小不符（預期 {expected} 位元組，實際 {actual}）。"),
            Self::DigestMismatch => t!("Хеш SHA-256 архива не совпадает с данными GitHub.", "Archive SHA-256 does not match GitHub's digest.", tw: "壓縮檔的 SHA-256 雜湊值與 GitHub 提供的摘要不符。").into(),
            Self::InvalidArchive(d) => tf!("Некорректный архив сборки: {d}", "Invalid build archive: {d}", tw: "無效的建置壓縮檔：{d}"),
            Self::Io(d) => tf!("Ошибка файла: {d}", "File error: {d}", tw: "檔案錯誤：{d}"),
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
