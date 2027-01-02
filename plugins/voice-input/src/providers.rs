use crate::catalog::{self, whisper_catalog as whisper, File};
use std::fs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider { Official, HuggingFace, Alhoster, AltHoster, GitHubMirror }

pub fn labels() -> [&'static str; 6] {
    [
        t!("Авто · официальные и резервные источники", "Auto · official and fallback sources", tw: "自動 · 官方及備用來源", zh: "自动 · 官方和备用来源"),
        t!("Официальные источники", "Official sources", tw: "官方來源", zh: "官方来源"),
        "Hugging Face",
        "Alhoster",
        "AltHoster",
        t!("GitHub · зеркало Whisper", "GitHub · Whisper mirror", tw: "GitHub · Whisper 鏡像", zh: "GitHub · Whisper 镜像"),
    ]
}

#[derive(Clone, Debug, Default)]
pub struct Config {
    pub index: usize,
    pub alhoster: String,
    pub alt_hoster: String,
}

impl Config {
    pub fn from_fields(index: usize, alhoster: &str, alt_hoster: &str) -> Result<Self, String> {
        if index >= labels().len() {
            return Err(t!("Неизвестный источник", "Unknown source", tw: "未知的來源", zh: "未知来源").into());
        }
        let normalize = |s: &str| s.trim().trim_end_matches('/').to_owned();
        let alhoster = normalize(alhoster);
        let alt_hoster = normalize(alt_hoster);
        for base in [&alhoster, &alt_hoster] {
            if !base.is_empty() { validate_base(base)?; }
        }
        if index == 3 && alhoster.is_empty() {
            return Err(t!("Для Alhoster укажите базовый HTTPS URL", "Enter a base HTTPS URL for Alhoster", tw: "請輸入 Alhoster 的 HTTPS 基底網址", zh: "请输入 Alhoster 的 HTTPS 基础网址").into());
        }
        if index == 4 && alt_hoster.is_empty() {
            return Err(t!("Для AltHoster укажите базовый HTTPS URL", "Enter a base HTTPS URL for AltHoster", tw: "請輸入 AltHoster 的 HTTPS 基底網址", zh: "请输入 AltHoster 的 HTTPS 基础网址").into());
        }
        Ok(Self { index, alhoster, alt_hoster })
    }

    pub fn load() -> Self {
        let data = catalog::root().ok().and_then(|p| fs::read_to_string(p.join("provider.txt")).ok());
        let Some(data) = data else { return Self::default() };
        let mut lines = data.lines();
        let index = lines.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        Self::from_fields(index, lines.next().unwrap_or(""), lines.next().unwrap_or("")).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let root = catalog::root()?;
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        fs::write(root.join("provider.txt"), format!("{}\n{}\n{}\n", self.index, self.alhoster, self.alt_hoster))
            .map_err(|e| e.to_string())
    }

    pub fn order(&self) -> Vec<Provider> {
        use Provider::*;
        let preferred = match self.index { 1 => Some(Official), 2 => Some(HuggingFace),
            3 => Some(Alhoster), 4 => Some(AltHoster), 5 => Some(GitHubMirror), _ => None };
        preferred.into_iter().chain([Official, HuggingFace, Alhoster, AltHoster, GitHubMirror])
            .filter(|p| match p { Alhoster => !self.alhoster.is_empty(), AltHoster => !self.alt_hoster.is_empty(), _ => true })
            .fold(Vec::new(), |mut list, p| { if !list.contains(&p) { list.push(p); } list })
    }

