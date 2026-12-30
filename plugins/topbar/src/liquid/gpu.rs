//! Background headless GPU worker thread for Liquid Glass rendering.
use super::*;
use super::scene::Scene;
pub(super) use super::miss::{GpuMiss, miss_action};
pub(super) struct Job {
    /// The surface it is for: painted again when the answer is there.
    pub(super) hwnd: isize,
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) ppp: f32,
    pub(super) bg: Vec<u8>,
    /// The glass, in pixels of the frame: x, y, width, height, corner radius.
    pub(super) shape: [f32; 5],
    pub(super) mat: Mat,
    pub(super) tint: f32,
    pub(super) shade: Option<(u32, f32)>, // the glass's own colour, 0xRRGGBB, and how strong it is
    pub(super) clarity: f32,
    pub(super) light: bool,
    /// Asked for by the live glass, which waits for the answer: nothing is painted again.
    pub(super) quiet: bool,
}
type Asked = (Job, SyncSender<Vec<u8>>);
impl Job {
    /// The glass `key` for `hwnd` with `m` px of room around it, over `bg`, `size` px made of `f` times as many.
    pub(super) fn of(hwnd: isize, key: &super::fade::Key, m: i32, bg: Vec<u8>, size: (i32, i32), f: i32, quiet: bool) -> Job {
        let k = 1.0 / f as f32;
        let mat = [Mat::Bar, Mat::Panel, Mat::Strip, Mat::Label][key.mat as usize];
        Job {
            hwnd, w: size.0 as u32, h: size.1 as u32, ppp: crate::SCALE.get().max(0.5) * k, bg, mat, quiet,
            shape: [m as f32 * k, m as f32 * k, key.w as f32 * k, key.h as f32 * k, key.radius as f32 * k],
            tint: key.tint as f32 / 100.0, shade: winrust_common::style::glass_shade(key.color, key.tint, key.light), clarity: key.clarity as f32 / 100.0, light: key.light,
        }
    }
}
/// Has the worker do `job` and waits for it.
pub(super) fn ask(job: Job) -> Option<Vec<u8>> {
    let (reply, got) = sync_channel(1);
    let tx = TX.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    tx.send((job, reply)).ok()?;
    got.recv_timeout(Duration::from_millis(500)).ok()
}
pub(super) static TX: Mutex<Option<SyncSender<Asked>>> = Mutex::new(None);
static EPOCH: AtomicU32 = AtomicU32::new(0); // which worker these speak for: `stop` moves it on, so a retiring one leaves them alone
/// Set once a GPU device has been created: lets a lost-device failure pause and retry instead of giving up.
static HAD_GPU: AtomicBool = AtomicBool::new(false);
pub(super) static READY: AtomicBool = AtomicBool::new(false);
/// The windows painted plain because there was no GPU yet: they are painted again once there is one.
pub(super) static PLAIN: Mutex<Vec<isize>> = Mutex::new(Vec::new());
pub(super) static STATE: AtomicU8 = AtomicU8::new(0); // 0 = not tried, 1 = starting, 2 = running, 3 = no GPU (or it stopped answering)
pub(super) static FAILS: AtomicU32 = AtomicU32::new(0); // ms waited in a row for renders the GPU did not answer
pub(super) static PAUSED: AtomicU64 = AtomicU64::new(0); // plain surfaces until this moment, ms
/// Starts the GPU worker in the background (it takes seconds on a cold start). Safe to call often.
pub(crate) fn warm() {
    if unsafe { crate::now_ms() } < PAUSED.load(Relaxed) {
        return;
    }
    if STATE.compare_exchange(0, 1, Relaxed, Relaxed).is_err() {
        return;
    }
    let (tx, rx) = sync_channel::<(Job, SyncSender<Vec<u8>>)>(4);
    let mine = {
        let mut slot = TX.lock().unwrap_or_else(|e| e.into_inner());
        *slot = Some(tx);
        EPOCH.load(Relaxed)
    };
    std::thread::spawn(move || {
        // Bound before `reset` so `reset` clears `TX` and updates `STATE` before `rx` closes.
        let rx = rx;
        struct Reset(u32, bool);
        impl Drop for Reset {
            fn drop(&mut self) {
                if_current(self.0, |slot| {
                    *slot = None;
                    READY.store(false, Relaxed);
                    if self.1 {
                        PAUSED.store(unsafe { crate::now_ms() } + 30_000, Relaxed);
                        STATE.store(0, Relaxed);
                    } else {
                        STATE.store(3, Relaxed);
                    }
                });
            }
        }
        let mut reset = Reset(mine, HAD_GPU.load(Relaxed));
        if winrust_common::vulkan::avoid() {
            rust_glass::avoid_vulkan();
        }
        if unsafe { cards() } == 1 {
            rust_glass::one_card();
        }
        let Ok(mut hl) = Headless::new(64, 64, 1.0) else {
            return;
        };
        HAD_GPU.store(true, Relaxed);
        reset.1 = true;
        hl.set_full_redraw(true);
        let mut scene = Scene { img: None, next: None, shape: [0.0; 5], mat: Mat::Panel, tint: 0.3, shade: None, clarity: 0.4, light: true };
        // one frame first: shaders and pipelines are built before the first surface needs them
        hl.step(&mut scene, 1.0 / 60.0, &[]);
        if hl.is_lost() {
            scene.img = None;
            if hl.recover().is_err() {
                return;
            }
            hl.step(&mut scene, 1.0 / 60.0, &[]);
            if hl.is_lost() {
                return;
            }
        }
        let mut current = false;
        if_current(mine, |_| {
            READY.store(true, Relaxed);
            STATE.store(2, Relaxed);
            current = true;
        });
        if !current {
            return; // retired while starting: drop Headless immediately without repainting
        }
        // the dock was painted plain so far: now it can be glass
        for w in std::mem::take(&mut *PLAIN.lock().unwrap_or_else(|e| e.into_inner())) {
            unsafe { invalidate_if_visible(w as HWND) };
        }
        unsafe { invalidate_if_visible(crate::BAR.load(Relaxed) as HWND) };
        let mut queue: std::collections::VecDeque<Asked> = Default::default();
        loop {
            // of each surface only the newest is wanted: one whose render is dropped here finds that out and asks again
            while let Some(next) = if queue.is_empty() { rx.recv().ok() } else { rx.try_recv().ok() } {
                queue.retain(|(j, _)| (j.hwnd, j.quiet) != (next.0.hwnd, next.0.quiet));
                queue.push_back(next);
            }
            let Some((mut job, reply)) = queue.pop_front().filter(|_| EPOCH.load(Relaxed) == mine) else { break };
            let again = |job: &Job| if !job.quiet { unsafe { invalidate_if_visible(job.hwnd as HWND) } };
            if hl.is_lost() {
                scene.img = None;
                if hl.recover().is_err() {
                    if_current(mine, gone);
                    let _ = reply.send(Vec::new());
                    again(&job);
                    break;
                }
            }
            hl.resize(job.w, job.h, job.ppp);
            // of the same size as before: only its pixels are other ones
            if !scene.img.is_some_and(|i| hl.put_image(i, job.w, job.h, &job.bg)) {
                scene.next = Some((job.w, job.h, std::mem::take(&mut job.bg)));
            }
            let turns = scene.light != job.light; // the first frame after that still has something of the other look
            (scene.shape, scene.mat, scene.tint, scene.shade, scene.clarity, scene.light) = (job.shape, job.mat, job.tint, job.shade, job.clarity, job.light);
            if turns { hl.step(&mut scene, 1.0 / 60.0, &[]); }
            hl.step(&mut scene, 1.0 / 60.0, &[]);
            let mut px = std::mem::take(&mut job.bg); // its memory carries the answer back
            hl.pixels_into(&mut px);
            if hl.is_lost() {
                scene.img = None;
                let recovered = hl.recover().is_ok();
                if !recovered {
                    if_current(mine, gone);
                }
                let _ = reply.send(Vec::new());
                again(&job);
                if !recovered {
                    break;
                }
                continue;
            }
            let _ = reply.send(px);
            again(&job);
        }
    });
}
fn gone(slot: &mut Option<SyncSender<Asked>>) {
    *slot = None;
    READY.store(false, Relaxed);
}
/// The graphics cards of this machine, without Windows' own software one.
unsafe fn cards() -> usize {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return 0 };
    (0..)
        .map_while(|i| unsafe { factory.EnumAdapters1(i) }.ok())
        .filter(|a| unsafe { a.GetDesc1() }.is_ok_and(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0))
        .count()
}
/// Stops only the GPU worker thread so its device and render targets drop; `warm` starts a new one.
pub(crate) fn stop_worker() {
    let mut slot = TX.lock().unwrap_or_else(|e| e.into_inner());
    let had = slot.take().is_some() || STATE.load(Relaxed) != 0 || READY.load(Relaxed);
    if had {
        EPOCH.fetch_add(1, Relaxed);
    }
    READY.store(false, Relaxed);
    STATE.store(0, Relaxed);
    FAILS.store(0, Relaxed);
    PAUSED.store(0, Relaxed);
}

