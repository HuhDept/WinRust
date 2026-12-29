//! Shortcut (`SLDF_RUNAS_USER`) detection and shell launch dispatch for `rust-explorer` (#3106).

use crate::*;
use std::io::Read;

/// MS-SHLLINK `ShellLinkHeader.HeaderSize` (76 bytes).
const SHELL_LINK_HEADER_SIZE: u32 = 0x0000_004C;
/// MS-SHLLINK `ShellLinkHeader.LinkCLSID` (`{00021401-0000-0000-C000-000000000046}`).
const SHELL_LINK_CLSID: [u8; 16] = [
    0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
];
/// `SHELL_LINK_DATA_FLAGS::SLDF_RUNAS_USER` ("Run as administrator" in Shortcut → Advanced).
pub(crate) const SLDF_RUNAS_USER: u32 = 0x0000_2000;

/// True when `path` has the `.lnk` shortcut extension (ASCII case-insensitive).
pub(crate) fn is_lnk(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
}

/// True when `path` is a Windows batch script (`.bat` or `.cmd`, ASCII case-insensitive).
pub(crate) fn is_batch_script(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd"))
}

/// Quotes a literal filesystem path for `cmd.exe` with `/V:OFF`: filenames cannot contain `"`,
/// so only `%` needs escaping outside quotes as `"^%"` to prevent environment variable expansion.
pub(crate) fn cmd_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('%', "\"^%\""))
}

/// Strips `\\?\` / `\\?\UNC\` verbatim prefixes from drive and UNC paths before handing them to
/// `ShellExecuteExW` or `cmd.exe` (which reject verbatim paths), while preserving device/volume GUID paths.
pub(crate) fn normalize_shell_path(path: &Path) -> PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let units: Vec<u16> = path.as_os_str().encode_wide().collect();
    const VERBATIM: [u16; 4] = [b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];
    if !units.starts_with(&VERBATIM) {
        return path.to_path_buf();
    }
    let rest = &units[4..];
    let eq_ascii = |u: u16, b: u8| u <= 0x7F && (u as u8).eq_ignore_ascii_case(&b);
    if rest.len() >= 4
        && eq_ascii(rest[0], b'u')
        && eq_ascii(rest[1], b'n')
        && eq_ascii(rest[2], b'c')
        && rest[3] == b'\\' as u16
    {
        let mut unc = Vec::with_capacity(rest.len() - 2);
        unc.push(b'\\' as u16);
        unc.push(b'\\' as u16);
        unc.extend_from_slice(&rest[4..]);
        return PathBuf::from(std::ffi::OsString::from_wide(&unc));
    }
    if rest.len() >= 2 && rest[0] <= 0x7F && (rest[0] as u8).is_ascii_alphabetic() && rest[1] == b':' as u16 {
        return PathBuf::from(std::ffi::OsString::from_wide(rest));
    }
    path.to_path_buf()
}

/// True when `bytes` begins with a valid 76-byte MS-SHLLINK header whose `LinkFlags` has `SLDF_RUNAS_USER` set.
pub(crate) fn has_runas_flag(bytes: &[u8]) -> bool {
    if bytes.len() < SHELL_LINK_HEADER_SIZE as usize { return false; }
    let header_size = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if header_size != SHELL_LINK_HEADER_SIZE || bytes[4..20] != SHELL_LINK_CLSID { return false; }
    let flags = u32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    flags & SLDF_RUNAS_USER != 0
}

/// True when `path` is a `.lnk` file marked "Run as administrator" (`SLDF_RUNAS_USER`).
pub(crate) fn link_runas(path: &Path) -> bool {
    if !is_lnk(path) { return false; }
    let Ok(mut file) = exact::File::open(path) else { return false };
    let mut header = [0u8; SHELL_LINK_HEADER_SIZE as usize];
    file.read_exact(&mut header).is_ok() && has_runas_flag(&header)
}

/// How activating a file or `.lnk` shortcut should be dispatched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OpenPlan {
    /// Normal shortcut pointing to a directory: navigate inside rust-explorer / desktop folder handler (#2455).
    Folder(PathBuf),
    /// Shortcut with `SLDF_RUNAS_USER`: run through the Shell's runas verb so UAC elevation
    /// and the shortcut's working directory, arguments, and window state are preserved (never explicit `"open"`).
    RunAs,
    /// Regular file or normal shortcut: `"open"` first (avoids Media Player's COM `"play"` default verb),
    /// falling back to the default verb when `"open"` is unavailable.
    Open,
}

