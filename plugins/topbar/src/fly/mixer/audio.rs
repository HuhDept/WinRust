//! Core Audio per-app session reading, volume and mute control for the Volume Mixer flyout.

use std::ptr::null;
use windows::{
    Win32::{
        Media::Audio::{
            AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl2,
            IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eRender,
        },
        System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree},
        UI::Shell::SHLoadIndirectString,
    },
    core::{Interface, PCWSTR},
};
use winrust_common::audio::{default_device, dev_id};

/// One app row in the Volume Mixer flyout (`id == 0` is System sounds; multi-process apps share one row via `pids`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::fly) struct MixerApp {
    pub id: u32,
    pub pids: Vec<u32>,
    pub name: String,
    pub exe: String,
    pub vol: i32,
    pub muted: bool,
}

#[derive(Clone, Debug)]
struct RawSession {
    pid: u32,
    active: bool,
    display: String,
    exe: String,
    vol: i32,
    muted: bool,
}

fn sessions_of(dev: Option<IMMDevice>) -> Vec<IAudioSessionControl2> {
    unsafe {
        let Some(mgr) = dev.and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).ok()) else { return vec![] };
        let Ok(list) = mgr.GetSessionEnumerator() else { return vec![] };
        (0..list.GetCount().unwrap_or(0))
            .filter_map(|i| list.GetSession(i).ok())
            .filter_map(|s| s.cast::<IAudioSessionControl2>().ok())
            .collect()
    }
}

/// Active render endpoints' sessions, default playback device first.
fn all_sessions() -> Vec<IAudioSessionControl2> {
    let default = default_device(false);
    let used = default.as_ref().and_then(dev_id);
    let mut out = sessions_of(default);
    unsafe {
        let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return out };
        let Ok(all) = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return out };
        for i in 0..all.GetCount().unwrap_or(0) {
            let Ok(dev) = all.Item(i) else { continue };
            if dev_id(&dev) != used {
                out.extend(sessions_of(Some(dev)));
            }
        }
    }
    out
}

fn process_image(pid: u32) -> Option<String> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn resolve_display_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with('@') {
        let src: Vec<u16> = trimmed.encode_utf16().chain([0]).collect();
        let mut out = [0u16; 256];
        if unsafe { SHLoadIndirectString(PCWSTR(src.as_ptr()), &mut out, None) }.is_ok() {
            let end = out.iter().position(|&c| c == 0).unwrap_or(out.len());
            let loaded = String::from_utf16_lossy(&out[..end]).trim().to_string();
            if !loaded.is_empty() && !loaded.starts_with('@') {
                return loaded;
            }
        }
        return String::new();
    }
    trimmed.to_string()
}

fn system_sounds_label() -> &'static str {
    t!(
        "Системные звуки",
        "System sounds",
        ja: "システム サウンド",
        pt: "Sons do sistema",
        zh: "系统声音",
        cs: "Systémové zvuky",
        es: "Sonidos del sistema",
        de: "Systemklänge",
        fr: "Sons système",
        tr: "Sistem sesleri",
        tw: "系統音效",
        ko: "시스템 소리",
        uk: "Системні звуки"
    )
}

fn friendly_name(pid: u32, display: &str, exe: &str) -> String {
    if pid == 0 {
        return system_sounds_label().to_string();
    }
    if !display.is_empty() {
        return display.to_string();
    }
    if !exe.is_empty() {
        if let Some(ver) = unsafe { crate::apps::version_strings(exe) }.into_iter().next() {
            return ver;
        }
        if let Some(stem) = std::path::Path::new(exe).file_stem().and_then(|s| s.to_str()) {
            if !stem.is_empty() {
                return stem.to_string();
            }
        }
    }
    format!("PID {pid}")
}

fn is_shared_host(exe: &str) -> bool {
    let file = exe.rsplit('\\').next().unwrap_or(exe);
    ["svchost.exe", "rundll32.exe", "dllhost.exe", "applicationframehost.exe", "wwahost.exe"]
        .iter()
        .any(|h| file.eq_ignore_ascii_case(h))
}

fn group_key(pid: u32, exe: &str) -> (u8, String) {
    if pid == 0 {
        (0, String::new())
    } else if !exe.is_empty() && !is_shared_host(exe) {
        (1, exe.to_lowercase())
    } else {
        (2, pid.to_string())
    }
}

