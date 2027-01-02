//! Optional auto-copy screenshot completion, retained bitmap ownership, and notification state.

use super::*;
use super::notice::now_hms;

const MAX_PENDING_AUTO: usize = 8;

/// Bounded FIFO pending queue with monotonic IDs; returns displaced older items so their bitmaps are freed.
struct PendingSlot<T> {
    next_id: u64,
    items: std::collections::VecDeque<(u64, T)>,
}

impl<T> PendingSlot<T> {
    const fn new() -> Self {
        Self { next_id: 0, items: std::collections::VecDeque::new() }
    }

    fn push(&mut self, value: T) -> (u64, Option<T>) {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let id = self.next_id;
        let displaced = (self.items.len() >= MAX_PENDING_AUTO).then(|| self.items.pop_front().map(|(_, v)| v)).flatten();
        self.items.push_back((id, value));
        (id, displaced)
    }

    fn drain_all(&mut self) -> Vec<(u64, T)> {
        self.items.drain(..).collect()
    }

    fn take_if_id(&mut self, id: u64) -> Option<T> {
        let pos = self.items.iter().position(|(cur, _)| *cur == id)?;
        self.items.remove(pos).map(|(_, v)| v)
    }
}

struct PendingShot {
    bmp: isize,
    copied: bool,
    w: i32,
    h: i32,
    time: String,
    saved_path: Option<PathBuf>,
}

struct ActiveAuto {
    id: u64,
    bmp: HBITMAP,
    copied: bool,
    w: i32,
    h: i32,
    time: String,
    saved_path: Option<PathBuf>,
}

static FINISH_LOCK: Mutex<()> = Mutex::new(());
static PENDING: Mutex<PendingSlot<PendingShot>> = Mutex::new(PendingSlot::new());

thread_local! {
    static ACTIVE: RefCell<HashMap<u64, ActiveAuto>> = RefCell::new(HashMap::new());
}

/// Immediate completion action when a photo capture finishes without waiting for a toolbar click.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AutoAction {
    Copy,
    Upload(shotup::Expiry),
}

/// Resolves the immediate photo auto-complete action; video captures never auto-complete,
/// and a valid auto-upload expiry takes precedence over auto-copy if both options exist on disk.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn resolve_auto_action(auto_copy: bool, auto_upload_opt: u32, video: bool) -> Option<AutoAction> {
    if video {
        return None;
    }
    if let Some(expiry) = shotup::Expiry::from_opt(auto_upload_opt) {
        return Some(AutoAction::Upload(expiry));
    }
    auto_copy.then_some(AutoAction::Copy)
}

/// How an auto-copy completion should be surfaced for `Opt::ShotHint` (0 = Preview, 2 = Brief, 1 = Off).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AutoNotice {
    Skip,
    BriefPill,
    BriefError,
    PreviewCard,
}

/// Maps `Opt::ShotHint` and clipboard outcome to the notice mode, mirroring `shot::notice::notice`.
pub(crate) fn auto_notice(shot_hint: u32, copied: bool) -> AutoNotice {
    match shot_hint {
        1 => AutoNotice::Skip,
        2 if copied => AutoNotice::BriefPill,
        2 => AutoNotice::BriefError,
        _ => AutoNotice::PreviewCard,
    }
}

/// Action visibility `(show_copy, show_edit, show_folder)` for an auto-copy notification card.
/// Neither Edit nor retry Copy is exposed when no valid retained bitmap exists.
pub(crate) fn notice_actions(copied: bool, has_bmp: bool) -> (bool, bool, bool) {
    (has_bmp && !copied, has_bmp, false)
}

fn format_sub(time: &str, w: i32, h: i32, edit_prompt: Option<&str>) -> String {
    let mut parts = Vec::with_capacity(3);
    parts.push(time.to_string());
    if w > 0 && h > 0 {
        parts.push(format!("{w} × {h}"));
    }
    if let Some(prompt) = edit_prompt {
        parts.push(prompt.to_string());
    }
    parts.join(" · ")
}

