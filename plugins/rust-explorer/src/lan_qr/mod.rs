//! Opt-in LAN QR local file transfer (HTTP/1.1 server, staged uploads with PC-side Save/Reject, QR popup).
mod http;
mod net;
mod page;
mod qr;
mod session;
mod ui;
mod ui_layout;
mod ui_paint;
mod zip_stream;

use std::{
    collections::HashSet,
    env, fs,
    net::{IpAddr, Ipv4Addr, TcpListener},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    ptr,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicUsize, Ordering::Relaxed},
    },
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::WM_CLOSE};
use winrust_common::{tr, trf};
use crate::{availability, exact, warn};
use http::{handle_client, write_simple};
use session::{ShareSession, SharedFile, format_bytes, is_media};
use ui_layout::{NicEndpoint, SharePayload};

const MAX_FILES: usize = 500;
const MAX_CONNS: usize = 16;

static ACTIVE_SESSIONS: Mutex<Vec<Arc<ShareSession>>> = Mutex::new(Vec::new());

fn register_session(sess: &Arc<ShareSession>) {
    ACTIVE_SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).push(Arc::clone(sess));
}

pub(super) fn unregister_session(sess: &ShareSession) {
    let mut list = ACTIVE_SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|s| !Arc::as_ptr(s).eq(&(sess as *const ShareSession)));
}

/// Asks any open LAN QR popups to close when the main Explorer window is destroyed.
pub fn signal_close_all() {
    let list = ACTIVE_SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for s in list { s.post_qr(WM_CLOSE); }
}

/// Shuts down all active LAN QR sessions, waiting for in-flight saves and cleaning `%TEMP%` staging dirs.
pub fn shutdown_all() {
    signal_close_all();
    loop {
        let batch = ACTIVE_SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if batch.is_empty() { break; }
        for s in batch { s.shutdown(); }
    }
}

/// Opt-in marker file: LAN QR is disabled by default until enabled by the user.
pub fn enabled_marker() -> PathBuf {
    PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join(r"WinRust\lan-qr-enabled")
}

pub fn enabled() -> bool { enabled_marker().exists() }

/// Shared localized menu/badge label.
pub fn label() -> &'static str {
    tr!("rust_explorer.lan_qr_label")
}

/// Distinct label for the opt-in menu toggle in folder settings so it cannot be confused with the launch row.
pub fn toggle_label() -> &'static str {
    tr!("rust_explorer.lan_qr_show_in_menu")
}

pub struct RunningShare {
    pub payload: SharePayload,
    pub session: Arc<ShareSession>,
}

fn is_real_dir(p: &Path) -> bool {
    exact::symlink_metadata(p).is_ok_and(|md| !is_link_or_junction(p, &md) && md.is_dir())
}

/// Resolves the target save folder for an item selection and launches a LAN QR session.
pub fn launch_selection(owner: HWND, dir: &Path, own: &Path, paths: &[PathBuf]) {
    let save_dir = match paths {
        [single] if is_real_dir(single) => single.clone(),
        _ if exact::is_dir(dir) => dir.to_path_buf(),
        _ => paths.first().and_then(|p| p.parent()).filter(|p| exact::is_dir(p)).map(Path::to_path_buf).unwrap_or_else(|| own.to_path_buf()),
    };
    launch(owner, paths.to_vec(), save_dir);
}

/// Launches a LAN QR session on a background init thread and opens the QR popup.
pub fn launch(owner: HWND, paths: Vec<PathBuf>, save_dir: PathBuf) {
    let owner_raw = owner as isize;
    let _ = std::thread::Builder::new().name("rx-lan-share-init".into()).spawn(move || {
        match start(&paths, save_dir, owner_raw) {
            Ok(running) => ui::open(running.payload, running.session),
            Err(e) => {
                let msg = trf!("rust_explorer.lan_qr_start_failed", e);
                // Pass null owner from a background thread to avoid cross-thread modal input attachment
                warn(ptr::null_mut(), &msg);
            }
        }
    });
}