/// Pure launch decision for `shell_open`.
pub(crate) fn plan_open(is_lnk: bool, run_as_admin: bool, folder_target: Option<PathBuf>) -> OpenPlan {
    if is_lnk && run_as_admin {
        OpenPlan::RunAs
    } else if is_lnk {
        match folder_target {
            Some(dir) => OpenPlan::Folder(dir),
            None => OpenPlan::Open,
        }
    } else {
        OpenPlan::Open
    }
}

/// Pure Shell verb strategy for launching a file or shortcut (with or without dropped-file arguments).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShellVerbPlan {
    /// Request the explicit runas verb for an administrator shortcut.
    LinkRunAs,
    /// Try explicit `"open"` first, falling back to `NULL` only when `try_fallback_after_ex` allows it.
    OpenThenDefault,
}

pub(crate) fn plan_shell_verb(is_lnk: bool, run_as_admin: bool) -> ShellVerbPlan {
    if is_lnk && run_as_admin { ShellVerbPlan::LinkRunAs } else { ShellVerbPlan::OpenThenDefault }
}

/// Flags for probing `"open"` before falling back to the default verb on a short-lived worker thread:
/// `SEE_MASK_NOASYNC` waits for launch completion before the thread exits, and `SEE_MASK_FLAG_NO_UI`
/// suppresses premature error or OpenWith UI when the file type only defines a default verb.
pub(crate) const fn open_probe_flags() -> u32 {
    SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI
}

/// RAII guard that pairs `CoInitializeEx(COINIT_APARTMENTTHREADED)` with `CoUninitialize` on worker exit.
pub(crate) struct ComGuard(bool);

impl ComGuard {
    pub(crate) unsafe fn init_sta() -> Self {
        Self(unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 { unsafe { windows::Win32::System::Com::CoUninitialize(); } }
    }
}

/// Flags for the final default-verb (`lpVerb = NULL`) launch on a short-lived worker thread.
/// Uses `SEE_MASK_INVOKEIDLIST` when no explicit parameters are passed so shell-namespace and DelegateExecute
/// handlers resolve identically to Explorer double-clicks.
pub(crate) const fn default_verb_flags(has_params: bool) -> u32 {
    if has_params { SEE_MASK_NOASYNC } else { SEE_MASK_INVOKEIDLIST | SEE_MASK_NOASYNC }
}

/// Metadata read from a `.lnk` shortcut for elevated launch planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkLaunchInfo {
    pub(crate) target: PathBuf,
    pub(crate) working_dir: Option<PathBuf>,
    pub(crate) args: Option<String>,
}

fn read_link_info(lnk: &Path) -> Option<LinkLaunchInfo> {
    use windows::{
        core::{Interface, PCWSTR},
        Win32::{
            System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ},
            UI::Shell::{IShellLinkW, ShellLink},
        },
    };
    if !is_lnk(lnk) { return None; }
    let trim_wide = |buf: &[u16]| {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..n])
    };
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(PCWSTR(w(&lnk.to_string_lossy()).as_ptr()), STGM_READ).ok()?;
        let mut target_buf = [0u16; 1024];
        link.GetPath(&mut target_buf, ptr::null_mut(), 0).ok()?;
        let target_str = trim_wide(&target_buf);
        if target_str.is_empty() { return None; }

        let mut dir_buf = [0u16; 1024];
        let working_dir = link.GetWorkingDirectory(&mut dir_buf).ok()
            .map(|_| trim_wide(&dir_buf))
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);

        let mut args_buf = [0u16; 2048];
        let args = link.GetArguments(&mut args_buf).ok()
            .map(|_| trim_wide(&args_buf))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        Some(LinkLaunchInfo { target: PathBuf::from(target_str), working_dir, args })
    }
}

/// Resolved elevated `ShellExecuteExW(lpVerb = "runas")` launch parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdminLaunchPlan {
    pub(crate) file: PathBuf,
    pub(crate) params: Option<String>,
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) invoke_id_list: bool,
}

