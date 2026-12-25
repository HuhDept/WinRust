//! rust-explorer: a drive that BitLocker keeps locked. Windows' own window asks for its password, as in Explorer (#2456).

use crate::*;

/// `dir` could not be read. If its drive is locked, asks to unlock it, and then goes there unless the user went elsewhere.
/// On a thread: a drive that is offline takes long to answer, and the window stays open until the password is given.
pub(super) fn ask(h: HWND, dir: PathBuf, request: u32) {
    let Some(sys) = menus::system32().filter(|_| dir.is_absolute()) else { return };
    let hw = h as isize;
    std::thread::spawn(move || {
        if !locked(&fs::read_dir(&dir).map(drop)) { return; }
        let drive: PathBuf = dir.components().take(2).collect(); // `V:\`
        let asked = std::process::Command::new(sys.join("bdeunlock.exe")).arg(drive).status(); // ends when its window closes
        if asked.is_err() || !dir.is_dir() { return; }
        let _ = wm::NET.post(hw, (request, dir, Ok(())));
        unsafe { PostMessageW(hw as HWND, 0x0219, 0x0007, 0) }; // WM_DEVICECHANGE: the drive has a name, a size and another icon now
    });
}

fn locked(read: &std::io::Result<()>) -> bool {
    const FVE_E_LOCKED_VOLUME: i32 = 0x8031_0000u32 as i32;
    read.as_ref().is_err_and(|e| e.raw_os_error() == Some(FVE_E_LOCKED_VOLUME))
}

#[cfg(test)]
#[test]
fn only_a_locked_drive_asks_for_its_password() {
    let e = |code: u32| locked(&Err(std::io::Error::from_raw_os_error(code as i32)));
    assert!(e(0x8031_0000));
    assert!(!e(5) && !e(3) && !locked(&Ok(()))); // access denied, no such folder
}
