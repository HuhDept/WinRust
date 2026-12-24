//! Opt-in LAN QR local file transfer (HTTP/1.1 server, staged uploads with PC-side Save/Reject, QR popup).
mod http;
mod net;
mod page;
mod qr;
mod session;
mod ui;
mod ui_layout;
mod ui_paint;

use std::{
    env, fs,
    net::TcpListener,
    path::{Path, PathBuf},
    ptr,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicUsize, Ordering::Relaxed},
    },
};
use windows_sys::Win32::Foundation::HWND;
use winrust_common::{t, tf};
use crate::warn;
use http::{handle_client, write_simple};
use session::{ShareSession, SharedFile, format_bytes, is_media};
use ui_layout::{NicEndpoint, SharePayload};

const MAX_FILES: usize = 500;
const MAX_CONNS: usize = 16;

/// Opt-in marker file: LAN QR is disabled by default until enabled by the user.
pub fn enabled_marker() -> PathBuf {
    PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join(r"WinRust\lan-qr-enabled")
}

pub fn enabled() -> bool { enabled_marker().exists() }

/// Shared localized menu/badge label.
pub fn label() -> &'static str {
    t!("QR-обмен по LAN", "LAN QR", ja: "LAN QR", pt: "QR LAN", zh: "局域网互传", es: "QR LAN", de: "LAN-QR", fr: "QR LAN", tr: "LAN QR", tw: "區域網路互傳", ko: "LAN QR")
}

pub struct RunningShare {
    pub payload: SharePayload,
    pub session: Arc<ShareSession>,
}

/// Launches a LAN QR session on a background init thread and opens the QR popup.
pub fn launch(owner: HWND, paths: Vec<PathBuf>, save_dir: PathBuf) {
    let owner_raw = owner as isize;
    let _ = std::thread::Builder::new().name("rx-lan-share-init".into()).spawn(move || {
        match start(&paths, save_dir, owner_raw) {
            Ok(running) => ui::open(running.payload, running.session),
            Err(e) => {
                let msg = tf!("Не удалось запустить локальный QR-обмен: {}", "Couldn't start LAN QR: {}", ja: "LAN QR を開始できませんでした: {}", pt: "Não foi possível iniciar o QR LAN: {}", zh: "无法启动局域网互传：{}", es: "No se pudo iniciar QR LAN: {}", de: "LAN-QR konnte nicht gestartet werden: {}", fr: "Impossible de démarrer QR LAN : {}", tr: "LAN QR başlatılamadı: {}", tw: "無法啟動區域網路互傳：{}", ko: "LAN QR을 시작할 수 없습니다: {}", e);
                // Pass null owner from a background thread to avoid cross-thread modal input attachment
                warn(ptr::null_mut(), &msg);
            }
        }
    });
}

