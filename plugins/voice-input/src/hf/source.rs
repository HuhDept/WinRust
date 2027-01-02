use super::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{process::{Command, Stdio}, sync::atomic::{AtomicBool, Ordering}, time::Duration};

const MAX_METADATA: u64 = 2 * 1024 * 1024;
pub const MAX_ARCHIVE: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Artifact {
    #[serde(default)]
    pub engine: super::engine::Engine,
    pub repo: String,
    pub revision: String,
    pub file: String,
    pub bytes: u64,
    pub sha256: String,
    pub license: String,
}

pub fn hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

pub fn safe_path(path: &str) -> bool {
    !path.is_empty() && path.len() <= 240 && path.split('/').all(|part| {
        let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && matches!(stem.as_bytes()[3], b'1'..=b'9'));
        !part.is_empty() && part != "." && part != ".." && !part.ends_with('.')
            && !reserved && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    })
}

fn repo_id(s: &str) -> bool {
    let parts: Vec<_> = s.split('/').collect();
    parts.len() == 2 && parts.iter().all(|p| p.len() <= 96 && safe_path(p) && !p.contains(".."))
}

pub fn parse_input(input: &str) -> Result<(String, Option<String>)> {
    let s = input.trim().trim_end_matches('/');
    let s = s.strip_prefix("https://huggingface.co/").unwrap_or(s);
    if let Some((repo, file)) = s.split_once("/blob/main/").or_else(|| s.split_once("/resolve/main/")) {
        if repo_id(repo) && safe_path(file) && archive_name(file) {
            return Ok((repo.to_owned(), Some(file.to_owned())));
        }
    } else if repo_id(s) {
        return Ok((s.to_owned(), None));
    }
    Err(Error::Input)
}

pub fn archive_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".zip") || name.ends_with(".tar.gz") || name.ends_with(".tgz")
}

fn curl() -> Command {
    let mut cmd = Command::new(winrust_common::launch::system_program("curl.exe"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.args(["-q", "--fail", "--location", "--silent", "--show-error", "--proto", "=https",
        "--proto-redir", "=https", "--max-redirs", "5", "--connect-timeout", "10"]);
    cmd
}

pub fn inspect(input: &str, cancel: &AtomicBool) -> Result<Artifact> {
    use std::io::Read;
    let (repo, requested) = parse_input(input)?;
    if cancel.load(Ordering::Relaxed) { return Err(Error::Cancelled); }
    let mut child = curl().args(["--max-time", "30", "--max-filesize", &MAX_METADATA.to_string()])
        .arg(format!("https://huggingface.co/api/models/{repo}?blobs=true"))
        .stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| Error::Network)?;
    let stdout = child.stdout.take().ok_or(Error::Network)?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.take(MAX_METADATA + 1).read_to_end(&mut bytes).map(|_| bytes)
    });
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Err(Error::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err(Error::Network);
            }
        }
    };
    let bytes = reader.join().map_err(|_| Error::Network)?.map_err(|_| Error::Network)?;
    if !status.success() || bytes.len() as u64 > MAX_METADATA { return Err(Error::Network); }
    parse_metadata(&repo, requested.as_deref(), &bytes)
}

fn parse_metadata(repo: &str, requested: Option<&str>, data: &[u8]) -> Result<Artifact> {
    let v: serde_json::Value = serde_json::from_slice(data).map_err(|_| Error::Metadata)?;
    if v["id"].as_str() != Some(repo) || v["private"].as_bool() != Some(false)
        || v["gated"].as_bool() != Some(false) || v["disabled"].as_bool() == Some(true) {
        return Err(Error::Access);
    }
    let revision = v["sha"].as_str().filter(|s| hex(s, 40)).ok_or(Error::Metadata)?;
    let license = v["cardData"]["license"].as_str().ok_or(Error::License)?.to_ascii_lowercase();
    if !matches!(license.as_str(), "apache-2.0" | "mit" | "bsd-2-clause" | "bsd-3-clause") {
        return Err(Error::License);
    }
    if v["tags"].as_array().is_some_and(|tags| tags.iter().filter_map(|t| t.as_str())
        .filter_map(|t| t.strip_prefix("license:")).any(|l| !l.eq_ignore_ascii_case(&license))) {
        return Err(Error::License);
    }
    let siblings = v["siblings"].as_array().ok_or(Error::Metadata)?;
    let mut matches = siblings.iter().filter(|f| f["rfilename"].as_str().is_some_and(|name|
        safe_path(name) && archive_name(name)
            && requested.is_none_or(|r| r == name)));
    let file = matches.next().ok_or(Error::Format)?;
    if matches.next().is_some() { return Err(Error::Format); }
    let name = file["rfilename"].as_str().ok_or(Error::Metadata)?;
    let sha = file["lfs"]["sha256"].as_str().filter(|s| hex(s, 64)).ok_or(Error::Integrity)?;
    let bytes = file["lfs"]["size"].as_u64().filter(|n| *n > 0 && *n <= MAX_ARCHIVE).ok_or(Error::Integrity)?;
    if file["size"].as_u64() != Some(bytes) { return Err(Error::Integrity); }
    Ok(Artifact { engine: super::engine::Engine::Vosk, repo: repo.into(), revision: revision.into(), file: name.into(),
        bytes, sha256: sha.into(), license })
}

