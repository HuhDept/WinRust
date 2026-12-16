//! ReShell IPC broker: one named pipe (`\\.\pipe\winrust-reshell-v1`), the shared binary framing
//! from `winrust_common::reshell_ipc` and topic-based fan-out. The keyboard FSM pushes
//! `ShellEvent`s into a bounded channel; this module owns the pipe server, the subscriber registry
//! and the re-broadcast of `BroadcastState` (language / theme / widget state changes) on
//! `TOPIC_GLOBAL`.
//!
//! Security: local machine only (`PIPE_REJECT_REMOTE_CLIENTS`) and a `SECURITY_ATTRIBUTES` SD built
//! from `D:(A;;GA;;;OW)(A;;GA;;;BA)` - the creator owner and administrators get generic access,
//! everybody else gets nothing, so an unelevated bar can talk to an elevated shell and nothing else.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{PIPE_ACCESS_DUPLEX, ReadFile, WriteFile};
use windows_sys::Win32::System::Pipes::CreateNamedPipeW;
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use winrust_common::reshell_ipc::{
    K_BROADCAST_STATE, K_PING, K_PONG, K_SHELL_EVENT, K_SUBSCRIBE, PIPE_PATH, ShellEvent,
    TOPIC_GLOBAL, TOPIC_SHELL, decode, encode,
};

const ERROR_PIPE_CONNECTED: u32 = 535;

/// Live subscriber counts: the FSM suppresses the native Start only when a `TOPIC_SHELL` consumer
/// exists (otherwise a Win tap without the bar would dead-end). Atomic: read per key event.
pub static SHELL_SUBSCRIBERS: AtomicUsize = AtomicUsize::new(0);
pub static GLOBAL_SUBSCRIBERS: AtomicUsize = AtomicUsize::new(0);

struct Sub {
    pipe: isize,
    topic: u32,
}

/// Server state: the subscriber registry plus the fan-out.
type StateHook = Box<dyn Fn(&[u8]) + Send + Sync>;

pub struct Server {
    subs: Mutex<Vec<Sub>>,
    state_hook: Mutex<Option<StateHook>>,
}

impl Server {
    fn new() -> Arc<Server> {
        Arc::new(Server {
            subs: Mutex::new(Vec::new()),
            state_hook: Mutex::new(None),
        })
    }

    fn refresh_counts(&self, g: &[Sub]) {
        SHELL_SUBSCRIBERS.store(
            g.iter().filter(|s| s.topic & TOPIC_SHELL != 0).count(),
            Relaxed,
        );
        GLOBAL_SUBSCRIBERS.store(
            g.iter().filter(|s| s.topic & TOPIC_GLOBAL != 0).count(),
            Relaxed,
        );
    }

    fn add_sub(&self, pipe: isize, topic: u32) {
        let mut g = self.subs.lock().unwrap();
        g.retain(|s| s.pipe != pipe);
        g.push(Sub { pipe, topic });
        self.refresh_counts(&g);
    }

    fn drop_sub(&self, pipe: isize) {
        let mut g = self.subs.lock().unwrap();
        g.retain(|s| s.pipe != pipe);
        self.refresh_counts(&g);
    }

    /// Write one frame to every subscriber whose topic bit matches. Dead pipes are dropped.
    fn fan_out(&self, kind: u8, topic: u32, payload: &[u8]) {
        let frame = encode(kind, payload);
        let mut g = self.subs.lock().unwrap();
        let mut dead = Vec::new();
        for s in g.iter() {
            if s.topic & topic == 0 {
                continue;
            }
            let mut n = 0u32;
            let ok = unsafe {
                WriteFile(
                    s.pipe as HANDLE,
                    frame.as_ptr(),
                    frame.len() as u32,
                    &mut n,
                    std::ptr::null_mut(),
                )
            } != 0
                && n as usize == frame.len();
            if !ok {
                dead.push(s.pipe);
            }
        }
        for d in dead {
            unsafe {
                DisconnectNamedPipe(d as HANDLE);
                CloseHandle(d as HANDLE);
            }
            g.retain(|s| s.pipe != d);
            self.refresh_counts(&g);
        }
    }

    pub fn publish_shell_event(&self, ev: ShellEvent) {
        self.fan_out(K_SHELL_EVENT, TOPIC_SHELL, &ev.to_bytes());
    }
}

