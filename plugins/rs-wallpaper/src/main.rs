//! rs-wallpaper: video wallpapers behind the desktop icons, one window per display inside the desktop's "WorkerW" (the
//! place Wallpaper Engine uses; rust-explorer's desktop has it too). rust-settings writes what to play; the player follows
//! the file and exits once nothing is chosen.
#![windows_subsystem = "windows"]

use std::{ptr::null, ptr::null_mut, time::SystemTime};
use windows::Win32::{Foundation::HMODULE, Graphics::{Direct3D::*, Direct3D11::*}, Media::MediaFoundation::*, System::Com::*};
use windows_core::{BSTR, Interface, implement};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, POINT},
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::{CreateMutexW, GetCurrentThreadId}},
    UI::{HiDpi::*, WindowsAndMessaging::*},
};
mod covering;
use covering::{covering, covers};
use winrust_common::live_wallpaper::{self, Display, Live, displays, fill_crop};

/// The video's size is known: the crop can be set.
const WM_LOADED: u32 = WM_APP + 1;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[implement(IMFMediaEngineNotify)]
struct Notify(u32);

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, p1: usize, p2: u32) -> windows_core::Result<()> {
        if event == MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA.0 as u32 {
            unsafe { PostThreadMessageW(self.0, WM_LOADED, 0, 0) };
        } else if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 {
            eprintln!("playback error {p1} {p2:#x}");
        }
        Ok(())
    }
}

/// The window behind the desktop icons, asking the desktop to make it first.
fn host() -> Option<HWND> {
    unsafe {
        let (progman, worker) = (wide("Progman"), wide("WorkerW"));
        let p = FindWindowW(progman.as_ptr(), null());
        if p.is_null() {
            return None;
        }
        SendMessageTimeoutW(p, 0x052C, 0xD, 1, SMTO_ABORTIFHUNG, 1000, null_mut());
        // rust-explorer's desktop and Windows 11 24H2: a child of Progman
        // shortcut: only tried on rust-explorer's desktop; Explorer's layered Progman may need a layered window here
        let child = FindWindowExW(p, null_mut(), worker.as_ptr(), null());
        if !child.is_null() {
            return Some(child);
        }
        // older Explorer: the top-level WorkerW after the one that holds the icons
        unsafe extern "system" fn find(w: HWND, out: LPARAM) -> i32 {
            unsafe {
                let view = wide("SHELLDLL_DefView");
                if FindWindowExW(w, null_mut(), view.as_ptr(), null()).is_null() {
                    return 1;
                }
                *(out as *mut HWND) = FindWindowExW(null_mut(), w, wide("WorkerW").as_ptr(), null());
                0
            }
        }
        let mut found: HWND = null_mut();
        EnumWindows(Some(find), &mut found as *mut _ as LPARAM);
        Some(found).filter(|h| !h.is_null())
    }
}

struct Surface {
    hwnd: HWND,
    display: Display,
    video: String,
    engine: IMFMediaEngine,
    shared: bool, // made on the shared device (see Gpu)
    paused: std::cell::Cell<bool>, // what was asked for last
}

impl Surface {
    /// Falls back to an engine with a device of its own when it will not take the shared one (another card, perhaps).
    fn new(host: HWND, display: Display, video: String, dxgi: Option<&IMFDXGIDeviceManager>) -> windows_core::Result<Surface> {
        let (l, t, r, b) = display.rect;
        unsafe {
            let mut at = POINT { x: l, y: t };
            ScreenToClient(host, &mut at);
            let class = wide("WinRustWallpaper");
            let hwnd = CreateWindowExW(0, class.as_ptr(), null(), WS_CHILD, at.x, at.y, r - l, b - t, host, null_mut(), GetModuleHandleW(null()), null());
            if hwnd.is_null() {
                return Err(windows_core::Error::from_thread());
            }
            let made = engine(hwnd, &video, dxgi).map(|e| (e, dxgi.is_some())).or_else(|e| match dxgi {
                Some(_) => {
                    eprintln!("player on the shared device: {e}");
                    engine(hwnd, &video, None).map(|e| (e, false))
                }
                None => Err(e),
            });
            match made {
                Ok((engine, shared)) => Ok(Surface { hwnd, display, video, engine, shared, paused: Default::default() }),
                Err(e) => {
                    DestroyWindow(hwnd);
                    Err(e)
                }
            }
        }
    }

