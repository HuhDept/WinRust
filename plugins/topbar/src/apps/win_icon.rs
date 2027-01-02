use super::*;

/// Whether a window's AppUserModelID names an app of its own rather than the program that runs it: an installed web
/// app (a Chrome PWA runs in chrome.exe) or a profile of one app. Its button then shows that app's icon, not the exe's
/// (#684). Pure, tested.
pub(super) fn own_app_id(win_aumid: &str, proc_aumid: &str) -> bool {
    !win_aumid.is_empty() && !win_aumid.eq_ignore_ascii_case(proc_aumid)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MissingAumidIconFallback {
    WindowIconFirst,
    Default,
}

fn is_crockford_base32(b: u8) -> bool {
    matches!(b.to_ascii_lowercase(), b'0'..=b'9' | b'a'..=b'h' | b'j'..=b'k' | b'm'..=b'n' | b'p'..=b't' | b'v'..=b'z')
}

/// Package family name (`<name>_<publisherId>`) of an MSIX AppUserModelID (`<family>!<app>`).
/// Follows the Windows PFN format (`name`: 3..=50 `[A-Za-z0-9.-]`, no leading/trailing `.` or `..`;
/// `publisherId`: 13 Crockford Base32 chars). Returns None for empty strings and non-MSIX desktop IDs.
pub(super) fn aumid_package_family(aumid: &str) -> Option<&str> {
    let (family, app) = aumid.trim().split_once('!')?;
    if app.trim().is_empty() || app.contains(['\\', '/', '\0']) {
        return None;
    }
    let (name, publisher) = family.split_once('_')?;
    let valid_name = (3..=50).contains(&name.len())
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains("..")
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    let valid_publisher = publisher.len() == 13 && publisher.bytes().all(is_crockford_base32);
    (valid_name && valid_publisher).then_some(family)
}

/// Whether two AppUserModelIDs belong to different MSIX package families (ASCII case-insensitive).
pub(crate) fn different_package_family(win_aumid: &str, proc_aumid: &str) -> bool {
    matches!(
        (aumid_package_family(win_aumid), aumid_package_family(proc_aumid)),
        (Some(win_fam), Some(proc_fam)) if !win_fam.eq_ignore_ascii_case(proc_fam)
    )
}

/// Fallback order when `win_aumid` differs from `proc_aumid` and has no `shell:AppsFolder` icon.
pub(super) fn missing_aumid_icon_fallback(win_aumid: &str, proc_aumid: &str) -> MissingAumidIconFallback {
    if own_app_id(win_aumid, proc_aumid) && different_package_family(win_aumid, proc_aumid) {
        MissingAumidIconFallback::WindowIconFirst
    } else {
        MissingAumidIconFallback::Default
    }
}

/// Resolves the icon when a window names an app id distinct from its process: `AppsFolder` wins, and when a
/// cross-package hosted window has no `AppsFolder` icon, try explicit `WM_GETICON` before falling back to the host.
pub(super) fn own_app_icon<T: Copy>(
    win_aumid: &str,
    proc_aumid: &str,
    apps_folder: impl FnOnce() -> Option<T>,
    window_wm_icon: impl FnOnce() -> Option<T>,
) -> Option<T> {
    if !own_app_id(win_aumid, proc_aumid) {
        return None;
    }
    if let Some(ic) = apps_folder() {
        return Some(ic);
    }
    if missing_aumid_icon_fallback(win_aumid, proc_aumid) == MissingAumidIconFallback::WindowIconFirst {
        return window_wm_icon();
    }
    None
}

/// Whether `exe` is Windows' UWP frame host (`ApplicationFrameHost.exe`).
pub(crate) fn is_app_frame(exe: &str) -> bool {
    exe.ends_with(r"\applicationframehost.exe")
}

/// Apps run by a generic host (Store apps in ApplicationFrameHost, Java games in javaw, scripts in python...) would all
/// get the host's icon: those keep the window's own icon.
pub(crate) unsafe fn win_icon(w: HWND, aumid: &str) -> HICON {
    // A window that names its own icon (PKEY_AppUserModel_RelaunchIconResource, as Explorer's taskbar honours) keeps it:
    // two profiles of one app (Claude Desktop, browser profiles) then look apart, without a pin for each
    let res = win_relaunch_icon(w);
    if !res.is_empty() {
        let ic = cached_exe_icon(&format!("relaunch:{res}"), || relaunch_icon(&res, icon_load_px()));
        if !ic.is_null() {
            return ic;
        }
    }
    let exe = exe_of(w);
    let own = |w| {
        let i = icon_of(w);
        if i.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { i } // never a blank button (#91)
    };
    if is_app_frame(&exe) {
        // a Store app lives in ApplicationFrameHost: resolve its package icon before falling back to the window icon (#518)
        let ic = store_icon(w, aumid);
        if !ic.is_null() {
            return ic;
        }
    }
    if exe.is_empty() || is_host(&exe) {
        return own(w);
    }
    // A window that names an app of its own (an installed web app runs in its browser's exe, #684) is drawn by that
    // app's Start menu entry, as Explorer's taskbar does: the window's own icon is often just the browser's.
    // A cross-package hosted window without an AppsFolder entry (e.g. streamed Android apps, #5105) falls back to its
    // explicit WM_GETICON before the host package logo or exe icon.
    if !aumid.is_empty() {
        let mut pid = 0u32;
        GetWindowThreadProcessId(w, &mut pid);
        let proc_id = proc_aumid(pid);
        let ic = own_app_icon(
            aumid,
            &proc_id,
            || { let i = app_aumid_icon(aumid); (!i.is_null()).then_some(i) },
            || { let i = paint::wm_get_icon(w); (!i.is_null()).then_some(i) },
        );
        if let Some(ic) = ic {
            return ic;
        }
    }
    // A packaged app whose exe carries no icon of its own (WinUI apps: WhatsApp) would get the shell's blank
    // "application" picture: its logo is in the package, the shell draws it for the app id.
    if exe.contains(r"\windowsapps\") && windows_sys::Win32::UI::Shell::ExtractIconExW(wide(&exe).as_ptr(), -1, null_mut(), null_mut(), 0) == 0 {
        let mut pid = 0u32;
        GetWindowThreadProcessId(w, &mut pid);
        let ic = app_id_icon(pid);
        if !ic.is_null() {
            return ic;
        }
    }
    // the app id the window names picks its entry of the package: one exe can run several apps of it (ChatGPT and
    // Skydive are both ChatGPT.exe, #2072)
    if exe.to_lowercase().ends_with(r"\rust-explorer.exe") && winrust_common::icons::explorer_look() != 0 {
        let ic = cached_exe_icon(&format!("manager:{}", winrust_common::icons::explorer_look()), || super::icons::chosen_manager_icon(&exe));
        if !ic.is_null() {
            return ic;
        }
    }
    let exe_l = exe.to_lowercase();
    let key = if aumid.is_empty() { exe_l } else { format!("{exe_l}|{}", aumid.to_lowercase()) };
    let ic = cached_exe_icon(&key, || {
        let ic = msix_exe_icon(&exe, || aumid.to_string());
        if ic.is_null() { item_icon(&exe, icon_load_px()) } else { ic }
    });
    if ic.is_null() { own(w) } else { ic }
}

/// Inserts a loaded icon into `cache` without holding a `RefCell` borrow across `load()`,
/// destroying a duplicate value if a re-entrant call populated the same key first.
pub(super) fn cached_icon_with<V: Copy + PartialEq>(
    cache: &RefCell<HashMap<String, V>>,
    key: &str,
    load: impl FnOnce() -> V,
    is_null: impl Fn(V) -> bool,
    destroy: impl Fn(V),
) -> V {
    if let Some(v) = cache.borrow().get(key).copied() {
        return v;
    }
    let v = load();
    let mut m = cache.borrow_mut();
    if let Some(&existing) = m.get(key) {
        if !is_null(v) && existing != v {
            destroy(v);
        }
        existing
    } else {
        m.insert(key.to_string(), v);
        v
    }
}

unsafe fn cached_exe_icon(key: &str, load: impl FnOnce() -> HICON) -> HICON {
    EXE_ICONS.with(|c| cached_icon_with(c, key, load, |ic| ic.is_null(), |ic| { DestroyIcon(ic); }))
}

/// Cached AUMID icon lookup in `EXE_ICONS` with bounded retries on null so transient shell/startup failures
/// recover without hammering the shell forever, and without leaking an `HICON` on STA COM re-entrancy.
pub(super) unsafe fn cached_aumid_icon(key: &str, px: i32, load: impl FnOnce() -> HICON) -> HICON {
    if let Some(ic) = EXE_ICONS.with_borrow(|m| m.get(key).copied()) {
        return ic;
    }
    let fail_key = (key.to_string(), px);
    if AUMID_FAILS.with_borrow(|m| m.get(&fail_key).copied().unwrap_or(0)) >= MAX_AUMID_RETRIES {
        return null_mut();
    }
    let ic = load();
    if ic.is_null() {
        AUMID_FAILS.with_borrow_mut(|m| {
            if m.len() > 512 {
                m.clear();
            }
            let n = m.entry(fail_key).or_insert(0);
            *n = n.saturating_add(1);
        });
        return null_mut();
    }
    AUMID_FAILS.with_borrow_mut(|m| { m.remove(&fail_key); });
    EXE_ICONS.with_borrow_mut(|m| {
        if let Some(&existing) = m.get(key) {
            if existing != ic {
                DestroyIcon(ic);
            }
            existing
        } else {
            m.insert(key.to_string(), ic);
            ic
        }
    })
}

/// Picks the Store app id for an ApplicationFrameHost window: the CoreWindow's process id first,
/// falling back to the frame window's own AppUserModelID when CoreWindow is detached or suspended (#518).
pub(super) fn store_aumid<'a>(core_aumid: &'a str, win_aumid: &'a str) -> Option<&'a str> {
    if !core_aumid.is_empty() {
        Some(core_aumid)
    } else if !win_aumid.is_empty() {
        Some(win_aumid)
    } else {
        None
    }
}

pub(crate) unsafe fn store_frame_aumid(frame: HWND, aumid: &str) -> Option<String> {
    let mut frame_pid = 0u32;
    GetWindowThreadProcessId(frame, &mut frame_pid);
    let core = FindWindowExW(frame, null_mut(), wide("Windows.UI.Core.CoreWindow").as_ptr(), null());
    let core_id = if core.is_null() {
        String::new()
    } else {
        let mut pid = 0u32;
        GetWindowThreadProcessId(core, &mut pid);
        if pid != 0 && pid != frame_pid { proc_aumid(pid) } else { String::new() }
    };
    store_aumid(&core_id, aumid).map(str::to_string)
}

/// Icon of the Store app behind an ApplicationFrameHost window (cached by app id), null if it cannot be found.
unsafe fn store_icon(frame: HWND, aumid: &str) -> HICON {
    if !aumid.is_empty() {
        let ic = app_aumid_icon(aumid);
        if !ic.is_null() {
            return ic;
        }
    }
    store_frame_aumid(frame, "")
        .filter(|app| !app.eq_ignore_ascii_case(aumid))
        .map_or(null_mut(), |app| app_aumid_icon(&app))
}

/// Owned icon of the Store app behind an ApplicationFrameHost window at `px` pixels (for preview cards).
pub(crate) unsafe fn store_icon_at(frame: HWND, aumid: &str, px: i32) -> HICON {
    store_frame_aumid(frame, aumid).map_or(null_mut(), |app| item_icon(&format!(r"shell:AppsFolder\{app}"), px))
}

/// Icon of the packaged app that process `pid` runs (cached by app id), null if it is not one.
unsafe fn app_id_icon(pid: u32) -> HICON {
    let app = proc_aumid(pid);
    if app.is_empty() {
        return null_mut();
    }
    app_aumid_icon(&app)
}

/// Icon of the app a window's AppUserModelID names, from its Start menu entry, cached by id: null if the shell has none.
unsafe fn app_aumid_icon(aumid: &str) -> HICON {
    let px = icon_load_px();
    let key = format!("aumid:{}", aumid.to_lowercase());
    cached_aumid_icon(&key, px, || item_icon(&format!(r"shell:AppsFolder\{aumid}"), px))
}

pub(crate) use winrust_common::apps::proc_aumid;