/// Unique temporary image path for opening an external editor without saving to the screenshot folder.
pub(crate) fn temp_edit_path(id: u64, ext: &str) -> PathBuf {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    std::env::temp_dir().join(format!("Screenshot {ms}-{id}.{ext}"))
}

unsafe fn free_bmp(bmp: isize) {
    if bmp != 0 {
        DeleteObject(bmp as HBITMAP);
    }
}

unsafe fn bitmap_size(bmp: HBITMAP) -> (i32, i32) {
    let mut b: BITMAP = zeroed();
    if !bmp.is_null() && GetObjectW(bmp as _, size_of::<BITMAP>() as i32, &mut b as *mut _ as *mut _) > 0 {
        (b.bmWidth.max(0), b.bmHeight.max(0))
    } else {
        (0, 0)
    }
}

/// Creates an independent copy of `src` so clipboard ownership never invalidates the retained preview/edit bitmap.
pub(crate) unsafe fn duplicate_bitmap(src: HBITMAP) -> Option<(HBITMAP, i32, i32)> {
    let (w, h) = bitmap_size(src);
    if w <= 0 || h <= 0 {
        return None;
    }
    let scr = GetDC(null_mut());
    if scr.is_null() {
        return None;
    }
    let s_dc = CreateCompatibleDC(scr);
    let d_dc = CreateCompatibleDC(scr);
    let dst = CreateCompatibleBitmap(scr, w, h);
    if s_dc.is_null() || d_dc.is_null() || dst.is_null() {
        if !dst.is_null() { DeleteObject(dst); }
        if !s_dc.is_null() { DeleteDC(s_dc); }
        if !d_dc.is_null() { DeleteDC(d_dc); }
        ReleaseDC(null_mut(), scr);
        return None;
    }
    let (o1, o2) = (SelectObject(s_dc, src as _), SelectObject(d_dc, dst as _));
    let ok = BitBlt(d_dc, 0, 0, w, h, s_dc, 0, 0, SRCCOPY) != 0;
    SelectObject(s_dc, o1);
    SelectObject(d_dc, o2);
    DeleteDC(s_dc);
    DeleteDC(d_dc);
    ReleaseDC(null_mut(), scr);
    if !ok {
        DeleteObject(dst);
        return None;
    }
    Some((dst, w, h))
}

/// Whether a completed capture must be written to the screenshots folder ("To a file" is on: the option is absent or 0).
pub(crate) fn wants_file(no_file_opt: u32) -> bool {
    no_file_opt == 0
}

/// Clones `piece`, saves it to the folder when "To a file" is on, copies `piece` to the clipboard (taking ownership),
/// and queues an actionable notification on the bar. `app`: what %window stands for in the file name.
pub(crate) unsafe fn finish(piece: HBITMAP, app: &str) -> bool {
    if piece.is_null() {
        return false;
    }
    let _guard = FINISH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dup = duplicate_bitmap(piece);
    let (w, h) = dup.as_ref().map_or_else(|| bitmap_size(piece), |&(_, w, h)| (w, h));
    let saved_path = if wants_file(opt(Opt::ShotNoFile))
        && let Some((copy, _, _)) = duplicate_bitmap(piece) {
            let path = super::capture::save_file(copy, app).map(PathBuf::from);
            DeleteObject(copy);
            path
        } else {
            None
        };
    let copied = super::capture::copy_bitmap(piece);
    let bar = BAR.load(Relaxed) as HWND;
    if bar.is_null() {
        if let Some((bmp, _, _)) = dup { DeleteObject(bmp); }
        return copied;
    }
    let pending = PendingShot { bmp: dup.map_or(0, |(b, _, _)| b as isize), copied, w, h, time: now_hms(), saved_path };
    let (id, displaced) = match PENDING.lock() {
        Ok(mut slot) => slot.push(pending),
        Err(e) => e.into_inner().push(pending),
    };
    if let Some(old) = displaced {
        free_bmp(old.bmp);
    }
    if PostMessageW(bar, SNIP, 14, id as isize) == 0 {
        let dropped = match PENDING.lock() {
            Ok(mut slot) => slot.take_if_id(id),
            Err(e) => e.into_inner().take_if_id(id),
        };
        if let Some(p) = dropped {
            free_bmp(p.bmp);
        }
    }
    copied
}

