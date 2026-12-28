//! The pinyin switch in the search card's input row: a label and a toggle — knob right and accent
//! when the option is on, left and grey when off. A click writes the setting and asks for
//! administrator rights to restart the drive tasks (they run as SYSTEM), so the change lands at
//! once; while the services rebuild their indexes the card's footer says what is going on. Run
//! mode keeps the row clean: no switch there.

use crate::*;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

/// The pinyin switch, at the right of the input row: its width (logical pixels) and the gap to the
/// text area's right edge.
pub(crate) const PINYIN_W: i32 = 70;
pub(crate) const PINYIN_GAP: i32 = 18;

/// The switch's rect inside the input row: right of the text area, centred on `mid` (the row's
/// middle, device pixels). None in Run mode.
pub(crate) fn pinyin_rect(w: i32, mid: i32, scale: f32, run: bool) -> Option<RECT> {
    if run {
        return None;
    }
    let p = |x: i32| (x as f32 * scale).round() as i32;
    let right = w - p(24);
    let left = right - p(PINYIN_W);
    Some(RECT { left, top: mid - p(15), right, bottom: mid + p(15) })
}

/// The same, from the window itself: the client width and the input row are what it is drawn against.
unsafe fn pinyin_rect_of(h: HWND) -> Option<RECT> {
    let mut rc: RECT = zeroed();
    GetClientRect(h, &mut rc);
    st(|s| {
        let p = |x: i32| (x as f32 * s.scale).round() as i32;
        let mid = p(history_h(s)) + p(INPUT_H) / 2;
        pinyin_rect(rc.right, mid, s.scale, s.run)
    })
}

/// The pointer moved over the card: the switch lights up when it is on it. True = repaint.
pub(crate) unsafe fn hover(h: HWND, x: i32, y: i32) -> bool {
    let hot = pinyin_rect_of(h).is_some_and(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom);
    st(|s| std::mem::replace(&mut s.pinyin_hot, hot)) != hot
}

/// The switch was clicked: it toggles, the row list stays as it is. True = the click was on it.
pub(crate) unsafe fn click(h: HWND, x: i32, y: i32) -> bool {
    if !pinyin_rect_of(h).is_some_and(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom) {
        return false;
    }
    toggle(h);
    true
}

/// The pinyin switch clicked in the input row: write the setting, then ask for administrator
/// rights to restart the search tasks (they run as SYSTEM; the services rebuild their indexes).
/// No dialog: the card's footer shows what is going on and the launcher logs it.
unsafe fn toggle(h: HWND) {
    let on = !winrust_common::search::pinyin::on();
    log(&format!("pinyin: the switch was clicked, turning it {}", if on { "on" } else { "off" }));
    if let Err(e) = winrust_common::search::pinyin::set(on) {
        log(&format!("pinyin: the setting could not be written: {e}"));
        *PINYIN_STATE.lock().unwrap() = Pinyin::Failed;
        InvalidateRect(h, null(), 0);
        return;
    }
    *PINYIN_STATE.lock().unwrap() = Pinyin::Rebuilding;
    InvalidateRect(h, null(), 0);
    restart_search_tasks(h);
}