/// One accepted client: read frames until EOF; Subscribe registers, Ping is answered inline,
/// BroadcastState is relayed to the subscribers of its topic.
fn serve_client(srv: &Arc<Server>, pipe: isize) {
    let mut acc: Vec<u8> = Vec::with_capacity(256);
    let mut buf = [0u8; 4096];
    let mut registered = false;
    loop {
        // drain complete frames from the accumulator first
        while let Some((kind, s, e, used)) = decode(&acc) {
            let payload = acc[s..e].to_vec();
            acc.drain(..used);
            match kind {
                K_SUBSCRIBE if payload.len() == 4 => {
                    let topic = u32::from_le_bytes(payload[..4].try_into().unwrap());
                    srv.add_sub(pipe, topic);
                    registered = true;
                }
                K_PING => {
                    let pong = encode(K_PONG, &payload);
                    let mut n = 0u32;
                    unsafe {
                        WriteFile(
                            pipe as HANDLE,
                            pong.as_ptr(),
                            pong.len() as u32,
                            &mut n,
                            std::ptr::null_mut(),
                        )
                    };
                }
                K_BROADCAST_STATE if payload.len() >= 4 => {
                    let topic = u32::from_le_bytes(payload[..4].try_into().unwrap());
                    if let Some(hook) = srv.state_hook.lock().unwrap().as_ref() {
                        hook(&payload[4..]);
                    }
                    srv.fan_out(K_BROADCAST_STATE, topic, &payload);
                }
                _ => {}
            }
        }
        let mut n = 0u32;
        let ok = unsafe {
            ReadFile(
                pipe as HANDLE,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut n,
                std::ptr::null_mut(),
            )
        } != 0;
        if !ok || n == 0 {
            break;
        }
        acc.extend_from_slice(&buf[..n as usize]);
        if acc.len() > 2 * 64 * 1024 {
            break; // runaway client
        }
    }
    if registered {
        srv.drop_sub(pipe);
    }
    unsafe {
        DisconnectNamedPipe(pipe as HANDLE);
        CloseHandle(pipe as HANDLE);
    }
}

/// The SDDL-backed security attributes for pipe instances.
fn sec_attrs() -> SECURITY_ATTRIBUTES {
    let mut sd = std::ptr::null_mut();
    let name: Vec<u16> = "D:(A;;GA;;;OW)(A;;GA;;;BA)\0".encode_utf16().collect();
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            name.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            std::ptr::null_mut(),
        )
    };
    SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: if ok == 0 { std::ptr::null_mut() } else { sd },
        bInheritHandle: 0,
    }
}

/// Accept loop: one instance at a time, each connection served on its own thread. The unlimited
/// instance flag lets further clients connect while one is being served.
static SERVER: std::sync::OnceLock<Arc<Server>> = std::sync::OnceLock::new();

/// The owner hooks one callback: every `BroadcastState` frame lands here too (the shell itself
/// updates its cached explorer / flag state from it, no polling).
pub fn set_state_hook(f: StateHook) {
    let srv = SERVER.get_or_init(Server::new);
    *srv.state_hook.lock().unwrap() = Some(f);
}

pub fn spawn_server() -> Arc<Server> {
    let srv = SERVER.get_or_init(|| {
        let s = Server::new();
        let s2 = s.clone();
        std::thread::Builder::new()
            .stack_size(128 * 1024)
            .name("ipc-server".into())
            .spawn(move || {
                loop {
                    let sa = sec_attrs();
                    let path: Vec<u16> = format!("{PIPE_PATH}\0").encode_utf16().collect();
                    let pipe = unsafe {
                        CreateNamedPipeW(
                            path.as_ptr(),
                            PIPE_ACCESS_DUPLEX,
                            PIPE_TYPE_BYTE
                                | PIPE_READMODE_BYTE
                                | PIPE_WAIT
                                | PIPE_REJECT_REMOTE_CLIENTS,
                            PIPE_UNLIMITED_INSTANCES,
                            4096,
                            4096,
                            0,
                            &sa,
                        )
                    };
                    if pipe.is_null() || pipe == INVALID_HANDLE_VALUE {
                        std::thread::sleep(std::time::Duration::from_secs(2)); // the broker is down but will come back
                        continue;
                    }
                    let connected = unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) } != 0
                        || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
                    if connected {
                        let s3 = s2.clone();
                        let ph = pipe as isize;
                        std::thread::Builder::new()
                            .stack_size(128 * 1024)
                            .name("ipc-client".into())
                            .spawn(move || serve_client(&s3, ph))
                            .ok();
                    } else {
                        unsafe {
                            DisconnectNamedPipe(pipe);
                            CloseHandle(pipe);
                        }
                    }
                }
            })
            .expect("ipc server thread");
        s
    });
    srv.clone()
}