/// Lets the GPU go (the style has no glass any more) and releases cached surface buffers, tilt frame, and pacer.
pub(crate) fn stop() {
    super::capture::CACHE.with_borrow_mut(|c| {
        c.clear();
        c.shrink_to_fit();
    });
    super::tilt_fill::clear_tilt();
    live::stop();
    unsafe { super::fade::shutdown() };
    stop_worker();
}

/// Releases GPU and glass caches whenever the active style or glass settings no longer need them.
pub(crate) fn sync_gpu() {
    let style_glass = crate::style().glass();
    if !style_glass {
        stop();
    } else if !wanted() {
        stop_worker();
    }
}

fn if_current(mine: u32, set: impl FnOnce(&mut Option<SyncSender<Asked>>)) {
    let mut slot = TX.lock().unwrap_or_else(|e| e.into_inner());
    if EPOCH.load(Relaxed) == mine {
        set(&mut slot);
    }
}

pub(crate) fn ready() -> bool {
    READY.load(Relaxed) && STATE.load(Relaxed) == 2 && unsafe { crate::now_ms() } >= PAUSED.load(Relaxed)
}

pub(super) unsafe fn invalidate_if_visible(hwnd: HWND) {
    if !hwnd.is_null() && IsWindowVisible(hwnd) != 0 {
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}
