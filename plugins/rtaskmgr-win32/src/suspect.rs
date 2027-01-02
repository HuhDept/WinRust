//! Эвристики «подозрительных» процессов. Это подсказки для внимания, а не антивирус:
//! совпадение с правилом не значит, что программа вредоносная (и наоборот).
use std::{
    collections::HashMap,
    ptr::{null, null_mut},
    sync::{mpsc, Arc, Mutex},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Reason {
    pub sev: u8, // 1 — низкая, 2 — средняя, 3 — высокая
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sig {
    Unknown,   // ещё проверяется или проверить нельзя
    Signed,    // действительная цифровая подпись
    Microsoft, // действительная цифровая подпись Microsoft (WinVerifyTrust + издатель)
    Unsigned,  // подписи нет
    Invalid,   // подпись есть, но недействительна или не вызывает доверия
}

pub fn label(sev: u8) -> &'static str {
    match sev {
        3 => tr!("rtaskmgr.high_2"),
        2 => tr!("rtaskmgr.medium"),
        1 => tr!("rtaskmgr.low_2"),
        _ => "",
    }
}

pub fn sev_word(sev: u8) -> &'static str {
    match sev {
        3 => tr!("rtaskmgr.high_3"),
        2 => tr!("rtaskmgr.medium_2"),
        _ => tr!("rtaskmgr.low_3"),
    }
}

/// Системные процессы, под которые любят маскироваться вредоносные программы.
const SYSTEM_NAMES: [&str; 12] = [
    "svchost.exe", "lsass.exe", "csrss.exe", "winlogon.exe", "services.exe", "smss.exe", "wininit.exe", "spoolsv.exe", "taskhostw.exe",
    "dwm.exe", "explorer.exe", "conhost.exe",
];

