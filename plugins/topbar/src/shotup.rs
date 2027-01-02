//! topbar: the litterbox.catbox.moe upload (host-tested): expiry choices, curl.exe arguments, the answer's link.

/// How long the host keeps the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Expiry {
    H1,
    H12,
    H24,
    H72,
}

impl Expiry {
    pub(crate) const ALL: [Expiry; 4] = [Expiry::H1, Expiry::H12, Expiry::H24, Expiry::H72];

    pub(crate) fn param(self) -> &'static str {
        match self {
            Expiry::H1 => "1h",
            Expiry::H12 => "12h",
            Expiry::H24 => "24h",
            Expiry::H72 => "72h",
        }
    }

    /// Decodes the persisted `topbar-shot-autoupload.txt` option value (`1..=4`); `0` and unknown values return `None`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn from_opt(v: u32) -> Option<Self> {
        match v {
            1 => Some(Expiry::H1),
            2 => Some(Expiry::H12),
            3 => Some(Expiry::H24),
            4 => Some(Expiry::H72),
            _ => None,
        }
    }

    /// Encodes the expiry for `topbar-shot-autoupload.txt` (`1..=4`; `0` is Off).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn to_opt(self) -> u32 {
        match self {
            Expiry::H1 => 1,
            Expiry::H12 => 2,
            Expiry::H24 => 3,
            Expiry::H72 => 4,
        }
    }
}

const ENDPOINT: &str = "https://litterbox.catbox.moe/resources/internals/api.php";

/// A file name that curl's form parser and the host both take as plain text.
pub(crate) fn safe_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || "._- ".contains(c) { c } else { '_' }).collect();
    // all plain ASCII now; the extension stays when the name is too long
    let ext = s.rfind('.').map_or("", |i| &s[i..]);
    let ext = if ext.len() <= 8 { ext } else { "" };
    let s = if s.len() > 80 { format!("{}{ext}", &s[..80 - ext.len()]) } else { s };
    if s.trim().is_empty() { "screenshot.png".to_string() } else { s }
}

/// The arguments of curl.exe; the picture goes to its standard input.
pub(crate) fn curl_args(expiry: Expiry, name: &str, mime: &str) -> Vec<String> {
    let safe = safe_name(name);
    // -q first: no .curlrc from the user's profile; --globoff: nothing in the names is a range
    vec![
        "-q".to_string(),
        "-sS".to_string(),
        "--fail-with-body".to_string(),
        "--max-time".to_string(),
        "180".to_string(),
        "--proto".to_string(),
        "=http,https".to_string(),
        "--globoff".to_string(),
        "-H".to_string(),
        "Expect:".to_string(),
        "--form-string".to_string(),
        "reqtype=fileupload".to_string(),
        "--form-string".to_string(),
        format!("time={}", expiry.param()),
        "--form-string".to_string(),
        "fileNameLength=16".to_string(),
        "-F".to_string(),
        format!("fileToUpload=@-;filename=\"{safe}\";type={mime}"),
        "--url".to_string(),
        ENDPOINT.to_string(),
    ]
}

/// The plain-text answer of the host: the picture's address.
pub(crate) fn parse_response(body: &str) -> Result<String, String> {
    let link = body.trim();
    if link.starts_with("https://") && !link.contains(char::is_whitespace) {
        Ok(link.to_string())
    } else {
        Err(link.chars().take(200).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expiries() {
        let params: Vec<&str> = Expiry::ALL.iter().map(|e| e.param()).collect();
        assert_eq!(params, ["1h", "12h", "24h", "72h"]);
    }

    #[test]
    fn opt_encoding() {
        assert_eq!(Expiry::from_opt(0), None);
        assert_eq!(Expiry::from_opt(5), None);
        assert_eq!(Expiry::from_opt(u32::MAX), None);
        for (idx, e) in Expiry::ALL.into_iter().enumerate() {
            let opt = (idx + 1) as u32;
            assert_eq!(e.to_opt(), opt);
            assert_eq!(Expiry::from_opt(opt), Some(e));
        }
    }

    #[test]
    fn args() {
        let a = curl_args(Expiry::H72, "Shot \"1\";x.png", "image/png");
        assert_eq!(a.first().map(String::as_str), Some("-q"));
        assert!(a.windows(2).any(|w| w[0] == "--form-string" && w[1] == "reqtype=fileupload"));
        assert!(a.windows(2).any(|w| w[0] == "--form-string" && w[1] == "time=72h"));
        assert!(a.windows(2).any(|w| w[0] == "--form-string" && w[1] == "fileNameLength=16"));
        assert!(a.windows(2).any(|w| w[0] == "-H" && w[1] == "Expect:"));
        assert!(a.contains(&"fileToUpload=@-;filename=\"Shot _1__x.png\";type=image/png".to_string()));
        assert_eq!(a.last().map(String::as_str), Some(ENDPOINT));
        assert_eq!(safe_name("  "), "screenshot.png");
        assert_eq!(safe_name(&format!("{}.png", "é".repeat(90))), format!("{}.png", "_".repeat(76)));
        assert_eq!(safe_name(&"a".repeat(90)), "a".repeat(80));
    }

    #[test]
    fn answers() {
        assert_eq!(parse_response("  https://litter.catbox.moe/abc.png\r\n"), Ok("https://litter.catbox.moe/abc.png".into()));
        assert!(parse_response("<html>error</html>").is_err());
        assert!(parse_response("https://x.test/a b").is_err());
    }
}
