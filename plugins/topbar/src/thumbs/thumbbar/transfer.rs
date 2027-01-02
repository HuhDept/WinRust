//! Copy transient ITaskbarList3 parameters on the receiving thread. Only icons
//! owned by Topbar and scalar button data can cross to the tray UI.
use super::*;

const MAX_WINDOWS: usize = 128;
const MAX_IMAGE_SLOTS: usize = 512;

pub(crate) struct Update {
    target: (usize, u32), // HWND and original process
    overlay: IconUpdate,
    buttons: Option<(bool, Vec<ButtonUpdate>)>,
    images: Option<Vec<Option<Arc<OwnedIcon>>>>,
}

impl Update {
    pub(crate) unsafe fn capture(w: HWND, msg: u32, lp: LPARAM) -> Option<Self> {
        let pid = crate::tray::window_pid(w);
        if pid == 0 { return None; }
        let mut update = Self {
            target: (w as usize, pid), overlay: IconUpdate::Keep, buttons: None, images: None,
        };
        match msg {
            SET_OVERLAY if lp == 0 => update.overlay = IconUpdate::Clear,
            SET_OVERLAY => update.overlay = IconUpdate::Set(OwnedIcon::copy_from(lp as HICON)?),
            THUMBBAR_ADD | THUMBBAR_UPDATE if lp != 0 => {
                let raw = wire::with_shared_bytes(lp, pid, parse_buttons)?;
                let got = materialize(raw, |h| OwnedIcon::copy_from(h as HICON));
                update.buttons = Some((msg == THUMBBAR_ADD, got));
            }
            THUMBBAR_SET_IMAGELIST if lp != 0 => {
                let images = wire::with_shared_bytes(lp, pid, |b| {
                    wire::imagelist_stream(b).and_then(|s| wire::decode_imagelist(s))
                })??;
                update.images = Some(images);
            }
            _ => return None,
        }
        Some(update)
    }

    fn absorb(&mut self, next: Self) {
        if !matches!(next.overlay, IconUpdate::Keep) { self.overlay = next.overlay; }
        if next.images.is_some() { self.images = next.images; }
        if let Some((add, changes)) = next.buttons {
            if add {
                self.buttons = Some((true, changes));
            } else {
                let (_, pending) = self.buttons.get_or_insert_with(|| (false, Vec::new()));
                for change in changes {
                    if let Some(prev) = pending.iter_mut().find(|b| b.id == change.id) {
                        if !matches!(change.icon, IconUpdate::Keep) { prev.icon = change.icon; }
                        prev.flags = change.flags.or(prev.flags);
                        prev.bitmap = change.bitmap.or(prev.bitmap);
                    } else if pending.len() < MAX_BTNS {
                        pending.push(change);
                    }
                }
            }
        }
    }

    /// Bound USER handle consumption while the UI is stalled. Keep the newest
    /// state per window and release the oldest entries first under pressure.
    pub(crate) fn enqueue(self, pending: &mut Vec<Self>) {
        let next = if let Some(i) = pending.iter().position(|x| x.target == self.target) {
            let mut prev = pending.remove(i);
            prev.absorb(self);
            prev
        } else { self };
        pending.push(next);
        let mut images = 0;
        for i in (0..pending.len()).rev() {
            images += pending[i].images.as_ref().map_or(0, Vec::len);
            if pending.len() - i > MAX_WINDOWS || images > MAX_IMAGE_SLOTS {
                pending.drain(..=i);
                break;
            }
        }
    }

    pub(crate) unsafe fn apply(self) {
        let (key, pid) = self.target;
        let w = key as HWND;
        if crate::tray::window_pid(w) != pid { return; }
        match self.overlay {
            IconUpdate::Keep => {}
            IconUpdate::Clear => set_overlay(w, null_mut()),
            IconUpdate::Set(icon) => set_overlay(w, icon.handle()),
        }
        if self.buttons.is_none() && self.images.is_none() { return; }
        TB.with_borrow_mut(|all| {
            all.retain(|e| IsWindow(e.hwnd as HWND) != 0);
            let slot = match all.iter().position(|e| e.hwnd == w as isize) {
                Some(i) => &mut all[i],
                None => {
                    all.push(WindowTb { hwnd: w as isize, buttons: Vec::new(), images: Vec::new() });
                    all.last_mut().unwrap()
                }
            };
            if let Some((add, got)) = self.buttons {
                if add { slot.buttons = from_updates(got); } else { merge(&mut slot.buttons, got); }
            }
            if let Some(images) = self.images { slot.images = images; }
            all.retain(|e| !e.buttons.is_empty() || !e.images.is_empty());
        });
        notify_preview();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(w: usize, slots: usize) -> Update {
        Update {
            target: (w, 42), overlay: IconUpdate::Keep, buttons: None,
            images: Some(vec![None; slots]),
        }
    }

    #[test]
    fn backlog_bounds_windows_and_image_slots_and_keeps_the_latest_state() {
        let mut queue = Vec::new();
        for w in 1..=MAX_WINDOWS + 1 { update(w, 0).enqueue(&mut queue); }
        assert_eq!(queue.len(), MAX_WINDOWS);
        assert_eq!(queue[0].target.0, 2);
        queue.clear();
        for w in [1, 2, 1, 3] { update(w, 256).enqueue(&mut queue); }
        assert_eq!(queue.iter().map(|u| u.target.0).collect::<Vec<_>>(), [1, 3]);
        update(1, 0).enqueue(&mut queue);
        assert_eq!(queue.len(), 2);
        assert!(queue[1].images.as_ref().unwrap().is_empty());
    }
}
