//! Presence-only workaround for MSI Center's startup wait for a process named explorer.exe.
use std::{
    fs::{File, OpenOptions},
    hash::{Hash, Hasher},
    io::{self, Read, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

const IMAGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/explorer-compat.exe"));
// A non-shell command line keeps rs-shell's shell-Explorer cleanup from selecting this process.
const MARKER: &str = "--winrust-explorer-compat";

pub(crate) struct Companion {
    child: Child,
    _image: File, // deny writes/replacement of the verified image throughout the child's lifetime
}

impl Drop for Companion {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        // A manually suspended child must not hang desktop shutdown.
        let ended = unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(self.child.as_raw_handle() as _, 1000) };
        if ended != windows_sys::Win32::Foundation::WAIT_OBJECT_0 { let _ = self.child.kill(); }
        let _ = self.child.wait();
    }
}

fn cache_dir(base: &Path) -> PathBuf {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    IMAGE.hash(&mut hash);
    base.join("WinRust").join("explorer-compat").join(format!("{:016x}", hash.finish()))
}

fn image_at(dir: &Path, name: &str) -> io::Result<(File, PathBuf)> {
    winrust_common::user_fs::run(|| {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).share_mode(1).open(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(IMAGE).and_then(|_| file.flush()) {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err(error);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        // Keep the read-only handle open across CreateProcess: an existing/tampered image is never executed.
        let mut held = OpenOptions::new().read(true).share_mode(1).open(&path)?;
        if held.metadata()?.len() != IMAGE.len() as u64 { return Err(io::Error::other("Explorer compatibility image has changed")); }
        let mut bytes = Vec::with_capacity(IMAGE.len());
        held.read_to_end(&mut bytes)?;
        if bytes != IMAGE { return Err(io::Error::other("Explorer compatibility image has changed")); }
        Ok((held, path))
    })
}

fn spawn_at(dir: &Path, name: &str) -> io::Result<Companion> {
    let (image, path) = image_at(dir, name)?;
    let child = Command::new(path).arg(MARKER)
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null())
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()?;
    Ok(Companion { child, _image: image })
}

fn start_with(desktop: bool, start: impl FnOnce() -> io::Result<Companion>) -> io::Result<Option<Companion>> {
    if desktop { start().map(Some) } else { Ok(None) }
}

pub(crate) fn start_for_desktop(desktop: bool) -> Option<Companion> {
    let result = start_with(desktop, || {
        let base = std::env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other("LOCALAPPDATA is unavailable"))?;
        spawn_at(&cache_dir(Path::new(&base)), "explorer.exe")
    });
    match result {
        Ok(child) => child,
        Err(error) => {
            // Failure is diagnostic only: the desktop must still start.
            if let Some(base) = std::env::var_os("LOCALAPPDATA") {
                let path = PathBuf::from(base).join("WinRust");
                let _ = winrust_common::user_fs::create_dir_all(&path);
                if let Ok(mut log) = winrust_common::user_fs::append(path.join("explorer-compat.log")) {
                    let _ = writeln!(log, "could not start the Explorer compatibility helper: {error}");
                }
            }
            None
        }
    }
}

#[cfg(test)]
mod tests;