impl Artifact {
    pub fn valid(&self) -> bool {
        repo_id(&self.repo) && hex(&self.revision, 40) && safe_path(&self.file)
            && self.engine.adapter().accepts_archive(&self.file) && hex(&self.sha256, 64)
            && self.bytes > 0 && self.bytes <= MAX_ARCHIVE
            && matches!(self.license.as_str(), "apache-2.0" | "mit" | "bsd-2-clause" | "bsd-3-clause")
    }

    pub fn download(&self, dest: &std::path::Path, cancel: &AtomicBool, mut progress: impl FnMut(u64, u64)) -> Result<()> {
        if !self.valid() { return Err(Error::Metadata); }
        let url = format!("https://huggingface.co/{}/resolve/{}/{}", self.repo, self.revision, self.file);
        let mut child = curl().args(["--max-time", "3600", "--speed-limit", "1024", "--speed-time", "30",
            "--max-filesize", &self.bytes.to_string(), "--output"]).arg(dest).arg(url)
            .stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|_| Error::Network)?;
        let mut last_update = std::time::Instant::now();
        let mut last_bytes = 0;
        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Cancelled);
            }
            if let Some(status) = child.try_wait()? {
                return if status.success() { Ok(()) } else { Err(Error::Network) };
            }
            if last_update.elapsed() >= Duration::from_millis(500) {
                let bytes = std::fs::metadata(dest).map_or(0, |m| m.len());
                if bytes != last_bytes { progress(bytes, self.bytes); last_bytes = bytes; }
                last_update = std::time::Instant::now();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancelled_inspection_does_not_start_a_request() {
        assert!(matches!(inspect("owner/model", &AtomicBool::new(true)), Err(Error::Cancelled)));
    }

    #[test]
    fn inputs_and_paths() {
        assert!(parse_input("https://huggingface.co/owner/model").is_ok());
        assert_eq!(parse_input("owner/model/blob/main/en/model.zip").unwrap().1.as_deref(), Some("en/model.zip"));
        for s in ["http://huggingface.co/a/b", "a/../b", "a/b?token=x", "a/b/blob/main/../x.zip"] {
            assert!(parse_input(s).is_err(), "{s}");
        }
        for s in ["../x", "/x", "a\\b", "a:b", "a/CON.txt", "a./b", "a//b"] {
            assert!(!safe_path(s), "{s}");
        }
    }
    #[test]
    fn metadata_requires_public_permissive_pinned_zip() {
        let mut v = serde_json::json!({"id":"a/b","sha":"a".repeat(40),"private":false,
            "gated":false,"cardData":{"license":"apache-2.0"},"tags":["license:apache-2.0"],
            "siblings":[{"rfilename":"model.zip","size":10,"lfs":{"sha256":"b".repeat(64),"size":10}}]});
        let check = |v: &serde_json::Value| parse_metadata("a/b", None, &serde_json::to_vec(v).unwrap());
        assert!(check(&v).is_ok());
        v["gated"] = serde_json::json!("auto");
        assert!(matches!(check(&v), Err(Error::Access)));
        v["gated"] = serde_json::json!(false);
        v["cardData"]["license"] = serde_json::json!("gpl-3.0");
        assert!(matches!(check(&v), Err(Error::License)));
        v["cardData"]["license"] = serde_json::json!("mit");
        assert!(matches!(check(&v), Err(Error::License)));
    }
}