fn merge_sessions(raw: Vec<RawSession>, name_of: impl Fn(u32, &str, &str) -> String) -> Vec<MixerApp> {
    let mut merged: Vec<((u8, String), bool, Vec<u32>, RawSession)> = Vec::new();
    for s in raw {
        let key = group_key(s.pid, &s.exe);
        if let Some((_, active, pids, cur)) = merged.iter_mut().find(|(k, ..)| *k == key) {
            if !pids.contains(&s.pid) {
                pids.push(s.pid);
            }
            if cur.display.is_empty() && !s.display.is_empty() {
                cur.display = s.display;
            }
            if cur.exe.is_empty() && !s.exe.is_empty() {
                cur.exe = s.exe;
            }
            if !*active && s.active {
                *active = true;
                cur.vol = s.vol;
                cur.muted = s.muted;
            }
        } else {
            merged.push((key, s.active, vec![s.pid], s));
        }
    }
    let mut apps: Vec<MixerApp> = merged
        .into_iter()
        .map(|(_, _, mut pids, s)| {
            pids.sort_unstable();
            let id = pids[0];
            MixerApp {
                name: name_of(id, &s.display, &s.exe),
                id,
                pids,
                exe: s.exe,
                vol: s.vol.clamp(0, 100),
                muted: s.muted,
            }
        })
        .collect();
    apps.sort_by(|a, b| {
        (a.id != 0)
            .cmp(&(b.id != 0))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    apps
}

/// Reads active and inactive playback sessions across all active render devices. Safe on a worker thread.
pub(super) fn read_apps() -> Vec<MixerApp> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut raw = Vec::new();
    for s in all_sessions() {
        let state = unsafe { s.GetState() }.ok();
        if state == Some(AudioSessionStateExpired) {
            continue;
        }
        let system = unsafe { s.IsSystemSoundsSession() }.0 == 0;
        let pid = if system { 0 } else { unsafe { s.GetProcessId() }.unwrap_or(0) };
        if !system && pid == 0 {
            continue;
        }
        let Ok(sav) = s.cast::<ISimpleAudioVolume>() else { continue };
        let vol = unsafe { sav.GetMasterVolume() }.map(|f| (f * 100.0).round() as i32).unwrap_or(100);
        let muted = unsafe { sav.GetMute() }.map(|m| m.as_bool()).unwrap_or(false);
        let display = unsafe {
            s.GetDisplayName().ok().map(|p| {
                let text = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0.cast()));
                resolve_display_name(&text)
            })
        }
        .unwrap_or_default();
        let exe = if pid == 0 { String::new() } else { process_image(pid).unwrap_or_default() };
        raw.push(RawSession { pid, active: state == Some(AudioSessionStateActive), display, exe, vol, muted });
    }
    merge_sessions(raw, friendly_name)
}

fn app_volumes(pids: &[u32]) -> Vec<ISimpleAudioVolume> {
    let wants_sys = pids.contains(&0);
    let list = if wants_sys && pids.len() == 1 { sessions_of(default_device(false)) } else { all_sessions() };
    list.into_iter()
        .filter(|s| {
            let sys = unsafe { s.IsSystemSoundsSession() }.0 == 0;
            if sys { wants_sys } else { unsafe { s.GetProcessId() }.ok().is_some_and(|p| pids.contains(&p)) }
        })
        .filter_map(|s| s.cast::<ISimpleAudioVolume>().ok())
        .collect()
}

pub(super) fn set_app_volume(pids: &[u32], vol: i32) {
    let vol = vol.clamp(0, 100);
    let level = vol as f32 / 100.0;
    let want_mute = vol <= 0;
    for a in app_volumes(pids) {
        unsafe {
            let _ = a.SetMasterVolume(level, null());
            let _ = a.SetMute(want_mute, null());
        }
    }
}

pub(super) fn set_app_mute(pids: &[u32], muted: bool) {
    for a in app_volumes(pids) {
        unsafe {
            let _ = a.SetMute(muted, null());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(pid: u32, active: bool, display: &str, exe: &str, vol: i32, muted: bool) -> RawSession {
        RawSession { pid, active, display: display.into(), exe: exe.into(), vol, muted }
    }

    #[test]
    fn merges_same_exe_processes_preferring_active_and_sorts_system_first() {
        let items = vec![
            raw(20, false, "", r"C:\Apps\Spotify.exe", 40, true),
            raw(10, true, "Discord", r"C:\Apps\Discord.exe", 80, false),
            raw(11, false, "Discord", r"c:\apps\discord.exe", 50, false),
            raw(0, true, "", "", 55, false),
            raw(20, true, "Spotify", r"C:\Apps\Spotify.exe", 75, false),
        ];
        let out = merge_sessions(items, |pid, disp, exe| {
            if pid == 0 { "System sounds".into() } else if !disp.is_empty() { disp.into() } else { exe.into() }
        });
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].id, 0);
        assert_eq!(out[1].name, "Discord");
        assert_eq!(out[1].pids, vec![10, 11]);
        assert_eq!(out[1].vol, 80);
        assert_eq!(out[2].name, "Spotify");
        assert_eq!(out[2].vol, 75);
        assert!(!out[2].muted);
        assert_eq!(out[2].exe, r"C:\Apps\Spotify.exe");
    }
}