    pub fn url(&self, provider: Provider, file: File) -> Option<String> {
        use Provider::*;
        if whisper::is_runtime(file) {
            return match provider {
                Official => Some(whisper::RUNTIME_URL.to_owned()),
                Alhoster if !self.alhoster.is_empty() => Some(format!("{}/{}.zip", self.alhoster, file.name)),
                AltHoster if !self.alt_hoster.is_empty() => Some(format!("{}/{}.zip", self.alt_hoster, file.name)),
                _ => None,
            };
        }
        if whisper::is_weight(file) {
            let name = format!("{}.bin", file.name);
            return match provider {
                HuggingFace => Some(format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/{}/{name}", whisper::REVISION)),
                GitHubMirror => Some(format!("{}/{name}", whisper::MIRROR_URL)),
                Alhoster if !self.alhoster.is_empty() => Some(format!("{}/{name}", self.alhoster)),
                AltHoster if !self.alt_hoster.is_empty() => Some(format!("{}/{name}", self.alt_hoster)),
                _ => None,
            };
        }
        let archive = format!("{}.zip", file.name);
        match provider {
            Official if file.name == catalog::RUNTIME.name =>
                Some(format!("https://github.com/alphacep/vosk-api/releases/download/v0.3.45/{archive}")),
            Official => Some(format!("https://alphacephei.com/vosk/models/{archive}")),
            HuggingFace if file.name != catalog::RUNTIME.name => {
                let lang = catalog::MODELS.iter().find(|m| m.file.name == file.name)?.mirror;
                Some(format!("https://huggingface.co/rhasspy/vosk-models/resolve/e7ac2109d134b5f2404ba95389b2fb51916d4cab/{lang}/{archive}"))
            }
            HuggingFace => None,
            Alhoster if !self.alhoster.is_empty() => Some(format!("{}/{archive}", self.alhoster)),
            AltHoster if !self.alt_hoster.is_empty() => Some(format!("{}/{archive}", self.alt_hoster)),
            _ => None,
        }
    }
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Self::Official => t!("Официальные источники", "Official sources", tw: "官方來源", zh: "官方来源"),
            Self::HuggingFace => "Hugging Face",
            Self::Alhoster => "Alhoster",
            Self::AltHoster => "AltHoster",
            Self::GitHubMirror => "GitHub mirror",
        }
    }
}
fn validate_base(base: &str) -> Result<(), String> {
    let invalid = || t!("Укажите базовый HTTPS URL без логина, параметров и фрагмента", "Enter a base HTTPS URL without credentials, parameters or a fragment", tw: "請輸入不含認證資訊、參數或片段的 HTTPS 基底網址", zh: "请输入不含凭据、参数或片段的 HTTPS 基础网址").to_owned();
    let rest = base.strip_prefix("https://").ok_or_else(invalid)?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if host.is_empty()
        || host.split('.').any(|label| {
            label.is_empty()
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        || port.is_some_and(|p| p.parse::<u16>().map_or(true, |v| v == 0))
        || path.split('/').any(|s| s == "." || s == "..")
        || !path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~/".contains(&b))
    {
        return Err(invalid());
    }
    Ok(())
}



#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sources_are_pinned_and_mirrors_are_optional() {
        let config = Config::from_fields(4, "https://a.example", "https://b.example/root/").unwrap();
        assert_eq!(config.order()[0], Provider::AltHoster);
        assert!(config.url(Provider::AltHoster, catalog::RUNTIME).unwrap().ends_with("/vosk-win64-0.3.45.zip"));
        assert!(config.url(Provider::HuggingFace, catalog::RUNTIME).is_none());
        for model in catalog::MODELS.iter().filter(|m| m.engine == catalog::Engine::Vosk) {
            assert!(config.url(Provider::Official, model.file).unwrap().starts_with("https://alphacephei.com/"));
            assert!(config.url(Provider::HuggingFace, model.file).unwrap().contains("/resolve/e7ac210"));
        }
        for file in [whisper::TINY, whisper::BASE] {
            assert!(config.url(Provider::AltHoster, file).unwrap().ends_with(&format!("/{}.bin", file.name)));
            assert!(config.url(Provider::HuggingFace, file).unwrap().contains(whisper::REVISION));
            assert!(config.url(Provider::GitHubMirror, file).unwrap().starts_with(whisper::MIRROR_URL));
            assert!(config.url(Provider::Official, file).is_none());
        }
        assert_eq!(config.url(Provider::Official, whisper::RUNTIME).as_deref(), Some(whisper::RUNTIME_URL));
        assert!(config.url(Provider::AltHoster, whisper::RUNTIME).unwrap().ends_with("/whisper-win-x64-b5907.zip"));
    }
    #[test]
    fn rejects_unsafe_or_missing_base() {
        for base in ["", "http://example.org", "https://", "https://user@example.org", "https://example.org/a?x",
            "https://example.org/#x", "https://example.org/../a", "https://example.org/a b", "https://example.org:99999"] {
            assert!(Config::from_fields(4, "", base).is_err(), "{base}");
            assert!(Config::from_fields(3, base, "").is_err(), "{base}");
        }
        assert!(Config::from_fields(6, "", "").is_err());
    }
}