fn title_for(copied: bool) -> String {
    if copied {
        tr!("topbar.screenshot_copied_to_clipboard_2").to_string()
    } else {
        tr!("topbar.could_not_copy_screenshot_to_clipboard").to_string()
    }
}

/// Drains pending auto-copy captures according to `Opt::ShotHint`, keyed by unique `capture_id` for preview cards.
pub(crate) unsafe fn show_pending(bar: HWND) {
    let items = match PENDING.lock() {
        Ok(mut slot) => slot.drain_all(),
        Err(e) => e.into_inner().drain_all(),
    };
    let hint = opt(Opt::ShotHint);
    let click = tr!("topbar.click_to_edit");
    for (id, p) in items {
        match auto_notice(hint, p.copied) {
            AutoNotice::Skip => free_bmp(p.bmp),
            AutoNotice::BriefPill => {
                free_bmp(p.bmp);
                if !popups::osd_suppressed() {
                    clip::hint::show(bar, false);
                }
            }
            AutoNotice::BriefError => {
                free_bmp(p.bmp);
                say(bar, title_for(false));
            }
            AutoNotice::PreviewCard => {
                let has_bmp = p.bmp != 0;
                let (copied, w, h, time) = (p.copied, p.w, p.h, p.time.clone());
                ACTIVE.with_borrow_mut(|map| {
                    if let Some(old) = map.insert(id, ActiveAuto { id, bmp: p.bmp as HBITMAP, copied, w, h, time: p.time, saved_path: p.saved_path }) {
                        free_bmp(old.bmp as isize);
                    }
                });
                let body = format_sub("", w, h, has_bmp.then_some(click)).trim_start_matches(" · ").to_string();
                notify_ui::push_shot_auto(id, copied, w, h, has_bmp, title_for(copied), body, time);
            }
        }
    }
}

pub(crate) fn on() -> bool {
    ACTIVE.with_borrow(|a| !a.is_empty())
}

pub(crate) fn bmp_for(id: u64) -> Option<HBITMAP> {
    ACTIVE.with_borrow(|a| a.get(&id).filter(|x| !x.bmp.is_null()).map(|x| x.bmp))
}

pub(crate) fn forget_id(id: u64) {
    if let Some(old) = ACTIVE.with_borrow_mut(|a| a.remove(&id)) {
        unsafe { free_bmp(old.bmp as isize); }
    }
}

pub(crate) fn forget_all() {
    let all: Vec<ActiveAuto> = ACTIVE.with_borrow_mut(|a| a.drain().map(|(_, v)| v).collect());
    for old in all {
        unsafe { free_bmp(old.bmp as isize); }
    }
}

pub(crate) fn status() -> Option<(bool, bool)> {
    ACTIVE.with_borrow(|a| a.values().max_by_key(|x| x.id).map(|x| (x.copied, !x.bmp.is_null())))
}

pub(crate) fn bmp() -> Option<HBITMAP> {
    ACTIVE.with_borrow(|a| a.values().max_by_key(|x| x.id).filter(|x| !x.bmp.is_null()).map(|x| x.bmp))
}

pub(crate) fn forget() {
    forget_all();
}

pub(crate) fn data() -> Option<(String, String)> {
    let click = tr!("topbar.click_to_edit");
    ACTIVE.with_borrow(|a| {
        let x = a.values().max_by_key(|x| x.id)?;
        let has_bmp = !x.bmp.is_null();
        let sub = format_sub(&x.time, x.w, x.h, has_bmp.then_some(click));
        Some((title_for(x.copied), sub))
    })
}