/// Restart the search tasks with administrator rights: they run as SYSTEM, so the launcher (which runs
/// as the user) cannot restart them itself. The UAC prompt is the user's answer. The wait runs on a
/// worker thread: the card keeps working, its footer shows what is going on, and when the services
/// answer again (or the wait runs out) the state says so.
unsafe fn restart_search_tasks(h: HWND) {
    use windows_sys::Win32::System::Threading::WaitForSingleObject;
    use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    let script = format!("Get-ScheduledTask -TaskName \"{}*\" -ErrorAction SilentlyContinue | ForEach-Object {{ Stop-ScheduledTask -InputObject $_; Start-Sleep 1; Start-ScheduledTask -InputObject $_ }}", winrust_common::search::pinyin::TASK_PREFIX);
    let arg = format!("-NoProfile -NonInteractive -Command \"{script}\"");
    // the strings must outlive the call: wide() returns a Vec, and ShellExecuteExW keeps the pointers
    let file = wide("powershell.exe");
    let params = wide(&arg);
    let mut ei: SHELLEXECUTEINFOW = zeroed();
    ei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    ei.fMask = SEE_MASK_NOCLOSEPROCESS; // the process handle, so the wait can tell ready from failed
    ei.lpFile = file.as_ptr();
    ei.lpParameters = params.as_ptr();
    ei.nShow = SW_HIDE;
    if ShellExecuteExW(&mut ei) == 0 || ei.hProcess.is_null() {
        // the UAC prompt was refused (or policy forbids the ask): the services keep the old setting
        log("pinyin: the tasks could not be restarted (elevation refused)");
        *PINYIN_STATE.lock().unwrap() = Pinyin::Failed;
        InvalidateRect(h, null(), 0);
        return;
    }
    let hw = h as isize;
    let proc = ei.hProcess as isize;
    thread::spawn(move || unsafe {
        // the tasks stop and start the services; each service then rescans its drive (seconds)
        WaitForSingleObject(proc as _, 30_000);
        CloseHandle(proc as _);
        // the services are up again when a plain query gets an answer from any drive with a task
        let mut up = false;
        for _ in 0..60 {
            thread::sleep(Duration::from_millis(500));
            if winrust_common::search::drive_letters().iter().any(|d| winrust_common::search::ask(*d, " ").is_some()) {
                up = true;
                break;
            }
        }
        if up {
            log("pinyin: the services are back; the new setting is in effect");
            *PINYIN_STATE.lock().unwrap() = Pinyin::Ready;
        } else {
            log("pinyin: the services did not come back within 30 s");
            *PINYIN_STATE.lock().unwrap() = Pinyin::Failed;
        }
        InvalidateRect(hw as HWND, null(), 0);
    });
}

/// The launcher's own log, next to the indexes: what the switch did and when. The services keep
/// their own serve-*.log; this one is for the card.
fn log(text: &str) {
    let Some(dir) = std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("rs-search")) else { return };
    let _ = std::fs::create_dir_all(&dir);
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("launcher.log")).map(|mut f| {
        use std::io::Write;
        let _ = writeln!(f, "[{secs}] {text}");
    });
}

/// What the pinyin switch is doing: the card shows it in its footer, and the launcher logs it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Pinyin {
    /// Nothing to say: the switch is on (or off) and the index agrees.
    #[default]
    Idle,
    /// The setting was written; the services are rebuilding their indexes.
    Rebuilding,
    /// The services are back and the new setting is in effect.
    Ready,
    /// The rebuild did not come about (the UAC prompt was refused, or the tasks did not run).
    Failed,
}

/// What the card shows in its footer while the pinyin switch is at work.
impl Pinyin {
    fn text(self) -> Option<String> {
        match self {
            Pinyin::Idle => None,
            Pinyin::Rebuilding => Some(winrust_common::t!("пиньинь  ·  пересборка индекса…", "pinyin  ·  rebuilding the index…", ar: "بينيين  ·  إعادة بناء الفهرس…", ja: "ピンイン  ·  インデックス再構築中…", pt: "pinyin  ·  reconstruindo o índice…", zh: "拼音  ·  正在重建索引…", cs: "pinyin  ·  přestavba indexu…", es: "pinyin  ·  reconstruyendo el índice…", de: "Pinyin  ·  Index wird neu aufgebaut…", fr: "pinyin  ·  reconstruction de l’index…", tr: "pinyin  ·  dizin yeniden oluşturuluyor…", tw: "拼音  ·  正在重建索引…", ko: "병음  ·  인덱스 재구성 중…", uk: "піньїнь  ·  перебудова індексу…", pl: "pinyin  ·  przebudowa indeksu…").into()),
            Pinyin::Ready => Some(winrust_common::t!("пиньинь  ·  готов", "pinyin  ·  ready", ar: "بينيين  ·  جاهز", ja: "ピンイン  ·  準備完了", pt: "pinyin  ·  pronto", zh: "拼音  ·  已就绪", cs: "pinyin  ·  připraveno", es: "pinyin  ·  listo", de: "Pinyin  ·  bereit", fr: "pinyin  ·  prêt", tr: "pinyin  ·  hazır", tw: "拼音  ·  已就緒", ko: "병음  ·  준비됨", uk: "піньїнь  ·  готово", pl: "pinyin  ·  gotowe").into()),
            Pinyin::Failed => Some(winrust_common::t!("пиньинь  ·  не удалось пересобрать", "pinyin  ·  the rebuild failed", ar: "بينيين  ·  فشلت إعادة البناء", ja: "ピンイン  ·  再構築に失敗", pt: "pinyin  ·  a reconstrução falhou", zh: "拼音  ·  重建失败", cs: "pinyin  ·  přestavba selhala", es: "pinyin  ·  la reconstrucción falló", de: "Pinyin  ·  Neuaufbau fehlgeschlagen", fr: "pinyin  ·  la reconstruction a échoué", tr: "pinyin  ·  yeniden oluşturma başarısız", tw: "拼音  ·  重建失敗", ko: "병음  ·  재구성 실패", uk: "піньїнь  ·  не вдалося перебудувати", pl: "pinyin  ·  przebudowa nie powiodła się").into()),
        }
    }
}

