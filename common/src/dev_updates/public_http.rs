//! Strictly anonymous HTTPS downloads for signed rolling `dev` pre-release assets.
//! Never attaches credentials or Authorization headers on any hop.
use super::DevError;
use super::winhttp::{
    DownloadStep, ParsedUrl, classify_download_response, is_redirect_status, open_request, parse_https_url,
    query_status_and_headers, read_body_to_writer,
};
use super::MAX_REDIRECTS;
use std::io::Write;

const DEV_HOST: &str = "github.com";
const DEV_PREFIX: &str = "/HuhDept/WinRust/releases/download/dev/";

/// Validates that an initial anonymous download URL strictly targets the `dev` pre-release on `HuhDept/WinRust`.
pub fn is_allowed_dev_release_url(url: &str) -> bool {
    let Ok(p) = parse_https_url(url) else { return false };
    p.host == DEV_HOST
        && p.port == 443
        && p.path_and_query.starts_with(DEV_PREFIX)
        && !p.path_and_query.contains("..")
        && !p.path_and_query.contains('\\')
}

/// Downloads a public asset under `releases/download/dev/` with zero credentials, following only allowlisted redirects.
pub fn download_public_dev_asset(url: &str, max_bytes: u64, dst: &mut dyn Write) -> Result<u64, DevError> {
    if !is_allowed_dev_release_url(url) {
        return Err(DevError::InvalidRedirect("unexpected dev release endpoint".into()));
    }
    let mut current = parse_https_url(url)?;
    for hop in 0..=MAX_REDIRECTS {
        let (_s, _c, req) = unsafe { open_request(&current, &[], None)? };
        let (status, headers) = unsafe { query_status_and_headers(req.0)? };
        let err_hint = if !(200..300).contains(&status) && !is_redirect_status(status) {
            let mut err_body = Vec::new();
            let _ = unsafe { read_body_to_writer(req.0, 4096, &mut err_body) };
            String::from_utf8_lossy(&err_body).into_owned()
        } else {
            String::new()
        };
        match classify_download_response(hop, status, &headers, &err_hint) {
            DownloadStep::Redirect(next) => current = next,
            DownloadStep::Done => return unsafe { read_body_to_writer(req.0, max_bytes, dst) },
            DownloadStep::Error(e) => return Err(e),
        }
    }
    Err(DevError::InvalidRedirect("too many redirects".into()))
}

pub fn get_public_dev_bytes(url: &str, max_bytes: u64) -> Result<Vec<u8>, DevError> {
    let mut buf = Vec::new();
    download_public_dev_asset(url, max_bytes, &mut buf)?;
    Ok(buf)
}

/// A file from any `https://` address the user gave, without credentials. A redirect may lead to another host, but not out of https.
pub fn get_https(url: &str, max_bytes: u64) -> Result<Vec<u8>, DevError> {
    let mut current = parse_https_url(url)?;
    for _ in 0..=MAX_REDIRECTS {
        let (_s, _c, req) = unsafe { open_request(&current, &[], None)? };
        let (status, headers) = unsafe { query_status_and_headers(req.0)? };
        if is_redirect_status(status) {
            current = redirect_target(&current, &headers)?;
            continue;
        }
        if status != 200 { return Err(DevError::Network(format!("HTTP {status}"))); }
        let mut body = Vec::new();
        unsafe { read_body_to_writer(req.0, max_bytes, &mut body)? };
        return Ok(body);
    }
    Err(DevError::InvalidRedirect("too many redirects".into()))
}

/// `Location` may leave the host out.
fn redirect_target(from: &ParsedUrl, headers: &[(String, String)]) -> Result<ParsedUrl, DevError> {
    let to = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("location")).map(|(_, v)| v.as_str()).unwrap_or_default();
    if to.starts_with('/') && !to.starts_with("//") {
        parse_https_url(&format!("https://{}:{}{to}", from.host, from.port))
    } else {
        parse_https_url(to)
    }
}

#[cfg(test)]
mod tests {
    use super::{is_allowed_dev_release_url, parse_https_url, redirect_target};

    #[test]
    fn a_redirect_stays_on_https() {
        let from = parse_https_url("https://a.example/x.ics").unwrap();
        let to = |v: &str| redirect_target(&from, &[("location".into(), v.into())]).ok().map(|u| (u.host, u.path_and_query));
        assert_eq!(to("/y.ics"), Some(("a.example".into(), "/y.ics".into())));
        assert_eq!(to("https://b.example/z"), Some(("b.example".into(), "/z".into())));
        assert!(to("http://a.example/x.ics").is_none() && to("//b.example/z").is_none() && redirect_target(&from, &[]).is_err());
    }

    #[test]
    fn public_dev_url_allowlist_pins_repo_and_dev_tag() {
        assert!(is_allowed_dev_release_url("https://github.com/HuhDept/WinRust/releases/download/dev/dev-manifest-x64.txt"));
        assert!(is_allowed_dev_release_url("https://github.com/HuhDept/WinRust/releases/download/dev/WinRust-x64.exe"));
        assert!(!is_allowed_dev_release_url("https://github.com/HuhDept/WinRust/releases/latest/download/manifest.txt"));
        assert!(!is_allowed_dev_release_url("https://github.com/evil/WinRust/releases/download/dev/WinRust-x64.exe"));
        assert!(!is_allowed_dev_release_url("https://github.com/HuhDept/WinRust/releases/download/dev/../v0.9.0/WinRust.exe"));
        assert!(!is_allowed_dev_release_url("http://github.com/HuhDept/WinRust/releases/download/dev/WinRust-x64.exe"));
    }
}