/// Opens the retained original capture matching `id` in the screenshot editor without touching the clipboard.
pub(crate) unsafe fn edit_id(_bar: HWND, id: u64) -> bool {
    let Some((hb, saved)) = ACTIVE.with_borrow(|a| a.get(&id).map(|x| (x.bmp, x.saved_path.clone()))) else {
        return false;
    };
    let path = match saved {
        Some(p) if p.is_file() => p,
        _ => {
            if hb.is_null() { return false; }
            let ext = super::capture::configured_ext();
            let path = temp_edit_path(id, ext);
            if !super::capture::encode(hb, &path, ext) { return false; }
            path
        }
    };
    if !super::editor::open_editor(&path) { return false; }
    notify_ui::remove_shot_auto(id);
    true
}

/// Retries copying the retained capture matching `id` to the clipboard after an initial copy failure.
pub(crate) unsafe fn retry_copy_id(_bar: HWND, id: u64) -> bool {
    let hb = ACTIVE.with_borrow(|a| a.get(&id).filter(|x| !x.copied && !x.bmp.is_null()).map(|x| x.bmp));
    let Some(hb) = hb else { return false };
    let Some((dup, _, _)) = duplicate_bitmap(hb) else { return false };
    if super::capture::copy_bitmap(dup) {
        ACTIVE.with_borrow_mut(|a| if let Some(x) = a.get_mut(&id) { x.copied = true; });
        notify_ui::update_shot_auto_copied(id, title_for(true));
        return true;
    }
    false
}

pub(crate) unsafe fn edit(bar: HWND) {
    if let Some(id) = ACTIVE.with_borrow(|a| a.keys().max().copied()) { let _ = edit_id(bar, id); }
}

pub(crate) unsafe fn retry_copy(bar: HWND) {
    if let Some(id) = ACTIVE.with_borrow(|a| a.keys().max().copied()) { let _ = retry_copy_id(bar, id); }
}