/// The pinyin switch's state, shared by the card (which shows it) and the worker (which watches
/// the services).
static PINYIN_STATE: Mutex<Pinyin> = Mutex::new(Pinyin::Idle);

/// The footer's view of the state: the text while it lasts, None when there is nothing to say.
pub(crate) fn state_text() -> Option<String> {
    PINYIN_STATE.lock().unwrap().text()
}

/// The pinyin switch: the label, then a toggle — knob right = on (accent), knob left = off
/// (grey); a click anywhere in the rect toggles it.
pub(crate) unsafe fn draw_switch(dc: HDC, w: i32, mid: i32, v: &View) {
    let Some(r) = pinyin_rect(w, mid, v.scale, v.run) else { return };
    let s = v.scale;
    let p = |x: i32| (x as f32 * s).round() as i32;
    let sw_w = p(34);
    let sw_h = p(18);
    let sw_left = r.right - sw_w;
    let sw_top = (r.top + r.bottom) / 2 - sw_h / 2;
    let label_r = RECT { left: r.left, top: r.top, right: sw_left - p(4), bottom: r.bottom };
    let ink = if v.pinyin { c_accent() } else if v.pinyin_hot { c_text() } else { c_dim() };
    text(dc, v.fonts[F_HINT], ink, label_r, winrust_common::t!("Пиньинь", "Pinyin", ar: "بينيين", ja: "ピンイン", pt: "Pinyin", zh: "拼音", cs: "Pinyin", es: "Pinyin", de: "Pinyin", fr: "Pinyin", tr: "Pinyin", tw: "拼音", ko: "병음", uk: "Піньїнь", pl: "Pinyin"), DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    let mut g: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    // the track: accent while on; grey while off, a hover brightens it
    let track = if v.pinyin { c_accent() } else if v.pinyin_hot { c_dim() } else { c_border() };
    round_rect(g, sw_left as f32, sw_top as f32, sw_w as f32, sw_h as f32, sw_h as f32 / 2.0, track);
    // the knob sits at the right end when on and the left end when off
    let k = sw_h - p(4);
    let kx = if v.pinyin { sw_left + sw_w - p(2) - k } else { sw_left + p(2) };
    round_rect(g, kx as f32, (sw_top + p(2)) as f32, k as f32, k as f32, k as f32 / 2.0, cr(winrust_common::style::on_accent()));
    GdipDeleteGraphics(g);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_sits_at_the_right_of_the_row_and_nowhere_in_run_mode() {
        let r = pinyin_rect(680, 32, 1.0, false).unwrap();
        assert_eq!((r.right, r.left), (680 - 24, 680 - 24 - PINYIN_W));
        assert_eq!(r.bottom - r.top, 30, "15 logical pixels above and below the row's middle");
        assert!(pinyin_rect(680, 32, 1.0, true).is_none(), "Run mode has no switch");
        // a fractional scale rounds every edge the same way the painter's `p` does
        let r = pinyin_rect(1020, 48, 1.5, false).unwrap();
        assert_eq!(r.right, 1020 - (24.0_f32 * 1.5).round() as i32);
        assert_eq!(r.left, r.right - (PINYIN_W as f32 * 1.5).round() as i32);
    }
}