/// Builds `cmd.exe` arguments that `pushd` into `cwd` (handling UAC's forced `System32` directory
/// and UNC shares) before calling `script` with optional `params`.
pub(crate) fn batch_cmd_args(script: &Path, cwd: Option<&Path>, params: Option<&str>) -> String {
    let mut call = format!("call {}", cmd_quote(&script.to_string_lossy()));
    if let Some(p) = params.map(str::trim).filter(|s| !s.is_empty()) {
        call.push(' ');
        call.push_str(p);
    }
    match cwd.filter(|d| !d.as_os_str().is_empty()) {
        Some(dir) => format!("/V:OFF /C \"pushd {} && {call}\"", cmd_quote(&dir.to_string_lossy())),
        None => format!("/V:OFF /C \"{call}\""),
    }
}

fn non_empty_path(path: Option<&Path>) -> Option<PathBuf> {
    path.filter(|d| !d.as_os_str().is_empty()).map(normalize_shell_path)
}

fn join_params(first: Option<&str>, second: Option<&str>) -> Option<String> {
    let a = first.map(str::trim).filter(|s| !s.is_empty());
    let b = second.map(str::trim).filter(|s| !s.is_empty());
    match (a, b) {
        (Some(a), Some(b)) => Some(format!("{a} {b}")),
        (Some(a), None) => Some(a.to_string()),
        (None, Some(b)) => Some(b.to_string()),
        (None, None) => None,
    }
}

/// Pure launch planner for elevated execution (`run_admin` / `run_admin_in`).
/// Elevated `System32\cmd.exe` ignores `lpDirectory` under UAC and starts in `System32`,
/// so `.bat`/`.cmd` scripts (directly or via `.lnk`) go through `cmd.exe` with explicit `pushd`.
pub(crate) fn plan_admin_launch(
    path: &Path,
    params: Option<&str>,
    cwd: Option<&Path>,
    link_info: Option<&LinkLaunchInfo>,
    cmd_exe: &Path,
) -> AdminLaunchPlan {
    let norm_path = normalize_shell_path(path);
    let norm_cwd = non_empty_path(cwd);

    if is_lnk(&norm_path) {
        if let Some(info) = link_info {
            let norm_target = normalize_shell_path(&info.target);
            if is_batch_script(&norm_target) {
                let effective_cwd = non_empty_path(info.working_dir.as_deref())
                    .or_else(|| non_empty_path(norm_target.parent()))
                    .or(norm_cwd);
                let effective_params = join_params(info.args.as_deref(), params);
                return AdminLaunchPlan {
                    file: cmd_exe.to_path_buf(),
                    params: Some(batch_cmd_args(&norm_target, effective_cwd.as_deref(), effective_params.as_deref())),
                    cwd: effective_cwd,
                    invoke_id_list: false,
                };
            }
        }
        return AdminLaunchPlan {
            file: norm_path,
            params: join_params(params, None),
            cwd: norm_cwd,
            invoke_id_list: true,
        };
    }

    if is_batch_script(&norm_path) {
        let effective_cwd = norm_cwd.or_else(|| non_empty_path(norm_path.parent()));
        return AdminLaunchPlan {
            file: cmd_exe.to_path_buf(),
            params: Some(batch_cmd_args(&norm_path, effective_cwd.as_deref(), params)),
            cwd: effective_cwd,
            invoke_id_list: false,
        };
    }

    AdminLaunchPlan {
        file: norm_path,
        params: join_params(params, None),
        cwd: norm_cwd,
        invoke_id_list: false,
    }
}

/// Keep the shortcut intact for its arguments and working directory. Wait for
/// dispatch on short-lived STA workers and never retry a denied UAC prompt.
pub(crate) fn run_admin(hw: HWND, path: &Path, params: Option<&str>) {
    run_admin_in(hw, path, params, path.parent());
}