/// Starts a bidirectional LAN QR session; uploads stage in `%TEMP%` until confirmed on the PC.
pub fn start(paths: &[PathBuf], save_dir: PathBuf, owner_hwnd: isize) -> Result<RunningShare, String> {
    if !exact::is_dir(&save_dir) {
        return Err(tr!("rust_explorer.lan_qr_target_missing").into());
    }
    let (items, truncated) = collect_files(paths);
    let save_dir_name = save_dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| save_dir.to_string_lossy().into_owned());

    let badge = label().to_string();
    let (title, summary) = if items.is_empty() {
        (save_dir_name, save_dir.to_string_lossy().into_owned())
    } else {
        let total: u64 = items.iter().map(|it| it.size).sum();
        let title = if items.len() == 1 { items[0].name.clone() } else { format!("{} (+{})", items[0].name, items.len() - 1) };
        let sz = if truncated {
            trf!("rust_explorer.lan_qr_first_files_only", items.len(), format_bytes(total))
        } else if items.len() == 1 {
            format_bytes(total)
        } else {
            format!("{} · {}", items.len(), format_bytes(total))
        };
        (title, sz)
    };

    let mut raw_nics = net::discover_lan_nics();
    let has_lan = !raw_nics.is_empty();
    if !has_lan { raw_nics.push(net::local_fallback_nic()); }
    let bind_ip = if has_lan { "0.0.0.0" } else { "127.0.0.1" };
    let listener = TcpListener::bind((bind_ip, 0)).map_err(|e| {
        trf!("rust_explorer.lan_qr_port_failed", e)
    })?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let token = net::random_token()?;

    let mut allowed_ips: HashSet<Ipv4Addr> = HashSet::from([Ipv4Addr::LOCALHOST]);
    let mut nics = Vec::with_capacity(raw_nics.len());
    for nic in raw_nics {
        if let Ok(ip) = nic.ip.parse::<Ipv4Addr>() { allowed_ips.insert(ip); }
        let url = format!("http://{}:{port}/s/{token}", nic.ip);
        let (qr_size, qr_bits) = qr::encode(&url).ok_or_else(|| {
            tr!("rust_explorer.lan_qr_qr_failed").to_string()
        })?;
        nics.push(NicEndpoint { label: nic.label, url, qr_size, qr_bits });
    }

    let stage_dir = env::temp_dir().join(format!("winrust-lan-{}-{token}", std::process::id()));
    fs::create_dir_all(&stage_dir).map_err(|e| {
        trf!("rust_explorer.lan_qr_stage_failed", e)
    })?;

    let session = Arc::new(ShareSession {
        token, title: title.clone(), summary: summary.clone(), save_dir, stage_dir,
        owner_hwnd, qr_hwnd: AtomicIsize::new(0), port,
        stop: AtomicBool::new(false), active_conns: AtomicUsize::new(0),
        staged_bytes: AtomicU64::new(0),
        active_uploads: (Mutex::new(0), Condvar::new()),
        items: Mutex::new(items), pending: Mutex::new(Vec::new()), receipts: Mutex::new(Vec::new()),
        last_save: Mutex::new(None), active_save: (Mutex::new(false), Condvar::new()),
        shutdown_done: (Mutex::new(false), Condvar::new()),
    });
    register_session(&session);
    let sess_bg = Arc::clone(&session);
    if let Err(e) = std::thread::Builder::new().name("rx-lan-share".into()).spawn(move || {
        for conn in listener.incoming() {
            if sess_bg.stop.load(Relaxed) { break; }
            let Ok(mut stream) = conn else { continue };
            let on_allowed_nic = stream.local_addr().ok().is_some_and(|a| match a.ip() {
                IpAddr::V4(v4) => allowed_ips.contains(&v4),
                IpAddr::V6(_) => false,
            });
            if !on_allowed_nic { continue; }
            if sess_bg.active_conns.fetch_add(1, Relaxed) >= MAX_CONNS {
                sess_bg.active_conns.fetch_sub(1, Relaxed);
                let _ = write_simple(&mut stream, "503 Service Unavailable", "text/plain", b"Busy", false);
                continue;
            }
            let s = Arc::clone(&sess_bg);
            if std::thread::Builder::new().name("rx-lan-conn".into()).spawn(move || {
                handle_client(stream, &s);
                s.active_conns.fetch_sub(1, Relaxed);
            }).is_err() {
                sess_bg.active_conns.fetch_sub(1, Relaxed);
            }
        }
    }) {
        session.shutdown();
        return Err(e.to_string());
    }

    Ok(RunningShare { payload: SharePayload { badge, title, summary, nics }, session })
}