/// Starts a bidirectional LAN QR session; uploads stage in `%TEMP%` until confirmed on the PC.
pub fn start(paths: &[PathBuf], save_dir: PathBuf, owner_hwnd: isize) -> Result<RunningShare, String> {
    if !save_dir.is_dir() {
        return Err(t!("Целевая папка не найдена", "Target folder does not exist", ja: "保存先フォルダーが見つかりません", pt: "Pasta de destino não existe", zh: "目标文件夹不存在", es: "La carpeta de destino no existe", de: "Zielordner existiert nicht", fr: "Le dossier de destination n’existe pas", tr: "Hedef klasör bulunamadı", tw: "目標資料夾不存在", ko: "대상 폴더가 존재하지 않습니다").into());
    }
    let items = collect_files(paths);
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
        let sz = if items.len() == 1 { format_bytes(total) } else { format!("{} · {}", items.len(), format_bytes(total)) };
        (title, sz)
    };

    let listener = TcpListener::bind(("0.0.0.0", 0)).map_err(|e| {
        tf!("Ошибка открытия порта: {}", "Failed to open port: {}", ja: "ポートを開けませんでした: {}", pt: "Falha ao abrir porta: {}", zh: "无法绑定端口：{}", es: "No se pudo abrir el puerto: {}", de: "Port konnte nicht geöffnet werden: {}", fr: "Impossible d’ouvrir le port : {}", tr: "Bağlantı noktası açılamadı: {}", tw: "無法開啟連接埠：{}", ko: "포트를 열 수 없습니다: {}", e)
    })?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let token = net::random_token();
    let stage_dir = env::temp_dir().join(format!("winrust-lan-{}-{token}", std::process::id()));
    fs::create_dir_all(&stage_dir).map_err(|e| {
        tf!("Не удалось создать временную папку: {}", "Failed to create staging folder: {}", ja: "一時フォルダーを作成できませんでした: {}", pt: "Falha ao criar pasta temporária: {}", zh: "无法创建临时目录：{}", es: "No se pudo crear la carpeta temporal: {}", de: "Temporärer Ordner konnte nicht erstellt werden: {}", fr: "Impossible de créer le dossier temporaire : {}", tr: "Geçici klasör oluşturulamadı: {}", tw: "無法建立暫存資料夾：{}", ko: "임시 폴더를 만들 수 없습니다: {}", e)
    })?;

    let mut raw_nics = net::discover_lan_nics();
    if raw_nics.is_empty() { raw_nics.push(net::local_fallback_nic()); }
    let mut nics = Vec::with_capacity(raw_nics.len());
    for nic in raw_nics {
        let url = format!("http://{}:{port}/s/{token}", nic.ip);
        let (qr_size, qr_bits) = qr::encode(&url).ok_or_else(|| {
            t!("Не удалось создать QR-код", "Failed to generate QR code", ja: "QR コードを生成できませんでした", pt: "Falha ao gerar código QR", zh: "无法生成二维码", es: "No se pudo generar el código QR", de: "QR-Code konnte nicht erstellt werden", fr: "Impossible de générer le code QR", tr: "QR kodu oluşturulamadı", tw: "無法產生 QR 碼", ko: "QR 코드를 생성할 수 없습니다").to_string()
        })?;
        nics.push(NicEndpoint { label: nic.label, url, qr_size, qr_bits });
    }

    let session = Arc::new(ShareSession {
        token, title: title.clone(), summary: summary.clone(), save_dir, stage_dir,
        owner_hwnd, qr_hwnd: AtomicIsize::new(0), port,
        stop: AtomicBool::new(false), active_conns: AtomicUsize::new(0),
        staged_bytes: AtomicU64::new(0),
        active_uploads: (Mutex::new(0), Condvar::new()),
        items: Mutex::new(items), pending: Mutex::new(Vec::new()), receipts: Mutex::new(Vec::new()),
        last_save: Mutex::new(None), saving: AtomicBool::new(false),
    });
    let sess_bg = Arc::clone(&session);
    let _ = std::thread::Builder::new().name("rx-lan-share".into()).spawn(move || {
        for conn in listener.incoming() {
            if sess_bg.stop.load(Relaxed) { break; }
            let Ok(mut stream) = conn else { continue };
            if sess_bg.active_conns.fetch_add(1, Relaxed) >= MAX_CONNS {
                sess_bg.active_conns.fetch_sub(1, Relaxed);
                let _ = write_simple(&mut stream, "503 Service Unavailable", "text/plain", b"Busy", false);
                continue;
            }
            let s = Arc::clone(&sess_bg);
            std::thread::spawn(move || {
                handle_client(stream, &s);
                s.active_conns.fetch_sub(1, Relaxed);
            });
        }
    });

    Ok(RunningShare { payload: SharePayload { badge, title, summary, nics }, session })
}

fn collect_files(paths: &[PathBuf]) -> Vec<SharedFile> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<SharedFile>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        let mut ents: Vec<_> = rd.flatten().collect();
        ents.sort_by_key(|e| e.file_name());
        for ent in ents {
            if out.len() >= MAX_FILES { break; }
            let full = ent.path();
            let name = ent.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            if let Ok(md) = ent.metadata() {
                if md.is_dir() { walk(&full, &rel, out); }
                else if md.is_file() {
                    let size = md.len();
                    out.push(SharedFile { index: out.len(), is_media: is_media(&name), size_text: format_bytes(size), uploaded: false, name, rel_name: rel, full_path: full, size });
                }
            }
        }
    }
    let mut out = Vec::new();
    for p in paths {
        if out.len() >= MAX_FILES { break; }
        let Ok(md) = fs::metadata(p) else { continue };
        if md.is_file() {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
            let size = md.len();
            out.push(SharedFile { index: out.len(), is_media: is_media(&name), size_text: format_bytes(size), uploaded: false, rel_name: name.clone(), name, full_path: p.clone(), size });
        } else if md.is_dir() {
            let root = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            walk(p, &root, &mut out);
        }
    }
    out
}