pub(crate) fn run_admin_in(hw: HWND, path: &Path, params: Option<&str>, cwd: Option<&Path>) {
    use windows_sys::Win32::UI::Shell::{SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC, SEE_MASK_FLAG_NO_UI};
    use std::os::windows::ffi::OsStrExt;
    let link_info = is_lnk(path).then(|| read_link_info(path)).flatten();
    let cmd_exe = PathBuf::from(winrust_common::launch::system_program("cmd.exe"));
    let plan = plan_admin_launch(path, params, cwd, link_info.as_ref(), &cmd_exe);
    let wide = |p: &Path| p.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
    let file = wide(&plan.file);
    let dir = plan.cwd.as_deref().filter(|d| !d.as_os_str().is_empty()).map(wide);
    let args = plan.params.as_deref().filter(|s| !s.is_empty()).map(w);
    let verb = w("runas");
    unsafe {
        let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
        sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | if plan.invoke_id_list { SEE_MASK_INVOKEIDLIST } else { 0 };
        sei.hwnd = hw;
        sei.lpVerb = verb.as_ptr();
        sei.lpFile = file.as_ptr();
        sei.lpParameters = args.as_ref().map_or(ptr::null(), |s| s.as_ptr());
        sei.lpDirectory = dir.as_ref().map_or(ptr::null(), |s| s.as_ptr());
        sei.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut sei) == 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() != Some(windows_sys::Win32::Foundation::ERROR_CANCELLED as i32) {
                warn(hw, &error.to_string());
            }
        }
    }
}

/// Whether to fall back after `ShellExecuteExW` returned `ok`, with the thread's last `error`.
pub(crate) fn try_fallback_after_ex(ok: bool, error: u32) -> bool {
    !ok && error != windows_sys::Win32::Foundation::ERROR_CANCELLED // declined UAC prompt: no means no
}

unsafe fn exec_verb(hw: HWND, verb: Option<&[u16]>, file: &[u16], params_ptr: *const u16, dir_ptr: *const u16, flags: u32) -> (bool, u32) {
    unsafe {
        let mut sei: SHELLEXECUTEINFOW = std::mem::zeroed();
        sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = flags;
        sei.hwnd = hw;
        sei.lpVerb = verb.map_or(ptr::null(), |v| v.as_ptr());
        sei.lpFile = file.as_ptr();
        sei.lpParameters = params_ptr;
        sei.lpDirectory = dir_ptr;
        sei.nShow = SW_SHOWNORMAL;
        let ok = ShellExecuteExW(&mut sei) != 0;
        let err = if ok { 0 } else { windows_sys::Win32::Foundation::GetLastError() };
        (ok, err)
    }
}