fn is_link_or_junction(path: &Path, md: &fs::Metadata) -> bool {
    let attrs = md.file_attributes();
    md.file_type().is_symlink()
        || (attrs & availability::ATTR_REPARSE_POINT != 0 && availability::state_at(&exact::exact(path), attrs) == 0)
}

fn collect_files(paths: &[PathBuf]) -> (Vec<SharedFile>, bool) {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<SharedFile>, truncated: &mut bool) {
        let Ok(rd) = exact::read_dir(dir) else { return };
        let mut ents: Vec<_> = rd.flatten().collect();
        ents.sort_by_key(|e| e.file_name());
        for ent in ents {
            if *truncated { break; }
            let full = dir.join(ent.file_name());
            let Ok(md) = exact::symlink_metadata(&full) else { continue };
            if is_link_or_junction(&full, &md) { continue; }
            let name = ent.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            if md.is_dir() {
                walk(&full, &rel, out, truncated);
            } else if md.is_file() {
                if out.len() >= MAX_FILES { *truncated = true; break; }
                let size = md.len();
                out.push(SharedFile { index: out.len(), is_media: is_media(&name), size_text: format_bytes(size), name, rel_name: rel, full_path: full, size });
            }
        }
    }
    let mut out = Vec::new();
    let mut truncated = false;
    for p in paths {
        if truncated { break; }
        let Ok(md) = exact::symlink_metadata(p) else { continue };
        if is_link_or_junction(p, &md) { continue; }
        if md.is_file() {
            if out.len() >= MAX_FILES { truncated = true; break; }
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
            let size = md.len();
            out.push(SharedFile { index: out.len(), is_media: is_media(&name), size_text: format_bytes(size), rel_name: name.clone(), name, full_path: p.clone(), size });
        } else if md.is_dir() {
            let root = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            walk(p, &root, &mut out, &mut truncated);
        }
    }
    (out, truncated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_sharing_reports_truncation_only_above_file_limit() {
        let dir = env::temp_dir().join(format!("rx-lan-limit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for i in 0..MAX_FILES {
            fs::write(dir.join(format!("f-{i:04}.txt")), b"").unwrap();
        }
        let (items, truncated) = collect_files(std::slice::from_ref(&dir));
        assert_eq!(items.len(), MAX_FILES);
        assert!(!truncated);
        let exact_run = start(std::slice::from_ref(&dir), dir.clone(), 0).unwrap();
        assert_eq!(exact_run.payload.summary, format!("{MAX_FILES} · 0 B"));
        exact_run.session.shutdown();

        fs::write(dir.join("extra-501.txt"), b"").unwrap();
        let (items, truncated) = collect_files(std::slice::from_ref(&dir));
        assert_eq!(items.len(), MAX_FILES);
        assert!(truncated);
        let trunc_run = start(std::slice::from_ref(&dir), dir.clone(), 0).unwrap();
        assert!(trunc_run.payload.summary.contains(&MAX_FILES.to_string()));
        assert_ne!(trunc_run.payload.summary, format!("{MAX_FILES} · 0 B"));
        trunc_run.session.shutdown();

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn top_level_junction_is_skipped_by_collect_files_and_is_real_dir() {
        let dir = env::temp_dir().join(format!("rx-lan-junc-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let target = dir.join("target");
        let link = dir.join("junction");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("secret.txt"), b"secret").unwrap();
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J", &link.to_string_lossy(), &target.to_string_lossy()])
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            assert!(!is_real_dir(&link));
            let (items, _) = collect_files(std::slice::from_ref(&link));
            assert!(items.is_empty(), "top-level junction must not be traversed");
            let _ = fs::remove_dir(&link);
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