pub(crate) unsafe fn dismiss(bar: HWND) {
    forget_all();
    hide_tip(bar);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_saves_to_file_unless_no_file_option_is_set() {
        assert!(wants_file(0), "absent topbar-shot-no-file.txt means To a file is on");
        assert!(!wants_file(1), "topbar-shot-no-file.txt = 1 turns To a file off");
        assert!(!wants_file(2));
    }

    #[test]
    fn resolve_auto_action_handles_precedence_and_video() {
        use crate::shotup::Expiry;
        assert_eq!(resolve_auto_action(false, 0, false), None);
        assert_eq!(resolve_auto_action(true, 0, false), Some(AutoAction::Copy));
        assert_eq!(resolve_auto_action(false, 1, false), Some(AutoAction::Upload(Expiry::H1)));
        assert_eq!(resolve_auto_action(false, 4, false), Some(AutoAction::Upload(Expiry::H72)));
        assert_eq!(resolve_auto_action(true, 2, false), Some(AutoAction::Upload(Expiry::H12)));
        assert_eq!(resolve_auto_action(true, 99, false), Some(AutoAction::Copy));
        assert_eq!(resolve_auto_action(false, 99, false), None);
        assert_eq!(resolve_auto_action(true, 0, true), None);
        assert_eq!(resolve_auto_action(false, 3, true), None);
        assert_eq!(resolve_auto_action(true, 3, true), None);
    }

    #[test]
    fn resolve_auto_action_covers_off_copy_expiries_invalid_video_and_precedence() {
        assert_eq!(resolve_auto_action(false, 0, false), None);
        assert_eq!(resolve_auto_action(true, 0, false), Some(AutoAction::Copy));

        for (opt, expected) in [
            (1, shotup::Expiry::H1),
            (2, shotup::Expiry::H12),
            (3, shotup::Expiry::H24),
            (4, shotup::Expiry::H72),
        ] {
            assert_eq!(resolve_auto_action(false, opt, false), Some(AutoAction::Upload(expected)));
            // Valid auto-upload expiry deterministically takes precedence over auto-copy.
            assert_eq!(resolve_auto_action(true, opt, false), Some(AutoAction::Upload(expected)));
            // Video captures never auto-complete.
            assert_eq!(resolve_auto_action(false, opt, true), None);
            assert_eq!(resolve_auto_action(true, opt, true), None);
        }

        // Invalid auto-upload values are ignored and fall back to auto-copy if enabled.
        for bad in [5, 99, u32::MAX] {
            assert_eq!(resolve_auto_action(false, bad, false), None);
            assert_eq!(resolve_auto_action(true, bad, false), Some(AutoAction::Copy));
            assert_eq!(resolve_auto_action(true, bad, true), None);
        }

        assert_eq!(resolve_auto_action(false, 0, true), None);
        assert_eq!(resolve_auto_action(true, 0, true), None);
    }

    #[test]
    fn auto_notice_matches_shot_hint_contract() {
        assert_eq!(auto_notice(0, true), AutoNotice::PreviewCard);
        assert_eq!(auto_notice(0, false), AutoNotice::PreviewCard);
        assert_eq!(auto_notice(1, true), AutoNotice::Skip);
        assert_eq!(auto_notice(1, false), AutoNotice::Skip);
        assert_eq!(auto_notice(2, true), AutoNotice::BriefPill);
        assert_eq!(auto_notice(2, false), AutoNotice::BriefError);
        assert_eq!(auto_notice(3, true), AutoNotice::PreviewCard);
        assert_eq!(auto_notice(3, false), AutoNotice::PreviewCard);
        assert_eq!(auto_notice(u32::MAX, true), AutoNotice::PreviewCard);
        assert_eq!(auto_notice(u32::MAX, false), AutoNotice::PreviewCard);
    }

    #[test]
    fn rapid_captures_queue_in_order_and_evict_oldest_past_cap() {
        let mut slot = PendingSlot::new();
        assert_eq!(slot.push("first"), (1, None));
        assert_eq!(slot.push("second"), (2, None));
        assert_eq!(slot.push("third"), (3, None));
        assert_eq!(slot.take_if_id(2), Some("second"));
        assert_eq!(slot.drain_all(), vec![(1, "first"), (3, "third")]);
        assert!(slot.drain_all().is_empty());
        for i in 0..MAX_PENDING_AUTO {
            assert_eq!(slot.push("old").1, None, "slot {i}");
        }
        assert_eq!(slot.push("new").1, Some("old"));
    }

    #[test]
    fn notice_actions_require_retained_bitmap_for_edit_and_retry() {
        assert_eq!(notice_actions(true, true), (false, true, false));
        assert_eq!(notice_actions(false, true), (true, true, false));
        assert_eq!(notice_actions(true, false), (false, false, false));
        assert_eq!(notice_actions(false, false), (false, false, false));
    }

    #[test]
    fn sub_line_omits_edit_prompt_without_retained_bitmap() {
        assert_eq!(format_sub("12:00:00", 640, 480, Some("Click to edit")), "12:00:00 · 640 × 480 · Click to edit");
        assert_eq!(format_sub("12:00:00", 640, 480, None), "12:00:00 · 640 × 480");
        assert_eq!(format_sub("12:00:00", 0, 0, None), "12:00:00");
    }

    #[test]
    fn duplicate_bitmap_rejects_null_handle() {
        assert_eq!(unsafe { duplicate_bitmap(null_mut()) }, None);
    }

    #[test]
    fn temp_edit_path_includes_unique_capture_id_and_format() {
        let p1 = temp_edit_path(1, "png");
        let p2 = temp_edit_path(2, "jpg");
        let p3 = temp_edit_path(3, "webp");
        assert_ne!(p1, p2);
        assert_eq!(p1.extension().and_then(|e| e.to_str()), Some("png"));
        assert_eq!(p2.extension().and_then(|e| e.to_str()), Some("jpg"));
        assert_eq!(p3.extension().and_then(|e| e.to_str()), Some("webp"));
    }
}
