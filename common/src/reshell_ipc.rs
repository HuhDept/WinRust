//! Thin client for the ReShell IPC broker (`\\.\pipe\winrust-reshell-v1`): the binary framing,
//! the `ShellEvent` wire format and a subscribe-and-loop helper for plugin processes. The server
//! side (named-pipe instances, subscriber registry, fan-out) lives in ReShell; this module only
//! speaks the protocol, so topbar and rust-search can subscribe without depending on ReShell.

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_NONE, OPEN_EXISTING, ReadFile, WriteFile,
};

pub const PIPE_PATH: &str = "\\\\.\\pipe\\winrust-reshell-v1";
pub const TOPIC_GLOBAL: u32 = 1; // BroadcastState: language / theme / widget reloads
pub const TOPIC_SHELL: u32 = 2; // ShellEvent fan-out to the UI consumers
pub const TOPIC_SEARCH: u32 = 4; // reserved for the search daemon

pub const K_SUBSCRIBE: u8 = 1;
pub const K_SHELL_EVENT: u8 = 2;
pub const K_PING: u8 = 3;
pub const K_PONG: u8 = 4;
pub const K_BROADCAST_STATE: u8 = 5;

const MAX_FRAME: usize = 64 * 1024;
const GENERIC_READ_WRITE: u32 = 0x4000_0000 | 0x8000_0000; // GENERIC_READ | GENERIC_WRITE

/// What the ReShell keyboard FSM produced. One byte on the wire plus an inline u32 payload.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShellEvent {
    ToggleStart,          // Win tapped alone: the bar opens its Start flyout
    OpenFiles,            // Win+E
    OpenRun,              // Win+R
    OpenSearch,           // Win+S
    Screenshot,           // Win+Shift+S
    OpenSettings,         // Win+I
    ShowDesktop,          // Win+D
    DesktopSwitch(usize), // Win+Ctrl+1..3 / Win+`: `usize::MAX` = previous desktop
    AppDock(u8),          // Win+1..9: the n-th app button of the bar
    WinX,                 // power-user menu
    WinV,                 // clipboard history (no explorer)
    NextLayout(bool),     // Win+Space with no explorer (true = backwards)
    WindowMenu,           // Alt+Space
}

impl ShellEvent {
    /// Wire bytes: tag + inline payload (desktop index / dock index / direction).
    pub fn to_bytes(self) -> [u8; 5] {
        let mut v = [0u8; 5];
        v[0] = match self {
            ShellEvent::ToggleStart => 0,
            ShellEvent::OpenFiles => 1,
            ShellEvent::OpenRun => 2,
            ShellEvent::OpenSearch => 3,
            ShellEvent::Screenshot => 4,
            ShellEvent::OpenSettings => 5,
            ShellEvent::ShowDesktop => 6,
            ShellEvent::DesktopSwitch(_) => 7,
            ShellEvent::AppDock(_) => 8,
            ShellEvent::WinX => 9,
            ShellEvent::WinV => 10,
            ShellEvent::NextLayout(_) => 11,
            ShellEvent::WindowMenu => 12,
        };
        let n: u32 = match self {
            ShellEvent::DesktopSwitch(n) => n as u32,
            ShellEvent::AppDock(n) => n as u32,
            ShellEvent::NextLayout(true) => 1,
            _ => 0,
        };
        v[1..].copy_from_slice(&n.to_le_bytes());
        v
    }

