use super::{source::archive_name, Result};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::atomic::AtomicBool};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Engine {
    #[default]
    Vosk,
}

// Archive support is provisional until the extracted model passes validation.
pub trait Adapter: Sync {
    fn name(&self) -> &'static str;
    fn accepts_archive(&self, file: &str) -> bool;
    fn validate(&self, path: &Path, cancel: &AtomicBool) -> Result<()>;
    #[cfg(windows)]
    fn transcribe(&self, path: &Path, samples: &[u8]) -> std::result::Result<String, String>;
}

struct Vosk;
static VOSK: Vosk = Vosk;

impl Engine {
    pub fn adapter(self) -> &'static dyn Adapter {
        match self { Self::Vosk => &VOSK }
    }
}

impl Adapter for Vosk {
    fn name(&self) -> &'static str { "Vosk" }
    fn accepts_archive(&self, file: &str) -> bool { archive_name(file) }
    fn validate(&self, path: &Path, cancel: &AtomicBool) -> Result<()> {
        #[cfg(windows)]
        { crate::vosk::validate_isolated(path, cancel) }
        #[cfg(not(windows))]
        { let _ = (path, cancel); Err(super::Error::Format) }
    }
    #[cfg(windows)]
    fn transcribe(&self, path: &Path, samples: &[u8]) -> std::result::Result<String, String> {
        crate::vosk::transcribe_model(path, samples)
    }
}