/// Папки, откуда легитимные программы обычно не работают постоянно.
static RISKY_DIRS: std::sync::LazyLock<[(&'static str, &'static str); 4]> = std::sync::LazyLock::new(|| [
    (r"\temp\", tr!("rtaskmgr.a_temporary_folder")),
    (r"\downloads\", tr!("rtaskmgr.the_downloads_folder")),
    (r"\$recycle.bin\", tr!("rtaskmgr.the_recycle_bin")),
    (r"\users\public\", tr!("rtaskmgr.the_shared_public_folder")),
]);

/// Официальные издатели Microsoft в проверенной WinVerifyTrust цепочке сертификатов.
/// Сторонние подписи вроде «Microsoft 3rd Party Application Component» намеренно исключены.
const TRUSTED_MS_SIGNERS: [&str; 5] = [
    "Microsoft Corporation",
    "Microsoft Windows",
    "Microsoft Windows Publisher",
    "Microsoft Windows Hardware Compatibility Publisher",
    "Microsoft Windows Component Publisher",
];

/// Относительные пути собственных программ WinRust внутри защищённой папки `%ProgramFiles%`.
const WINRUST_EXES: [&str; 23] = [
    r"winrust\winrust.exe",
    r"winrust\winrust updater.exe",
    r"topbar\topbar.exe",
    r"topbar\reshell.exe",
    r"topbar\oxid-settings.exe",
    r"topbar\rusty-lyrics.exe",
    r"rust-explorer\rust-explorer.exe",
    r"rust-explorer\rs-shell.exe",
    r"winrust-files\rs-files.exe",
    r"rs-search\rs.exe",
    r"rs-search\rs-launcher.exe",
    r"rtaskmgr\rtaskmgr-win32.exe",
    r"rtaskmgr\rs-du.exe",
    r"rtaskmgr\debloat.exe",
    r"rust-settings\rust-settings.exe",
    r"rust-settings\rs-wallpaper.exe",
    r"rust-shortcuts\rust-shortcuts.exe",
    r"photoview\photoview.exe",
    r"winrust-disk\wiztree.exe",
    r"wiztree\wiztree.exe",
    r"wintools\wintools.exe",
    r"debloat\debloat.exe",
    r"purge\purge.exe",
];

pub struct Facts<'a> {
    pub name: &'a str,
    pub exe: Option<&'a str>,
    pub parent: Option<&'a str>,
    pub exists: bool,
    pub sig: Sig,
    pub windir: &'a str,
    pub progfiles: &'a str,
    pub is_self: bool,
}

fn short(p: &str) -> String {
    let n = p.chars().count();
    if n <= 70 { p.to_string() } else { format!("…{}", p.chars().skip(n - 68).collect::<String>()) }
}

fn norm_dir_prefix(dir: &str) -> String {
    let mut p = dir.to_lowercase().replace('/', "\\");
    if !p.ends_with('\\') {
        p.push('\\');
    }
    p
}

/// The files of a Store app are signed together, as a package, and many of them carry no signature of their own. Only Windows
/// can write to this folder; `AppData\Local\Microsoft\WindowsApps` is not it. Both paths in lower case.
fn in_store_package(exe: &str, windir: &str) -> bool {
    windir.get(..2).and_then(|drive| exe.strip_prefix(drive)).is_some_and(|e| e.starts_with(r"\program files\windowsapps\"))
}

/// True only for known WinRust binaries installed under the real `%ProgramFiles%` directory (including `.old*` copies
/// still running during an in-place update). Never matches user-writable folders or path traversal.
fn is_winrust_installed(exe_lower: &str, progfiles_prefix: &str) -> bool {
    if exe_lower.contains("..") {
        return false;
    }
    let Some(rel) = exe_lower.strip_prefix(progfiles_prefix) else { return false };
    WINRUST_EXES.iter().any(|&known| rel == known || rel.strip_prefix(known).is_some_and(|rest| rest.starts_with(".old")))
}

fn is_trusted_microsoft_signer(signer: &str) -> bool {
    let s = signer.trim();
    TRUSTED_MS_SIGNERS.iter().any(|ms| s.eq_ignore_ascii_case(ms))
}

pub fn assess(f: &Facts) -> Vec<Reason> {
    let mut out = vec![];
    let mut add = |sev: u8, text: String| out.push(Reason { sev, text });
    let name = f.name.to_lowercase();
    let parent = f.parent.map(str::to_lowercase);

    if let Some(exe) = f.exe {
        let e = exe.to_lowercase().replace('/', "\\");
        let windir_prefix = norm_dir_prefix(f.windir);
        let progfiles_prefix = norm_dir_prefix(f.progfiles);
        let in_windows = e.starts_with(&windir_prefix);
        if SYSTEM_NAMES.contains(&name.as_str()) && !in_windows {
            add(3, trf!("rtaskmgr.the_name_matches_the_system_process_but", f.name, short(exe)));
        }
        if !f.exists {
            add(3, tr!("rtaskmgr.the_process_file_is_gone_from_disk_it_wa").into());
        }
        // Подписанные самой Microsoft утилиты (например, Sysinternals RamMap/ProcExp) часто запускаются из Downloads
        // или распаковывают 64-битный/ARM64 исполняемый файл в Temp.
        let risky = RISKY_DIRS.iter().find(|(d, _)| {
            e.contains(d) && !(f.sig == Sig::Microsoft && matches!(*d, r"\temp\" | r"\downloads\"))
        });
        if let Some((_, what)) = risky {
            add(2, trf!("rtaskmgr.started_from_permanent_programs_usually", short(exe), what = what));
        }
        let trusted_unsigned = in_store_package(&e, &windir_prefix)
            || is_winrust_installed(&e, &progfiles_prefix)
            || (f.is_self && risky.is_none());
        if !in_windows {
            match f.sig {
                Sig::Invalid => add(2, tr!("rtaskmgr.the_file_s_digital_signature_is_invalid").into()),
                Sig::Unsigned if trusted_unsigned => {}
                Sig::Unsigned if risky.is_some() => add(2, tr!("rtaskmgr.the_file_is_unsigned_and_runs_from_a_tem").into()),
                Sig::Unsigned => add(1, tr!("rtaskmgr.the_file_has_no_digital_signature_publis").into()),
                _ => {}
            }
        }
    }
    match (name.as_str(), parent.as_deref()) {
        ("svchost.exe", Some(p)) if p != "services.exe" => add(3, trf!("rtaskmgr.svchost_exe_was_started_not_by_services", f.parent.unwrap_or(""))),
        ("lsass.exe", Some(p)) if p != "wininit.exe" => add(3, trf!("rtaskmgr.lsass_exe_was_started_not_by_wininit_exe", f.parent.unwrap_or(""))),
        _ => {}
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.sev));
    out
}

/// Файл действительно отсутствует? Только ошибка «не найден»: отказ в доступе, занятость и прочие сбои — не повод считать файл удалённым.
pub fn file_missing(path: &str) -> bool {
    !path.is_empty() && matches!(std::fs::metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

/// Извлекает имя издателя из уже проверенной WinVerifyTrust цепочки сертификатов (до WTD_STATEACTION_CLOSE).
unsafe fn verified_signer_name(state_data: *mut core::ffi::c_void) -> Option<String> {
    use windows_sys::Win32::Security::{
        Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW},
        WinTrust::{WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData},
    };
    if state_data.is_null() {
        return None;
    }
    let prov = unsafe { WTHelperProvDataFromStateData(state_data) };
    if prov.is_null() {
        return None;
    }
    let sgnr = unsafe { WTHelperGetProvSignerFromChain(prov, 0, 0, 0) };
    if sgnr.is_null() {
        return None;
    }
    let cert = unsafe { WTHelperGetProvCertFromChain(sgnr, 0) };
    if cert.is_null() || unsafe { (*cert).pCert }.is_null() {
        return None;
    }
    let pcert = unsafe { (*cert).pCert };
    let len = unsafe { CertGetNameStringW(pcert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, null(), null_mut(), 0) };
    if len <= 1 {
        return None;
    }
    let mut buf = vec![0u16; len as usize];
    let got = unsafe { CertGetNameStringW(pcert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, null(), buf.as_mut_ptr(), len) };
    if got <= 1 {
        return None;
    }
    let s = String::from_utf16_lossy(&buf[..(got as usize - 1)]).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Проверка цифровой подписи файла (WinVerifyTrust, без обращения к сети).
pub fn verify(path: &str) -> Sig {
    use windows_sys::Win32::Security::WinTrust::*;
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut file = WINTRUST_FILE_INFO { cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: wide.as_ptr(), hFile: null_mut(), pgKnownSubject: null_mut() };
        let mut data: WINTRUST_DATA = std::mem::zeroed();
        data.cbStruct = std::mem::size_of::<WINTRUST_DATA>() as u32;
        data.dwUIChoice = WTD_UI_NONE;
        data.fdwRevocationChecks = WTD_REVOKE_NONE;
        data.dwUnionChoice = WTD_CHOICE_FILE;
        data.Anonymous.pFile = &mut file;
        data.dwStateAction = WTD_STATEACTION_VERIFY;
        data.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_REVOCATION_CHECK_NONE;
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let no_ui = -1isize as *mut core::ffi::c_void; // INVALID_HANDLE_VALUE: без окон
        let rc = WinVerifyTrust(no_ui, &mut action, &mut data as *mut _ as *mut core::ffi::c_void);
        let signer = if rc == 0 { verified_signer_name(data.hWVTStateData) } else { None };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(no_ui, &mut action, &mut data as *mut _ as *mut core::ffi::c_void);
        verdict_with_signer(rc as u32, signer.as_deref())
    }
}

fn verdict_with_signer(rc: u32, signer: Option<&str>) -> Sig {
    match rc {
        0 if signer.is_some_and(is_trusted_microsoft_signer) => Sig::Microsoft,
        0 => Sig::Signed,
        0x800B0100 => Sig::Unsigned,         // TRUST_E_NOSIGNATURE
        0x800B0003 | 0x800B0001 => Sig::Unknown, // формат файла не поддерживает подпись / нет провайдера
        0x80092003 => Sig::Unknown,          // CRYPT_E_FILE_ERROR: the file could not be read (no access, in use, gone)
        _ if rc >> 16 == 0x8007 => Sig::Unknown, // a Win32 error of the same kind: nothing is known about the signature
        _ => Sig::Invalid,
    }
}

/// Кэш проверок подписи: проверка идёт в фоновом потоке, чтобы не тормозить интерфейс.
pub struct SigCache {
    map: Arc<Mutex<HashMap<String, Sig>>>,
    tx: mpsc::Sender<String>,
}

impl SigCache {
    pub fn new() -> Self {
        let map = Arc::new(Mutex::new(HashMap::new()));
        let (tx, rx) = mpsc::channel::<String>();
        let m = map.clone();
        std::thread::spawn(move || {
            for p in rx {
                let s = verify(&p);
                if let Ok(mut g) = m.lock() {
                    g.insert(p, s);
                }
            }
        });
        Self { map, tx }
    }

    /// Сразу возвращает известный результат; для нового файла ставит проверку в очередь и отдаёт Unknown.
    pub fn get(&self, path: &str) -> Sig {
        let Ok(mut g) = self.map.lock() else { return Sig::Unknown };
        if let Some(s) = g.get(path) {
            return *s;
        }
        g.insert(path.to_string(), Sig::Unknown);
        let _ = self.tx.send(path.to_string());
        Sig::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts<'a>(name: &'a str, exe: &'a str, parent: Option<&'a str>, exists: bool, sig: Sig) -> Facts<'a> {
        Facts { name, exe: Some(exe), parent, exists, sig, windir: r"C:\Windows", progfiles: r"C:\Program Files", is_self: false }
    }
    fn sev(r: &[Reason]) -> u8 {
        r.iter().map(|x| x.sev).max().unwrap_or(0)
    }
    fn verdict(rc: u32) -> Sig {
        verdict_with_signer(rc, None)
    }

    #[test]
    fn normal_programs_are_not_flagged() {
        let r = assess(&facts("chrome.exe", r"C:\Program Files\Google\Chrome\Application\chrome.exe", Some("explorer.exe"), true, Sig::Signed));
        assert!(r.is_empty());
        let r = assess(&facts("svchost.exe", r"C:\Windows\System32\svchost.exe", Some("services.exe"), true, Sig::Unknown));
        assert!(r.is_empty());
    }

    #[test]
    fn fake_system_process_is_high() {
        let r = assess(&facts("svchost.exe", r"C:\Users\me\AppData\Local\Temp\svchost.exe", Some("services.exe"), true, Sig::Unsigned));
        assert_eq!(sev(&r), 3);
        assert!(r.iter().any(|x| x.text.contains("совпадает с системным")));
        assert!(r.iter().any(|x| x.text.contains("временной папки")));
    }

    #[test]
    fn wrong_parent_and_deleted_file_are_high() {
        assert_eq!(sev(&assess(&facts("svchost.exe", r"C:\Windows\System32\svchost.exe", Some("cmd.exe"), true, Sig::Unknown))), 3);
        assert_eq!(sev(&assess(&facts("lsass.exe", r"C:\Windows\System32\lsass.exe", Some("services.exe"), true, Sig::Unknown))), 3);
        assert_eq!(sev(&assess(&facts("a.exe", r"C:\Tools\a.exe", None, false, Sig::Signed))), 3);
    }

    #[test]
    fn downloads_and_signature_levels() {
        assert_eq!(sev(&assess(&facts("x.exe", r"C:\Users\me\Downloads\x.exe", None, true, Sig::Signed))), 2);
        assert_eq!(sev(&assess(&facts("x.exe", r"C:\Users\me\Downloads\x.exe", None, true, Sig::Unsigned))), 2);
        assert_eq!(sev(&assess(&facts("tool.exe", r"C:\Tools\tool.exe", None, true, Sig::Unsigned))), 1);
        assert_eq!(sev(&assess(&facts("tool.exe", r"C:\Tools\tool.exe", None, true, Sig::Invalid))), 2);
        // системные файлы из Windows подпись не проверяем (каталожные подписи) — не флагуем
        assert!(assess(&facts("notepad.exe", r"C:\Windows\notepad.exe", None, true, Sig::Unsigned)).is_empty());
    }

    #[test]
    fn store_apps_are_signed_as_a_package() {
        let dir = r"C:\Program Files\WindowsApps\Microsoft.WidgetsPlatformRuntime_1.6.19.0_x64__8wekyb3d8bbwe\WidgetService\WidgetService.exe";
        assert!(assess(&facts("WidgetService.exe", dir, None, true, Sig::Unsigned)).is_empty());
        assert_eq!(sev(&assess(&facts("WidgetService.exe", dir, None, true, Sig::Invalid))), 2, "a broken signature still counts");
        // folders of that name where anybody can put a file
        for exe in [r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\x.exe", r"D:\Program Files\WindowsApps\x.exe", r"C:\Program Files\WindowsAppsX\x.exe"] {
            assert_eq!(sev(&assess(&facts("x.exe", exe, None, true, Sig::Unsigned))), 1, "{exe}");
        }
    }

    /// A file that is removed when the test ends, a failed one too.
    struct TempFile(std::path::PathBuf);

    impl Drop for TempFile {
        fn drop(&mut self) {
            let start = std::time::Instant::now();
            while let Err(e) = std::fs::remove_file(&self.0) {
                if e.raw_os_error() != Some(32) || start.elapsed().as_secs() >= 30 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }

    /// Runs `action` again while another program has the file open, such as an antivirus that scans a new exe.
    fn once_free<T>(mut action: impl FnMut() -> std::io::Result<T>) -> T {
        const ERROR_SHARING_VIOLATION: i32 = 32;
        let start = std::time::Instant::now();
        loop {
            match action() {
                Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) && start.elapsed().as_secs() < 30 => {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                done => return done.unwrap(),
            }
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_no_bad_signature() {
        use std::os::windows::fs::OpenOptionsExt;
        let f = std::env::temp_dir().join(format!("rtaskmgr-sig-{}.exe", std::process::id()));
        let _cleanup = TempFile(f.clone());
        std::fs::copy(std::env::current_exe().unwrap(), &f).unwrap();
        let path = f.display().to_string();
        assert_eq!(verify(&path), Sig::Unsigned);
        let held = once_free(|| std::fs::OpenOptions::new().read(true).share_mode(0).open(&f));
        assert_eq!(verify(&path), Sig::Unknown, "in use by another program");
        drop(held);
        once_free(|| std::fs::remove_file(&f));
        assert_eq!(verify(&path), Sig::Unknown, "gone");
        assert_eq!(verdict(0x80070005), Sig::Unknown);
        // changed after signing, not trusted, expired
        assert_eq!([0x80096010, 0x800B0109, 0x800B0101].map(verdict), [Sig::Invalid; 3]);
    }

    #[test]
    fn missing_means_not_found_only() {
        assert!(file_missing(r"C:\no\such\file.exe"));
        assert!(!file_missing(r"C:\Windows\System32\cmd.exe"));
        assert!(!file_missing(r"C:\Windows\System32\..\System32\cmd.exe")); // путь с «..» (как у Git bash)
        assert!(!file_missing("")); // пустой путь — «неизвестно», а не «удалён»
    }

    #[test]
    fn real_signature_check_runs() {
        // cmd.exe лежит в каталоге Windows (подпись каталожная) — главное, что вызов не падает и даёт определённый ответ
        let s = verify(r"C:\Windows\System32\cmd.exe");
        assert!(matches!(s, Sig::Signed | Sig::Microsoft | Sig::Unsigned | Sig::Invalid | Sig::Unknown));
        // несуществующий файл не должен считаться подписанным
        assert!(!matches!(verify(r"C:\no\such\file.exe"), Sig::Signed | Sig::Microsoft));
        // Настоящий файл Microsoft со встроенной Authenticode-подписью должен распознаваться как Sig::Microsoft.
        for p in [r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", r"C:\Program Files\PowerShell\7\pwsh.exe"] {
            if std::path::Path::new(p).is_file() {
                assert_eq!(verify(p), Sig::Microsoft, "{p}");
            }
        }
    }

    #[test]
    fn windows_prefix_requires_separator() {
        let r = assess(&facts("svchost.exe", r"C:\Windows.old\svchost.exe", Some("services.exe"), true, Sig::Unsigned));
        assert_eq!(sev(&r), 3);
        let r2 = assess(&facts("lsass.exe", r"C:\Windows2\lsass.exe", Some("wininit.exe"), true, Sig::Unsigned));
        assert_eq!(sev(&r2), 3);
        let trailing = Facts { name: "svchost.exe", exe: Some(r"C:\Windows\System32\svchost.exe"), parent: Some("services.exe"), exists: true, sig: Sig::Unknown, windir: r"C:\Windows\", progfiles: r"C:\Program Files", is_self: false };
        assert!(assess(&trailing).is_empty());
    }

    #[test]
    fn microsoft_signed_tools_in_downloads_or_temp_are_clean_while_unsigned_and_spoofed_stay_flagged() {
        // Sysinternals RAMMap (64-bit / ARM64) downloaded to Downloads or extracted to Temp with valid Microsoft sig.
        for exe in [
            r"C:\Users\me\Downloads\RAMMap\RAMMap64a.exe",
            r"C:\Users\me\Downloads\RAMMap64.exe",
            r"C:\Users\me\AppData\Local\Temp\RAMMap64a.exe",
            r"C:\Users\me\Desktop\RAMMap64a.exe",
        ] {
            let r = assess(&facts("RAMMap64a.exe", exe, Some("explorer.exe"), true, Sig::Microsoft));
            assert!(r.is_empty(), "expected clean for verified MS tool at {exe}: {r:?}");
        }
        // Unsigned or invalidly signed binary with the same name in Downloads/Temp still triggers Medium.
        for sig in [Sig::Unsigned, Sig::Invalid] {
            assert_eq!(sev(&assess(&facts("RAMMap64a.exe", r"C:\Users\me\Downloads\RAMMap64a.exe", None, true, sig))), 2);
            assert_eq!(sev(&assess(&facts("RAMMap64a.exe", r"C:\Users\me\AppData\Local\Temp\RAMMap64a.exe", None, true, sig))), 2);
        }
        // Even a Microsoft-signed binary stays flagged if running from Recycle Bin, masquerading, or deleted from disk.
        assert_eq!(sev(&assess(&facts("RAMMap64a.exe", r"C:\$Recycle.Bin\S-1-5-21\RAMMap64a.exe", None, true, Sig::Microsoft))), 2);
        assert_eq!(sev(&assess(&facts("svchost.exe", r"C:\Users\me\Downloads\svchost.exe", None, true, Sig::Microsoft))), 3);
        assert_eq!(sev(&assess(&facts("RAMMap64a.exe", r"C:\Users\me\Downloads\RAMMap64a.exe", None, false, Sig::Microsoft))), 3);
    }

    #[test]
    fn signer_verdict_distinguishes_official_microsoft_from_third_party_and_errors() {
        assert_eq!(verdict_with_signer(0, Some("Microsoft Corporation")), Sig::Microsoft);
        assert_eq!(verdict_with_signer(0, Some("Microsoft Windows Publisher")), Sig::Microsoft);
        assert_eq!(verdict_with_signer(0, Some("Microsoft 3rd Party Application Component")), Sig::Signed);
        assert_eq!(verdict_with_signer(0, Some("Some Other Vendor")), Sig::Signed);
        assert_eq!(verdict_with_signer(0, None), Sig::Signed);
        // Non-zero WinVerifyTrust codes never become trusted even if a signer name were present.
        assert_eq!(verdict_with_signer(0x800B0100, Some("Microsoft Corporation")), Sig::Unsigned);
        assert_eq!(verdict_with_signer(0x80096010, Some("Microsoft Corporation")), Sig::Invalid);
    }

    #[test]
    fn winrust_processes_in_program_files_and_self_are_clean_while_temp_decoys_stay_flagged() {
        for (name, exe) in [
            ("topbar.exe", r"C:\Program Files\topbar\topbar.exe"),
            ("topbar.exe", r"C:\Program Files\topbar\topbar.exe.old1"),
            ("rust-explorer.exe", r"C:\Program Files\rust-explorer\rust-explorer.exe"),
            ("rs-shell.exe", r"C:\Program Files\rust-explorer\rs-shell.exe"),
            ("rtaskmgr-win32.exe", r"C:\Program Files\rtaskmgr\rtaskmgr-win32.exe"),
            ("rust-settings.exe", r"C:\Program Files\rust-settings\rust-settings.exe"),
            ("wintools.exe", r"C:\Program Files\wintools\wintools.exe"),
            ("rs.exe", r"C:\Program Files\rs-search\rs.exe"),
        ] {
            let r = assess(&facts(name, exe, Some("explorer.exe"), true, Sig::Unsigned));
            assert!(r.is_empty(), "expected clean for installed WinRust binary {exe}: {r:?}");
        }
        // Broken signature or deleted file on a WinRust path still flags.
        assert_eq!(sev(&assess(&facts("topbar.exe", r"C:\Program Files\topbar\topbar.exe", None, true, Sig::Invalid))), 2);
        assert_eq!(sev(&assess(&facts("topbar.exe", r"C:\Program Files\topbar\topbar.exe", None, false, Sig::Unsigned))), 3);

        // Current rtaskmgr process itself is clean even when run outside Program Files (e.g. dev build),
        // unless it is in a risky directory or has an invalid signature.
        let self_dev = Facts { is_self: true, ..facts("rtaskmgr-win32.exe", r"C:\dev\WinRust\target\release\rtaskmgr-win32.exe", None, true, Sig::Unsigned) };
        assert!(assess(&self_dev).is_empty());
        let self_temp = Facts { is_self: true, ..facts("rtaskmgr-win32.exe", r"C:\Users\me\AppData\Local\Temp\rtaskmgr-win32.exe", None, true, Sig::Unsigned) };
        assert_eq!(sev(&assess(&self_temp)), 2);

        // Security guard: unsigned decoys named after WinRust binaries outside protected Program Files stay flagged!
        for exe in [
            r"C:\Users\me\AppData\Local\Temp\topbar.exe",
            r"C:\Users\me\Downloads\rust-explorer.exe",
            r"C:\Users\me\Downloads\rtaskmgr-win32.exe",
        ] {
            assert_eq!(sev(&assess(&facts("topbar.exe", exe, None, true, Sig::Unsigned))), 2, "{exe}");
        }
        for exe in [
            r"C:\Tools\topbar.exe",
            r"D:\Program Files\topbar\topbar.exe",
            r"C:\Program Files\topbar\evil.exe",
            r"C:\Program Files\Evil\topbar.exe",
            r"C:\Program Files\topbar\..\Evil\topbar.exe",
        ] {
            assert_eq!(sev(&assess(&facts("topbar.exe", exe, None, true, Sig::Unsigned))), 1, "{exe}");
        }
    }
}