    pub fn from_wire(buf: &[u8]) -> Option<ShellEvent> {
        if buf.len() != 5 {
            return None;
        }
        let n = u32::from_le_bytes(buf[1..].try_into().ok()?);
        Some(match buf[0] {
            0 => ShellEvent::ToggleStart,
            1 => ShellEvent::OpenFiles,
            2 => ShellEvent::OpenRun,
            3 => ShellEvent::OpenSearch,
            4 => ShellEvent::Screenshot,
            5 => ShellEvent::OpenSettings,
            6 => ShellEvent::ShowDesktop,
            7 => {
                // usize::MAX (the previous-desktop marker) rides the wire as u32::MAX
                let raw = n;
                ShellEvent::DesktopSwitch(if raw == u32::MAX {
                    usize::MAX
                } else {
                    raw as usize
                })
            }
            8 => ShellEvent::AppDock(n as u8),
            9 => ShellEvent::WinX,
            10 => ShellEvent::WinV,
            11 => ShellEvent::NextLayout(n & 1 == 1),
            12 => ShellEvent::WindowMenu,
            _ => return None,
        })
    }
}

/// `[u32 len][u8 kind][payload]`; `len` counts kind + payload (so `len >= 1`).
pub fn encode(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(5 + payload.len());
    v.extend_from_slice(&((payload.len() as u32 + 1).to_le_bytes()));
    v.push(kind);
    v.extend_from_slice(payload);
    v
}

/// `buf` holds one or more frames: the first returns (kind, payload range, bytes consumed).
pub fn decode(buf: &[u8]) -> Option<(u8, usize, usize, usize)> {
    if buf.len() < 5 {
        return None;
    }
    let len = u32::from_le_bytes(buf[..4].try_into().ok()?) as usize;
    if !(1..=MAX_FRAME).contains(&len) || buf.len() < 4 + len {
        return None;
    }
    Some((buf[4], 5, 4 + len, 4 + len))
}

/// A connected, subscribed client: receives frames and may publish `BroadcastState`.
pub struct Client {
    pipe: HANDLE,
}

impl Client {
    /// One attempt; `subscribe` retries while the shell is not up yet.
    pub fn connect(topic: u32) -> Option<Client> {
        let path: Vec<u16> = format!("{PIPE_PATH}\0").encode_utf16().collect();
        let pipe = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ_WRITE,
                FILE_SHARE_NONE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if pipe.is_null() || pipe == INVALID_HANDLE_VALUE {
            return None;
        }
        let frame = encode(K_SUBSCRIBE, &topic.to_le_bytes());
        let mut n = 0u32;
        let ok = unsafe {
            WriteFile(
                pipe,
                frame.as_ptr(),
                frame.len() as u32,
                &mut n,
                std::ptr::null_mut(),
            )
        } != 0;
        if !ok {
            unsafe { CloseHandle(pipe) };
            return None;
        }
        Some(Client { pipe })
    }

    /// Publish a state change on `TOPIC_GLOBAL` (language / theme / widget reloads).
    pub fn broadcast_state(&self, topic: u32, payload: &[u8]) {
        let mut p = topic.to_le_bytes().to_vec();
        p.extend_from_slice(payload);
        let frame = encode(K_BROADCAST_STATE, &p);
        let mut n = 0u32;
        unsafe {
            WriteFile(
                self.pipe,
                frame.as_ptr(),
                frame.len() as u32,
                &mut n,
                std::ptr::null_mut(),
            )
        };
    }

    pub fn ping(&self) {
        let frame = encode(K_PING, &[]);
        let mut n = 0u32;
        unsafe {
            WriteFile(
                self.pipe,
                frame.as_ptr(),
                frame.len() as u32,
                &mut n,
                std::ptr::null_mut(),
            )
        };
    }

    fn read_frame(&self) -> Option<(u8, Vec<u8>)> {
        let mut buf = [0u8; 4096];
        let mut n = 0u32;
        let ok = unsafe {
            ReadFile(
                self.pipe,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut n,
                std::ptr::null_mut(),
            )
        } != 0;
        if !ok || n < 5 {
            return None;
        }
        let (_, s, e, _) = decode(&buf[..n as usize])?;
        Some((buf[4], buf[s..e].to_vec()))
    }
}