/// Executes `path` via the Windows Shell on the caller's thread.
/// Uses `ShellExecuteExW` with `SEE_MASK_NOASYNC` so launches on short-lived worker threads finish
/// before the thread exits. `.lnk` shortcuts with `SLDF_RUNAS_USER` go through `run_admin`.
pub(crate) unsafe fn shell_execute_path(hw: HWND, path: &Path, params: Option<&str>, run_as_admin: bool) {
    // like Explorer: the program starts in the file's folder (games look for files next to it)
    let norm = normalize_shell_path(path);
    let file = w(&norm.to_string_lossy());
    let dir = crate::desk_sys::launch_dir(&norm);
    let dir_ptr = dir.as_ref().map_or(ptr::null(), |d| d.as_ptr());
    let params_w = params.filter(|s| !s.is_empty()).map(w);
    let params_ptr = params_w.as_ref().map_or(ptr::null(), |p| p.as_ptr());
    unsafe {
        match plan_shell_verb(is_lnk(&norm), run_as_admin) {
            ShellVerbPlan::LinkRunAs => run_admin(hw, &norm, params),
            ShellVerbPlan::OpenThenDefault => {
                let open = w("open");
                let (ok, err) = exec_verb(hw, Some(&open), &file, params_ptr, dir_ptr, open_probe_flags());
                if try_fallback_after_ex(ok, err) {
                    // a type that has no "open" verb keeps the default one
                    let _ = exec_verb(hw, None, &file, params_ptr, dir_ptr, default_verb_flags(params_w.is_some()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn test_dir(tag: &str) -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let d = env::temp_dir().join(format!("rx-open-{tag}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn save_com_shortcut(lnk: &Path, target: &Path, run_as_admin: bool) {
        use windows::Win32::{
            System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile},
            UI::Shell::{IShellLinkDataList, IShellLinkW, SLDF_RUNAS_USER as WIN_SLDF_RUNAS_USER, ShellLink},
        };
        use windows::core::{Interface, PCWSTR};
        assert_eq!(SLDF_RUNAS_USER, WIN_SLDF_RUNAS_USER.0 as u32);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            let tgt = w(&target.to_string_lossy());
            link.SetPath(PCWSTR(tgt.as_ptr())).unwrap();
            if run_as_admin {
                let data: IShellLinkDataList = link.cast().unwrap();
                let flags = data.GetFlags().unwrap();
                data.SetFlags(flags | SLDF_RUNAS_USER).unwrap();
            }
            let out = w(&lnk.to_string_lossy());
            link.cast::<IPersistFile>().unwrap().Save(PCWSTR(out.as_ptr()), true).unwrap();
        }
    }

    #[test]
    fn a_declined_uac_prompt_is_not_asked_again() {
        use windows_sys::Win32::Foundation::{ERROR_CANCELLED, ERROR_NO_ASSOCIATION};
        assert!(!try_fallback_after_ex(false, ERROR_CANCELLED)); // the user said no
        assert!(try_fallback_after_ex(false, ERROR_NO_ASSOCIATION)); // the type has no "open"
        assert!(!try_fallback_after_ex(true, ERROR_NO_ASSOCIATION)); // it started
    }

    #[test]
    fn worker_shell_execute_flags_wait_for_async_completion() {
        assert_ne!(open_probe_flags() & SEE_MASK_NOASYNC, 0);
        assert_ne!(open_probe_flags() & SEE_MASK_FLAG_NO_UI, 0);
        assert_ne!(default_verb_flags(false) & SEE_MASK_NOASYNC, 0);
        assert_ne!(default_verb_flags(false) & SEE_MASK_INVOKEIDLIST, 0);
        assert_eq!(default_verb_flags(false) & SEE_MASK_FLAG_NO_UI, 0);
        assert_ne!(default_verb_flags(true) & SEE_MASK_NOASYNC, 0);
        assert_eq!(default_verb_flags(true) & SEE_MASK_INVOKEIDLIST, 0);
    }

    #[test]
    fn header_parser_detects_runas_flag_and_rejects_malformed_inputs() {
        let mut hdr = [0u8; 76];
        hdr[0..4].copy_from_slice(&SHELL_LINK_HEADER_SIZE.to_le_bytes());
        hdr[4..20].copy_from_slice(&SHELL_LINK_CLSID);
        assert!(!has_runas_flag(&hdr));

        hdr[20..24].copy_from_slice(&SLDF_RUNAS_USER.to_le_bytes());
        assert!(has_runas_flag(&hdr));

        // Other LinkFlags combined with SLDF_RUNAS_USER
        hdr[20..24].copy_from_slice(&(0x0000_00ABu32 | SLDF_RUNAS_USER).to_le_bytes());
        assert!(has_runas_flag(&hdr));

        // Truncated header
        assert!(!has_runas_flag(&hdr[..75]));
        assert!(!has_runas_flag(&hdr[..24]));
        assert!(!has_runas_flag(&[]));

        // Wrong header size
        let mut bad_size = hdr;
        bad_size[0..4].copy_from_slice(&0x4Du32.to_le_bytes());
        assert!(!has_runas_flag(&bad_size));

        // Wrong CLSID
        let mut bad_clsid = hdr;
        bad_clsid[4] ^= 0xFF;
        assert!(!has_runas_flag(&bad_clsid));
    }

    #[test]
    fn real_com_shortcuts_report_runas_flag_accurately() {
        let dir = test_dir("com-lnk");
        let target = PathBuf::from(winrust_common::launch::system_program("cmd.exe"));
        let admin_lnk = dir.join("admin.lnk");
        let normal_lnk = dir.join("normal.LNK");
        let plain_txt = dir.join("not-a-link.txt");
        let corrupt_lnk = dir.join("corrupt.lnk");
        let truncated_lnk = dir.join("truncated.lnk");

        let folder_target = dir.join("subdir");
        fs::create_dir(&folder_target).unwrap();
        let folder_lnk = dir.join("folder.lnk");

        save_com_shortcut(&admin_lnk, &target, true);
        save_com_shortcut(&normal_lnk, &target, false);
        save_com_shortcut(&folder_lnk, &folder_target, false);
        fs::write(&plain_txt, fs::read(&admin_lnk).unwrap()).unwrap();
        fs::write(&corrupt_lnk, b"not a real shell link header at all").unwrap();
        fs::write(&truncated_lnk, &fs::read(&admin_lnk).unwrap()[..32]).unwrap();

        assert!(link_runas(&admin_lnk), "shortcut with IShellLinkDataList SLDF_RUNAS_USER must be detected");
        assert!(!link_runas(&normal_lnk), "normal shortcut must not be flagged as run-as-admin");
        assert!(!link_runas(&folder_lnk), "normal folder shortcut must not be flagged as run-as-admin");
        assert!(!link_runas(&plain_txt), "non-.lnk extension must never be treated as a shortcut");
        assert!(!link_runas(&corrupt_lnk), "malformed .lnk must return false");
        assert!(!link_runas(&truncated_lnk), "truncated .lnk must return false");
        assert!(!link_runas(&dir.join("missing.lnk")), "missing .lnk must return false");

        // End-to-end decision check on the real COM shortcuts
        let resolved_folder = link_path(&folder_lnk).filter(|t| t.is_dir());
        assert!(resolved_folder.is_some(), "folder shortcut must resolve to its target directory");
        assert_eq!(plan_open(is_lnk(&admin_lnk), link_runas(&admin_lnk), None), OpenPlan::RunAs);
        assert_eq!(plan_open(is_lnk(&folder_lnk), link_runas(&folder_lnk), resolved_folder.clone()), OpenPlan::Folder(resolved_folder.unwrap()));
        assert_eq!(plan_open(is_lnk(&normal_lnk), link_runas(&normal_lnk), link_path(&normal_lnk).filter(|t| t.is_dir())), OpenPlan::Open);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_plan_preserves_runas_folder_navigation_and_normal_launch() {
        let folder = PathBuf::from(r"C:\Projects");

        // .lnk with SLDF_RUNAS_USER always uses elevated RunAs launch (never explicit "open" or folder hijack)
        assert_eq!(plan_open(true, true, None), OpenPlan::RunAs);
        assert_eq!(plan_open(true, true, Some(folder.clone())), OpenPlan::RunAs);
        assert_eq!(plan_shell_verb(true, true), ShellVerbPlan::LinkRunAs);

        // Normal .lnk pointing to a folder navigates inside rust-explorer
        assert_eq!(plan_open(true, false, Some(folder.clone())), OpenPlan::Folder(folder));

        // Normal .lnk pointing to a file/app opens via normal shell flow
        assert_eq!(plan_open(true, false, None), OpenPlan::Open);
        assert_eq!(plan_shell_verb(true, false), ShellVerbPlan::OpenThenDefault);

        // Non-.lnk files always use normal shell flow regardless of flag inputs
        assert_eq!(plan_open(false, false, None), OpenPlan::Open);
        assert_eq!(plan_open(false, true, Some(PathBuf::from(r"C:\Dir"))), OpenPlan::Open);
        assert_eq!(plan_shell_verb(false, true), ShellVerbPlan::OpenThenDefault);
    }

    #[test]
    fn normalize_shell_path_strips_drive_and_unc_verbatim_prefixes_only() {
        assert_eq!(normalize_shell_path(Path::new(r"\\?\C:\Tools\run.bat")), PathBuf::from(r"C:\Tools\run.bat"));
        assert_eq!(normalize_shell_path(Path::new(r"\\?\UNC\nas\share\run.cmd")), PathBuf::from(r"\\nas\share\run.cmd"));
        assert_eq!(normalize_shell_path(Path::new(r"\\?\unc\nas\share")), PathBuf::from(r"\\nas\share"));
        assert_eq!(normalize_shell_path(Path::new(r"\\?\Volume{1234}\")), PathBuf::from(r"\\?\Volume{1234}\"));
        assert_eq!(normalize_shell_path(Path::new(r"\\?\usb#vid_1234")), PathBuf::from(r"\\?\usb#vid_1234"));
        assert_eq!(normalize_shell_path(Path::new(r"D:\Normal\script.bat")), PathBuf::from(r"D:\Normal\script.bat"));
    }

    #[test]
    fn batch_cmd_args_quotes_paths_escapes_percent_and_preserves_params() {
        let script = Path::new(r"C:\100% Tools & More\run (1).bat");
        let dir = Path::new(r"C:\100% Tools & More");
        assert_eq!(
            batch_cmd_args(script, Some(dir), None),
            r#"/V:OFF /C "pushd "C:\100"^%" Tools & More" && call "C:\100"^%" Tools & More\run (1).bat""#,
        );
        assert_eq!(
            batch_cmd_args(script, Some(dir), Some(r#""D:\a.txt" "D:\b.txt""#)),
            r#"/V:OFF /C "pushd "C:\100"^%" Tools & More" && call "C:\100"^%" Tools & More\run (1).bat" "D:\a.txt" "D:\b.txt""#,
        );
        assert_eq!(
            batch_cmd_args(Path::new(r"\\nas\share\install.cmd"), Some(Path::new(r"\\nas\share")), None),
            r#"/V:OFF /C "pushd "\\nas\share" && call "\\nas\share\install.cmd"""#,
        );
        assert_eq!(
            batch_cmd_args(Path::new("run.bat"), None, Some("--fast")),
            r#"/V:OFF /C "call "run.bat" --fast""#,
        );
    }

    #[test]
    fn plan_admin_launch_routes_batch_and_batch_shortcuts_through_cmd_with_pushd() {
        let cmd_exe = Path::new(r"C:\Windows\System32\cmd.exe");

        // Direct .bat with verbatim prefix
        let bat = plan_admin_launch(
            Path::new(r"\\?\D:\Apps\setup.BAT"),
            Some("--silent"),
            Some(Path::new(r"\\?\D:\Apps")),
            None,
            cmd_exe,
        );
        assert_eq!(bat.file, cmd_exe);
        assert_eq!(bat.cwd, Some(PathBuf::from(r"D:\Apps")));
        assert!(!bat.invoke_id_list);
        assert_eq!(
            bat.params.as_deref(),
            Some(r#"/V:OFF /C "pushd "D:\Apps" && call "D:\Apps\setup.BAT" --silent""#),
        );

        // .lnk targeting .cmd honors shortcut working dir and merges shortcut + caller args
        let lnk_info = LinkLaunchInfo {
            target: PathBuf::from(r"D:\Scripts\deploy.cmd"),
            working_dir: Some(PathBuf::from(r"D:\WorkDir")),
            args: Some("/v".into()),
        };
        let bat_lnk = plan_admin_launch(
            Path::new(r"C:\Users\me\Desktop\Deploy.lnk"),
            Some(r#""D:\pkg.zip""#),
            Some(Path::new(r"C:\Users\me\Desktop")),
            Some(&lnk_info),
            cmd_exe,
        );
        assert_eq!(bat_lnk.file, cmd_exe);
        assert_eq!(bat_lnk.cwd, Some(PathBuf::from(r"D:\WorkDir")));
        assert!(!bat_lnk.invoke_id_list);
        assert_eq!(
            bat_lnk.params.as_deref(),
            Some(r#"/V:OFF /C "pushd "D:\WorkDir" && call "D:\Scripts\deploy.cmd" /v "D:\pkg.zip"""#),
        );

        // .lnk targeting .exe stays direct with SEE_MASK_INVOKEIDLIST enabled
        let exe_info = LinkLaunchInfo {
            target: PathBuf::from(r"C:\Program Files\App\app.exe"),
            working_dir: None,
            args: None,
        };
        let exe_lnk = plan_admin_launch(
            Path::new(r"C:\Users\me\Desktop\App.lnk"),
            None,
            Some(Path::new(r"C:\Users\me\Desktop")),
            Some(&exe_info),
            cmd_exe,
        );
        assert_eq!(exe_lnk.file, PathBuf::from(r"C:\Users\me\Desktop\App.lnk"));
        assert!(exe_lnk.invoke_id_list);
        assert_eq!(exe_lnk.params, None);

        // Regular .exe stays direct without SEE_MASK_INVOKEIDLIST
        let exe = plan_admin_launch(
            Path::new(r"C:\Tools\tool.exe"),
            Some("-a"),
            Some(Path::new(r"C:\Tools")),
            None,
            cmd_exe,
        );
        assert_eq!(exe.file, PathBuf::from(r"C:\Tools\tool.exe"));
        assert_eq!(exe.params.as_deref(), Some("-a"));
        assert_eq!(exe.cwd, Some(PathBuf::from(r"C:\Tools")));
        assert!(!exe.invoke_id_list);
    }
}