    /// `sound`: the same video on two displays must be heard once.
    fn apply(&self, live: &Live, sound: bool) {
        let e = &self.engine;
        let rate = live.speed as f64 / 100.0;
        unsafe {
            let _ = e.SetMuted(!sound || live.volume == 0);
            let _ = e.SetVolume(live.volume as f64 / 100.0);
            let _ = e.SetDefaultPlaybackRate(rate);
            let _ = e.SetPlaybackRate(rate);
            let (mut vw, mut vh) = (0u32, 0u32);
            if e.GetNativeVideoSize(Some(&mut vw), Some(&mut vh)).is_err() || vw == 0 || vh == 0 {
                return; // not loaded yet: WM_LOADED brings us back
            }
            ShowWindow(self.hwnd, SW_SHOWNA); // only now: a video that cannot be played must not cover the wallpaper with black
            let (l, t, r, b) = self.display.rect;
            let (x, y, w, h) = if live.fit { (0, 0, vw as i32, vh as i32) } else { fill_crop(vw as i32, vh as i32, r - l, b - t) };
            let src = MFVideoNormalizedRect { left: x as f32 / vw as f32, top: y as f32 / vh as f32, right: (x + w) as f32 / vw as f32, bottom: (y + h) as f32 / vh as f32 };
            let dst = windows::Win32::Foundation::RECT { left: 0, top: 0, right: r - l, bottom: b - t };
            if let Ok(ex) = e.cast::<IMFMediaEngineEx>() {
                let _ = ex.UpdateVideoStream(Some(&src), Some(&dst), Some(&MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 }));
            }
        }
    }

    /// The file is missing or Windows cannot play it.
    fn failed(&self) -> bool {
        unsafe { self.engine.GetError() }.is_ok()
    }

    /// Failed for a reason other than the file: on the shared device it is worth a try without it.
    fn decode_failed(&self) -> bool {
        let code = unsafe { self.engine.GetError() }.map(|e| unsafe { e.GetErrorCode() } as i32);
        code.is_ok_and(|c| c != MF_MEDIA_ENGINE_ERR_NETWORK.0 && c != MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED.0)
    }

    /// Asks the engine, not a flag of ours: autoplay starts a video that was paused before it had loaded.
    fn pause(&self, on: bool) {
        self.paused.set(on);
        unsafe {
            if self.engine.IsPaused().as_bool() != on {
                let _ = if on { self.engine.Pause() } else { self.engine.Play() };
            }
        }
    }
}

/// A player in `hwnd`; `dxgi`: the shared device, None = the engine makes its own.
fn engine(hwnd: HWND, video: &str, dxgi: Option<&IMFDXGIDeviceManager>) -> windows_core::Result<IMFMediaEngine> {
    unsafe {
        let factory: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 3)?;
        let attrs: IMFAttributes = attrs.ok_or_else(windows_core::Error::empty)?;
        let notify: IMFMediaEngineNotify = Notify(GetCurrentThreadId()).into();
        attrs.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
        attrs.SetUINT64(&MF_MEDIA_ENGINE_PLAYBACK_HWND, hwnd as usize as u64)?;
        if let Some(dxgi) = dxgi {
            attrs.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, dxgi)?;
        }
        let engine = factory.CreateInstance(0, &attrs)?;
        engine.SetLoop(true)?;
        engine.SetAutoPlay(true)?;
        engine.SetSource(&BSTR::from(video))?;
        Ok(engine)
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = self.engine.Shutdown();
            DestroyWindow(self.hwnd); // fails harmlessly when the desktop took it along
        }
    }
}

fn modified() -> Option<SystemTime> {
    std::fs::metadata(live_wallpaper::file()?).and_then(|m| m.modified()).ok()
}

/// Makes the windows match the settings and the displays. true = something was made or removed.
/// `own`: displays whose engine would not play on the shared device.
fn sync(surfaces: &mut Vec<Surface>, live: &Live, dxgi: Option<&IMFDXGIDeviceManager>, own: &[Display]) -> bool {
    let want: Vec<(Display, String)> = displays().into_iter().filter_map(|d| live.video_for(&d.key).map(|v| (d.clone(), v.to_string()))).collect();
    let before = surfaces.len();
    surfaces.retain(|s| unsafe { IsWindow(s.hwnd) != 0 } && want.iter().any(|(d, v)| *d == s.display && *v == s.video));
    let mut changed = surfaces.len() != before;
    let missing: Vec<_> = want.into_iter().filter(|(d, _)| !surfaces.iter().any(|s| s.display == *d)).collect();
    if missing.is_empty() {
        return changed;
    }
    let Some(host) = host() else { return changed };
    for (d, v) in missing {
        let dxgi = dxgi.filter(|_| !own.contains(&d));
        match Surface::new(host, d, v, dxgi) {
            Ok(s) => {
                surfaces.push(s);
                changed = true;
            }
            Err(e) => eprintln!("player: {e}"),
        }
    }
    changed
}

fn apply_all(surfaces: &[Surface], live: &Live) {
    for (s, sound) in surfaces.iter().zip(heard(surfaces)) {
        s.apply(live, sound);
    }
}

/// Which surfaces are heard: of those that play the same video the first one that is not paused.
fn heard(surfaces: &[Surface]) -> Vec<bool> {
    let plays = |s: &Surface| !s.paused.get();
    surfaces.iter().enumerate().map(|(i, s)| plays(s) && !surfaces[..i].iter().any(|o| plays(o) && o.video == s.video)).collect()
}