/// Ask the shell broker for a Pong; `Err` when nobody answers within `timeout`.
/// Used by the updater as the health probe of a freshly swapped shell.
pub fn ping(timeout: std::time::Duration) -> Result<(), String> {
    let c = Client::connect(0).ok_or_else(|| "the shell broker is not reachable".to_string())?;
    c.ping();
    let ph = c.pipe as isize;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let pong = read_pong(ph as HANDLE);
        let _ = tx.send(pong);
    });
    match rx.recv_timeout(timeout) {
        Ok(true) => Ok(()),
        _ => Err("no Pong within the deadline".into()),
    }
}

/// Raw Pong wait on a pipe handle: a thin freestanding fn so the raw HANDLE never crosses a thread boundary.
fn read_pong(pipe: HANDLE) -> bool {
    let mut buf = [0u8; 4096];
    let mut n = 0u32;
    let ok = unsafe {
        ReadFile(
            pipe,
            buf.as_mut_ptr(),
            buf.len() as u32,
            &mut n,
            std::ptr::null_mut(),
        )
    } != 0;
    if !ok || n < 5 {
        return false;
    }
    matches!(decode(&buf[..n as usize]), Some((k, _, _, _)) if k == K_PONG)
}

impl Drop for Client {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.pipe) };
    }
}

/// Subscribe-and-loop for plugin processes: reconnects while the shell is down, dispatches
/// `ShellEvent`s and `BroadcastState` payloads on the caller's closures. Never returns.
pub fn subscribe(
    topics: u32,
    on_event: impl Fn(ShellEvent) + Send + 'static,
    on_state: impl Fn(&[u8]) + Send + 'static,
) {
    std::thread::Builder::new()
        .stack_size(64 * 1024)
        .name("reshell-subscribe".into())
        .spawn(move || {
            loop {
                if let Some(c) = Client::connect(topics) {
                    loop {
                        match c.read_frame() {
                            Some((K_SHELL_EVENT, p)) => {
                                if let Some(ev) = ShellEvent::from_wire(&p) {
                                    on_event(ev);
                                }
                            }
                            Some((K_BROADCAST_STATE, p)) if p.len() >= 4 => on_state(&p[4..]),
                            Some((K_PONG, _)) => {}
                            _ => break,
                        }
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
        })
        .expect("reshell subscribe thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_round_trip() {
        let f = encode(K_BROADCAST_STATE, &[1, 2, 3]);
        assert_eq!(f.len(), 8);
        assert_eq!(f[..4], (4u32).to_le_bytes());
        let (kind, s, e, used) = decode(&f).unwrap();
        assert_eq!((kind, e - s, used), (K_BROADCAST_STATE, 3, 8));
        assert_eq!(&f[s..e], &[1, 2, 3]);
        // two frames in one buffer: the first decodes, the offset is right
        let mut two = f.clone();
        two.extend_from_slice(&f);
        let (_, _, _, used) = decode(&two).unwrap();
        assert_eq!(decode(&two[used..]).unwrap().0, K_BROADCAST_STATE);
    }

    #[test]
    fn shell_event_wire_round_trip() {
        for ev in [
            ShellEvent::ToggleStart,
            ShellEvent::OpenFiles,
            ShellEvent::OpenRun,
            ShellEvent::OpenSearch,
            ShellEvent::Screenshot,
            ShellEvent::OpenSettings,
            ShellEvent::ShowDesktop,
            ShellEvent::DesktopSwitch(usize::MAX),
            ShellEvent::DesktopSwitch(2),
            ShellEvent::AppDock(8),
            ShellEvent::WinX,
            ShellEvent::WinV,
            ShellEvent::NextLayout(true),
            ShellEvent::WindowMenu,
        ] {
            assert_eq!(ShellEvent::from_wire(&ev.to_bytes()), Some(ev));
        }
        assert_eq!(ShellEvent::from_wire(&[99, 0, 0, 0, 0]), None);
    }

    #[test]
    fn short_frames_are_rejected() {
        assert_eq!(decode(&[3, 0, 0]), None);
        assert_eq!(decode(&[9, 0, 0, 0, 1, 2, 3]), None); // len 9 > buffer
    }
}
