//! Per-user provider selection published by the Rhai mod runtime.
use std::{fs, io::{self, Read}, path::PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Everything,
}

impl Provider {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "everything" => Some(Self::Everything),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self { Self::Everything => "everything" }
    }
}

fn path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join(r"WinRust\folder-size-provider.txt"))
}

pub fn selected() -> Option<Provider> {
    let mut value = String::new();
    fs::File::open(path()?).ok()?.take(32).read_to_string(&mut value).ok()?;
    Provider::parse(&value)
}

pub fn publish(provider: Option<Provider>) -> io::Result<()> {
    let Some(path) = path() else { return Ok(()) };
    let Some(provider) = provider else {
        return match fs::remove_file(path) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
    };
    if selected() == Some(provider) { return Ok(()); }
    fs::create_dir_all(path.parent().unwrap())?;
    let staging = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = fs::write(&staging, provider.name()).and_then(|()| fs::rename(&staging, &path));
    if result.is_err() { let _ = fs::remove_file(staging); }
    result
}
