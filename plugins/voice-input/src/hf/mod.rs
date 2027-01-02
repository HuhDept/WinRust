mod archive;
mod engine;
mod source;
mod store;
#[cfg(windows)]
mod ui;

pub use source::{inspect, Artifact};
pub use store::{active, activate, install, model_path, Manifest};
#[cfg(windows)]
pub use ui::{busy, dialog_message, show};

#[derive(Debug)]
pub enum Error {
    Input,
    Network,
    Metadata,
    Access,
    License,
    Format,
    Integrity,
    Cancelled,
    Io(String),
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self { Self::Io(e.to_string()) }
}

pub type Result<T> = std::result::Result<T, Error>;