/// One D3D11 device for every player. Left to itself, the media engine in window mode kept each loop's decoded frames
/// in video memory (4K: ~110 MB a loop per display, until the card ran out and the wallpaper flickered).
struct Gpu {
    device: ID3D11Device,
    manager: IMFDXGIDeviceManager,
}

impl Gpu {
    fn new() -> windows_core::Result<Gpu> {
        unsafe {
            let mut d = None;
            let flags = D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut d), None, None)?;
            let device = d.ok_or_else(windows_core::Error::empty)?;
            let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            let (mut token, mut m) = (0u32, None);
            MFCreateDXGIDeviceManager(&mut token, &mut m)?;
            let manager = m.ok_or_else(windows_core::Error::empty)?;
            manager.ResetDevice(&device, token)?;
            Ok(Gpu { device, manager })
        }
    }

    /// A driver update or a GPU reset took the device, and every engine on it, down.
    fn lost(&self) -> bool {
        unsafe { self.device.GetDeviceRemovedReason() }.is_err()
    }
}

/// Every 30 s: drops the failed players for sync to make again, and the device when it is gone or was never made.
fn retry(surfaces: &mut Vec<Surface>, gpu: &mut Option<Gpu>, own: &mut Vec<Display>) {
    let lost = gpu.as_ref().is_some_and(Gpu::lost);
    if lost {
        own.clear();
    }
    for s in surfaces.iter().filter(|s| s.failed()) {
        if s.shared && !lost && s.decode_failed() {
            own.push(s.display.clone()); // the next try without the shared device, the one after with it again
        } else {
            own.retain(|d| *d != s.display);
        }
    }
    surfaces.retain(|s| !(s.failed() || lost && s.shared)); // tried again: its drive may be back
    if gpu.is_none() || lost {
        let had = gpu.is_some();
        *gpu = Gpu::new().inspect_err(|e| eprintln!("d3d11: {e}")).ok();
        if !had && gpu.is_some() {
            surfaces.retain(|s| s.shared || own.contains(&s.display)); // made again on the device: without it they leak
        }
    }
}

fn main() -> windows_core::Result<()> {
    unsafe {
        let name = wide(r"Local\WinRustWallpaper");
        CreateMutexW(null(), 0, name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(()); // the running one follows the settings file
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let class = wide("WinRustWallpaper");
        let wc = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: GetModuleHandleW(null()), lpszClassName: class.as_ptr(), hbrBackground: GetStockObject(BLACK_BRUSH) as _, ..std::mem::zeroed() };
        RegisterClassW(&wc);

        let mut gpu = Gpu::new().inspect_err(|e| eprintln!("d3d11: {e}")).ok(); // without one the engine makes its own
        let (mut surfaces, mut own) = (vec![], vec![]);
        let (mut live, mut stamp) = (Live::load(), modified());
        let mut ticks = 0u32;
        SetTimer(null_mut(), 0, 500, None);
        let mut m: MSG = std::mem::zeroed();
        // one pass before the first tick
        PostThreadMessageW(GetCurrentThreadId(), WM_TIMER, 0, 0);
        while winrust_common::msg::next(&mut m) {
            match m.message {
                WM_TIMER if m.hwnd.is_null() => {
                    let now = modified();
                    let edited = now != stamp;
                    if edited {
                        (live, stamp) = (Live::load(), now);
                    }
                    if !live.active() {
                        break;
                    }
                    ticks = ticks.wrapping_add(1);
                    if ticks.is_multiple_of(60) {
                        retry(&mut surfaces, &mut gpu, &mut own);
                    }
                    if sync(&mut surfaces, &live, gpu.as_ref().map(|g| &g.manager), &own) || edited {
                        apply_all(&surfaces, &live);
                    }
                    let front = covering();
                    let game = winrust_common::eco::game_on();
                    for s in &surfaces {
                        s.pause(live.pause && (game || front.iter().any(|&w| covers(w, s.display.rect))));
                    }
                    for (s, sound) in surfaces.iter().zip(heard(&surfaces)) {
                        let _ = s.engine.SetMuted(!sound || live.volume == 0); // a covered display hands the sound on
                    }
                }
                WM_LOADED if m.hwnd.is_null() => apply_all(&surfaces, &live),
                _ => {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
        }
        drop(surfaces);
        drop(gpu); // Media Foundation's objects go before it shuts down
        MFShutdown()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_window_over_the_whole_display_pauses_it() {
        let screen = (0, 0, 1920, 1080);
        assert!(super::covers((0, 0, 1920, 1080), screen));
        assert!(super::covers((-8, -8, 1928, 1088), screen));
        assert!(!super::covers((0, 0, 1920, 1032), screen)); // short of the screen: maximized windows count by their screen (see covering)
        assert!(!super::covers((1920, 0, 3840, 1080), screen));
    }
}
