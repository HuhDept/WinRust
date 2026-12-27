use crate::catalog::{self, File};
use std::fs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Github,
    Jsdelivr,
    HuggingFace,
    Alhoster,
    HfMirror,
    AltHoster,
}

pub fn labels() -> [&'static str; 7] {
    [
    t!("Авто · GitHub → Hugging Face → HF Mirror → резервные", "Auto · GitHub → Hugging Face → HF Mirror → fallback", tw: "自動 · GitHub → Hugging Face → HF Mirror → 備用來源"),
    "GitHub Raw",
    "jsDelivr",
    "Hugging Face",
    "Alhoster",
    t!("HF Mirror · стороннее зеркало", "HF Mirror · third-party mirror", tw: "HF Mirror · 第三方鏡像站"),
    "AltHoster",
]
}
const ALL: [Provider; 6] = [
    Provider::Github,
    Provider::HuggingFace,
    Provider::HfMirror,
    Provider::Jsdelivr,
    Provider::Alhoster,
    Provider::AltHoster,
];
const GIT_REV: &str = "39021c5372df3d311c9968583c60331e03ab097b";

#[derive(Clone, Debug, Default)]
pub struct Config {
    pub index: usize,
    pub alhoster: String,
    pub alt_hoster: String,
}

impl Config {
    pub fn from_fields(index: usize, alhoster: &str, alt_hoster: &str) -> Result<Self, String> {
        if index >= labels().len() {
            return Err(t!("Неизвестный источник", "Unknown source", tw: "未知的來源").into());
        }
        let normalize = |s: &str| s.trim().trim_end_matches('/').to_owned();
        let alhoster = normalize(alhoster);
        let alt_hoster = normalize(alt_hoster);
        for base in [&alhoster, &alt_hoster] {
            if !base.is_empty() {
                validate_base(base)?;
            }
        }
        if index == 4 && alhoster.is_empty() {
            return Err(t!("Для Alhoster укажите базовый HTTPS URL", "Enter a base HTTPS URL for Alhoster", tw: "請輸入 Alhoster 的 HTTPS 基底網址").into());
        }
        if index == 6 && alt_hoster.is_empty() {
            return Err(t!("Для AltHoster укажите базовый HTTPS URL", "Enter a base HTTPS URL for AltHoster", tw: "請輸入 AltHoster 的 HTTPS 基底網址").into());
        }
        Ok(Self {
            index,
            alhoster,
            alt_hoster,
        })
    }

    pub fn load() -> Self {
        let data = catalog::root()
            .ok()
            .and_then(|p| fs::read_to_string(p.join("provider.txt")).ok());
        let Some(data) = data else {
            return Self::default();
        };
        let mut lines = data.lines();
        let index = lines.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        Self::from_fields(
            index,
            lines.next().unwrap_or(""),
            lines.next().unwrap_or(""),
        )
        .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let root = catalog::root()?;
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let tmp = root.join("provider.tmp");
        fs::write(
            &tmp,
            format!("{}\n{}\n{}\n", self.index, self.alhoster, self.alt_hoster),
        )
        .map_err(|e| e.to_string())?;
        fs::rename(tmp, root.join("provider.txt")).map_err(|e| e.to_string())
    }

    pub fn order(&self) -> Vec<Provider> {
        let preferred = match self.index {
            1 => Some(Provider::Github),
            2 => Some(Provider::Jsdelivr),
            3 => Some(Provider::HuggingFace),
            4 => Some(Provider::Alhoster),
            5 => Some(Provider::HfMirror),
            6 => Some(Provider::AltHoster),
            _ => None,
        };
        preferred
            .into_iter()
            .chain(ALL)
            .filter(|p| match p {
                Provider::Alhoster => !self.alhoster.is_empty(),
                Provider::AltHoster => !self.alt_hoster.is_empty(),
                _ => true,
            })
            .fold(Vec::new(), |mut list, p| {
                if !list.contains(&p) {
                    list.push(p);
                }
                list
            })
    }

    pub fn url(&self, provider: Provider, file: File) -> String {
        match provider {
            Provider::Github => format!(
                "https://raw.githubusercontent.com/dkaraush/tinyasr/{GIT_REV}/{}",
                file.name
            ),
            Provider::Jsdelivr => format!(
                "https://cdn.jsdelivr.net/gh/dkaraush/tinyasr@{GIT_REV}/{}",
                file.name
            ),
            Provider::HuggingFace => format!(
                "https://huggingface.co/TelegramMessenger/TinyASR/resolve/{}/{}",
                catalog::REVISION,
                file.name
            ),
            Provider::HfMirror => format!(
                "https://hf-mirror.com/TelegramMessenger/TinyASR/resolve/{}/{}",
                catalog::REVISION,
                file.name
            ),
            Provider::Alhoster => format!("{}/{}", self.alhoster, file.name),
            Provider::AltHoster => format!("{}/{}", self.alt_hoster, file.name),
        }
    }
}

impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Self::Github => "GitHub Raw",
            Self::Jsdelivr => "jsDelivr",
            Self::HuggingFace => "Hugging Face",
            Self::Alhoster => "Alhoster",
            Self::HfMirror => "HF Mirror",
            Self::AltHoster => "AltHoster",
        }
    }
}

fn validate_base(base: &str) -> Result<(), String> {
    let invalid = || t!("Укажите базовый HTTPS URL без логина, параметров и фрагмента", "Enter a base HTTPS URL without credentials, parameters or a fragment", tw: "請輸入不含認證資訊、參數或片段的 HTTPS 基底網址").to_owned();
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
    fn default_and_preferred_order() {
        assert_eq!(
            Config::default().order(),
            vec![
                Provider::Github,
                Provider::HuggingFace,
                Provider::HfMirror,
                Provider::Jsdelivr
            ]
        );
        let config = Config::from_fields(
            6,
            "https://mirror.example/one/",
            "https://mirror.example/two/",
        )
        .unwrap();
        assert_eq!(config.order()[0], Provider::AltHoster);
        assert!(config.order().contains(&Provider::Alhoster));
        assert_eq!(
            config.url(Provider::AltHoster, catalog::VAD),
            "https://mirror.example/two/models/silero_vad.onnx.gz"
        );
        assert_eq!(
            config.url(Provider::Alhoster, catalog::VAD),
            "https://mirror.example/one/models/silero_vad.onnx.gz"
        );
        assert_eq!(
            Config::from_fields(2, "", "").unwrap().order()[0],
            Provider::Jsdelivr
        );
    }
    #[test]
    fn rejects_unsafe_or_missing_base() {
        for base in [
            "",
            "http://example.org",
            "https://",
            "https://user@example.org",
            "https://example.org/a?x",
            "https://example.org/#x",
            "https://example.org/../a",
            "https://example.org/a b",
            "https://example.org:99999",
        ] {
            assert!(Config::from_fields(6, "", base).is_err(), "{base}");
            assert!(Config::from_fields(4, base, "").is_err(), "{base}");
        }
        assert!(Config::from_fields(7, "", "").is_err());
        assert!(Config::from_fields(6, "", "https://example.org:8443/models-root").is_ok());
    }
}
