//! The tray icons apps register with Shell_NotifyIcon: reading the message and keeping the list. Pure and tested;
//! `traywin` is the window that receives the messages and the clicks that go back to the apps.
//!
//! Shell_NotifyIcon sends WM_COPYDATA (dwData 1) to the first "Shell_TrayWnd" window: u32 magic, u32 NIM_* operation,
//! then NOTIFYICONDATAW with 32-bit handles on every platform: hWnd@12 uID@16 uFlags@20 uCallbackMessage@24
//! hIcon@28 szTip@32..288 dwState@288 dwStateMask@292 uVersion@808 guidItem@944, 964 bytes. The same layout topbar
//! reads (plugins/topbar/src/tray.rs).

pub const TRAY_DATA: usize = 964;

pub const NIM_ADD: u32 = 0;
pub const NIM_MODIFY: u32 = 1;
pub const NIM_DELETE: u32 = 2;
pub const NIM_SETVERSION: u32 = 4;

const NIF_MESSAGE: u32 = 0x01;
const NIF_ICON: u32 = 0x02;
const NIF_TIP: u32 = 0x04;
const NIF_STATE: u32 = 0x08;
const NIF_GUID: u32 = 0x20;
const NIS_HIDDEN: u32 = 0x01;

/// Picture keys of tray icons in the renderer's cache: their own range, apart from the dock's.
const KEY_BASE: u64 = 1 << 62;

/// One Shell_NotifyIcon call. Handles are kept as numbers: the icon belongs to another process until copied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotifyMsg {
    pub op: u32,
    pub hwnd: isize,
    pub uid: u32,
    pub flags: u32,
    pub callback: u32,
    pub icon: isize,
    pub tip: String,
    pub state: u32,
    pub state_mask: u32,
    pub version: u32,
    /// All zero without NIF_GUID.
    pub guid: [u8; 16],
}

/// Reads one message; None when it is too short (any program can send WM_COPYDATA to the window).
pub fn parse(d: &[u8]) -> Option<NotifyMsg> {
    if d.len() < TRAY_DATA {
        return None;
    }
    let u = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
    // Handles travel as 32 bits; sign-extend them as Windows does.
    let handle = |o: usize| u(o) as i32 as isize;
    let flags = u(20);
    let mut guid = [0u8; 16];
    if flags & NIF_GUID != 0 {
        guid.copy_from_slice(&d[944..960]);
    }
    let tip: Vec<u16> = d[32..288].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    Some(NotifyMsg {
        op: u(4),
        hwnd: handle(12),
        uid: u(16),
        flags,
        callback: u(24),
        icon: handle(28),
        tip: String::from_utf16_lossy(&tip),
        state: u(288),
        state_mask: u(292),
        version: u(808),
        guid,
    })
}

/// Shell_NotifyIconGetRect (WM_COPYDATA dwData 3): u32 magic, u32 op, u32 size, pad, hWnd@16 uID@20 guid@24.
/// Op 1 asks for the icon's left and top, op 2 for its width and height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RectQuery {
    pub op: u32,
    pub hwnd: isize,
    pub uid: u32,
    pub guid: [u8; 16],
}

pub fn parse_rect_query(d: &[u8]) -> Option<RectQuery> {
    if d.len() < 40 {
        return None;
    }
    let u = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
    let mut guid = [0u8; 16];
    guid.copy_from_slice(&d[24..40]);
    Some(RectQuery { op: u(4), hwnd: u(16) as i32 as isize, uid: u(20), guid })
}

/// The answer to a RectQuery for an icon drawn at `(left, top, right, bottom)`: two 16-bit values in one result.
pub fn rect_answer(op: u32, r: (i32, i32, i32, i32)) -> Option<isize> {
    let (a, b) = match op {
        1 => (r.0, r.1),
        2 => (r.2 - r.0, r.3 - r.1),
        _ => return None,
    };
    Some(((a as u32 & 0xFFFF) | ((b as u32) << 16)) as i32 as isize)
}

/// Explorer's own volume, network and power icons ({7820AE73/74/75-23E3-4229-82C1-E41CB67D5B9C}): veloce has pills
/// for those. Explorer's other icons (printer queue, Safely Remove Hardware, microphone in use) stay.
pub fn own_icon(guid: &[u8; 16]) -> bool {
    matches!(guid[0], 0x73..=0x75) && guid[1..] == [0xAE, 0x20, 0x78, 0xE3, 0x23, 0x29, 0x42, 0x82, 0xC1, 0xE4, 0x1C, 0xB6, 0x7D, 0x5B, 0x9C]
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrayIcon {
    pub hwnd: isize,
    pub uid: u32,
    pub guid: [u8; 16],
    /// The message the app wants for clicks (0: none) and the version that decides its form.
    pub callback: u32,
    pub version: u32,
    /// Our own copy of the app's icon (0: none, or the off half of a blink).
    pub icon: isize,
    /// The renderer's key for the picture of `icon`; a new icon gets a new key.
    pub key: u64,
    pub hidden: bool,
    pub tip: String,
}

impl TrayIcon {
    fn is(&self, m: &NotifyMsg) -> bool {
        // An icon with a GUID is known by it alone: some apps send later calls with no window and id 0.
        if m.guid != [0; 16] { self.guid == m.guid } else { self.guid == [0; 16] && self.hwnd == m.hwnd && self.uid == m.uid }
    }
}

#[derive(Debug, Default)]
pub struct Tray {
    pub icons: Vec<TrayIcon>,
    next_key: u64,
    /// Icon copies and picture keys no longer used: the caller destroys and forgets them.
    pub dropped: Vec<(isize, u64)>,
}

impl Tray {
    /// Applies one call. `copy` makes our own copy of an app's icon handle (0 when it fails). True when what the bar
    /// shows changed: an icon came, went, changed its picture or its visibility.
    pub fn apply(&mut self, m: &NotifyMsg, mut copy: impl FnMut(isize) -> isize) -> bool {
        let pos = self.icons.iter().position(|x| x.is(m));
        match (m.op, pos) {
            (NIM_DELETE, Some(i)) => {
                let x = self.icons.remove(i);
                self.dropped.push((x.icon, x.key));
                true
            }
            (NIM_SETVERSION, Some(i)) => {
                self.icons[i].version = m.version;
                false
            }
            (NIM_ADD | NIM_MODIFY, _) => {
                let i = match pos {
                    Some(i) => i,
                    // a change to an icon we never saw, an icon without a window to send clicks to, or one veloce draws
                    None if m.op == NIM_MODIFY || m.hwnd == 0 || own_icon(&m.guid) => return false,
                    None => {
                        self.icons.push(TrayIcon { hwnd: m.hwnd, uid: m.uid, guid: m.guid, ..Default::default() });
                        self.icons.len() - 1
                    }
                };
                let mut changed = pos.is_none();
                let key = KEY_BASE | self.next_key;
                let x = &mut self.icons[i];
                if m.hwnd != 0 {
                    // the app made a new window: later clicks go there
                    x.hwnd = m.hwnd;
                    x.uid = m.uid;
                }
                if m.flags & NIF_MESSAGE != 0 {
                    x.callback = m.callback;
                }
                if m.flags & NIF_ICON != 0 {
                    // hIcon 0 is the off half of a blink, not "no change"
                    let new = if m.icon == 0 { 0 } else { copy(m.icon) };
                    if new != 0 || m.icon == 0 {
                        if x.icon != 0 || x.key != 0 {
                            self.dropped.push((x.icon, x.key));
                        }
                        x.icon = new;
                        x.key = if new == 0 { 0 } else { key };
                        changed = true;
                    }
                }
                if m.flags & NIF_TIP != 0 {
                    x.tip = m.tip.clone();
                }
                if m.flags & NIF_STATE != 0 && m.state_mask & NIS_HIDDEN != 0 {
                    let hidden = m.state & NIS_HIDDEN != 0;
                    changed |= x.hidden != hidden;
                    x.hidden = hidden;
                }
                if self.icons[i].key == key {
                    self.next_key += 1;
                }
                changed
            }
            _ => false,
        }
    }

    /// Forgets the icons of apps whose window is gone (the app crashed or was killed without deleting its icon).
    pub fn prune(&mut self, alive: impl Fn(isize) -> bool) -> bool {
        let before = self.icons.len();
        let mut kept = Vec::with_capacity(before);
        for x in self.icons.drain(..) {
            if alive(x.hwnd) {
                kept.push(x);
            } else {
                self.dropped.push((x.icon, x.key));
            }
        }
        self.icons = kept;
        self.icons.len() != before
    }

    /// The icons the bar shows, in the order the apps added them.
    pub fn shown(&self) -> impl Iterator<Item = &TrayIcon> {
        self.icons.iter().filter(|x| !x.hidden)
    }
}

/// How `n` shown icons divide with at most `max` on the bar: (on the bar, behind "+N").
pub fn split(n: usize, max: usize) -> (usize, usize) {
    let bar = n.min(max.max(1));
    (bar, n - bar)
}

/// The message Explorer posts to an app when the pointer comes over its icon (some apps update their tooltip then).
pub fn hover_message(icon: &TrayIcon, pt: (i32, i32)) -> Option<(usize, isize)> {
    const WM_MOUSEMOVE: u32 = 0x0200;
    if icon.callback == 0 {
        return None;
    }
    Some(if icon.version >= 4 {
        (((pt.0 as u32 & 0xFFFF) | ((pt.1 as u32) << 16)) as usize, (WM_MOUSEMOVE | ((icon.uid & 0xFFFF) << 16)) as isize)
    } else {
        (icon.uid as usize, WM_MOUSEMOVE as isize)
    })
}

/// The messages Explorer posts to an app for a click on its icon, as (wParam, lParam) pairs. Version 4 icons get the
/// pointer in wParam and the event and id in lParam; older ones the id and the event. From version 3 on a left click also
/// gets NIN_SELECT and a right click WM_CONTEXTMENU; many apps open only on the button-up or the double click.
pub fn click_messages(icon: &TrayIcon, left: bool, double: bool, pt: (i32, i32)) -> Vec<(usize, isize)> {
    const WM_CONTEXTMENU: u32 = 0x007B;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONDOWN: u32 = 0x0204;
    const WM_RBUTTONUP: u32 = 0x0205;
    const NIN_SELECT: u32 = 0x0400;
    if icon.callback == 0 {
        return Vec::new();
    }
    let mut events = if left { vec![WM_LBUTTONDOWN, WM_LBUTTONUP] } else { vec![WM_RBUTTONDOWN, WM_RBUTTONUP] };
    if icon.version >= 3 {
        events.push(if left { NIN_SELECT } else { WM_CONTEXTMENU });
    }
    if left && double {
        events.push(WM_LBUTTONDBLCLK);
    }
    events
        .into_iter()
        .map(|ev| {
            if icon.version >= 4 {
                (((pt.0 as u32 & 0xFFFF) | ((pt.1 as u32) << 16)) as usize, (ev | ((icon.uid & 0xFFFF) << 16)) as isize)
            } else {
                (icon.uid as usize, ev as isize)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(op: u32, hwnd: u32, uid: u32, flags: u32) -> Vec<u8> {
        let mut d = vec![0u8; TRAY_DATA];
        let mut put = |o: usize, v: u32| d[o..o + 4].copy_from_slice(&v.to_le_bytes());
        put(0, 0x34753423);
        put(4, op);
        put(12, hwnd);
        put(16, uid);
        put(20, flags);
        d
    }

    fn set(d: &mut [u8], o: usize, v: u32) {
        d[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn add(hwnd: u32, uid: u32, icon: u32) -> NotifyMsg {
        let mut d = msg(NIM_ADD, hwnd, uid, NIF_MESSAGE | NIF_ICON | NIF_TIP);
        set(&mut d, 24, 0x8001);
        set(&mut d, 28, icon);
        for (i, c) in "Hello".encode_utf16().enumerate() {
            d[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes());
        }
        parse(&d).unwrap()
    }

    #[test]
    fn reads_a_message() {
        let m = add(0x1234, 7, 0x99);
        assert_eq!((m.op, m.hwnd, m.uid, m.callback, m.icon), (NIM_ADD, 0x1234, 7, 0x8001, 0x99));
        assert_eq!(m.tip, "Hello");
        assert_eq!(m.guid, [0; 16]);
        assert!(parse(&[0u8; 100]).is_none(), "a short message is dropped");
        // handles are sign-extended
        assert_eq!(parse(&msg(NIM_ADD, 0xFFFF_FFFE, 0, 0)).unwrap().hwnd, -2);
    }

    #[test]
    fn add_modify_delete() {
        let mut t = Tray::default();
        assert!(t.apply(&add(1, 7, 0x99), |h| h + 1000));
        assert_eq!(t.icons.len(), 1);
        assert_eq!(t.icons[0].icon, 0x99 + 1000);
        let key = t.icons[0].key;
        assert_ne!(key, 0);
        // a new picture: a new copy and a new key, the old ones dropped
        let mut d = msg(NIM_MODIFY, 1, 7, NIF_ICON);
        set(&mut d, 28, 0x55);
        assert!(t.apply(&parse(&d).unwrap(), |h| h + 1000));
        assert_ne!(t.icons[0].key, key);
        assert_eq!(t.dropped, [(0x99 + 1000, key)]);
        // only a tooltip: nothing to redraw
        assert!(!t.apply(&parse(&msg(NIM_MODIFY, 1, 7, NIF_TIP)).unwrap(), |h| h));
        assert!(t.apply(&parse(&msg(NIM_DELETE, 1, 7, 0)).unwrap(), |h| h));
        assert!(t.icons.is_empty());
        assert_eq!(t.dropped.len(), 2);
    }

    #[test]
    fn blink_clears_the_picture() {
        let mut t = Tray::default();
        t.apply(&add(1, 7, 0x99), |h| h);
        assert!(t.apply(&parse(&msg(NIM_MODIFY, 1, 7, NIF_ICON)).unwrap(), |h| h));
        assert_eq!((t.icons[0].icon, t.icons[0].key), (0, 0));
        assert_eq!(t.shown().count(), 1, "the slot stays, so the bar does not jump");
    }

    #[test]
    fn ignored_messages() {
        let mut t = Tray::default();
        assert!(!t.apply(&parse(&msg(NIM_MODIFY, 1, 7, NIF_ICON)).unwrap(), |h| h), "modify of an unknown icon");
        assert!(!t.apply(&add(0, 7, 0x99), |h| h), "no window to send clicks to");
        let mut d = msg(NIM_ADD, 1, 0, NIF_GUID);
        d[944..960].copy_from_slice(&[0x74, 0xAE, 0x20, 0x78, 0xE3, 0x23, 0x29, 0x42, 0x82, 0xC1, 0xE4, 0x1C, 0xB6, 0x7D, 0x5B, 0x9C]);
        assert!(!t.apply(&parse(&d).unwrap(), |h| h), "Explorer's network icon: veloce has a pill");
        assert!(t.icons.is_empty());
    }

    #[test]
    fn a_guid_icon_is_known_by_its_guid() {
        let mut t = Tray::default();
        let mut d = msg(NIM_ADD, 5, 0, NIF_GUID | NIF_ICON);
        d[944] = 0x11;
        set(&mut d, 28, 0x99);
        t.apply(&parse(&d).unwrap(), |h| h);
        // a later delete without a window still finds it
        let mut del = msg(NIM_DELETE, 0, 0, NIF_GUID);
        del[944] = 0x11;
        assert!(t.apply(&parse(&del).unwrap(), |h| h));
        assert!(t.icons.is_empty());
    }

    #[test]
    fn hidden_icons_are_not_shown() {
        let mut t = Tray::default();
        t.apply(&add(1, 7, 0x99), |h| h);
        let mut d = msg(NIM_MODIFY, 1, 7, NIF_STATE);
        set(&mut d, 288, NIS_HIDDEN);
        set(&mut d, 292, NIS_HIDDEN);
        assert!(t.apply(&parse(&d).unwrap(), |h| h));
        assert_eq!(t.shown().count(), 0);
    }

    #[test]
    fn dead_apps_lose_their_icons() {
        let mut t = Tray::default();
        t.apply(&add(1, 7, 0x99), |h| h);
        t.apply(&add(2, 7, 0x98), |h| h);
        assert!(t.prune(|h| h == 2));
        assert_eq!(t.icons.len(), 1);
        assert!(!t.prune(|_| true));
    }

    #[test]
    fn clicks_by_version() {
        let mut x = TrayIcon { uid: 7, callback: 0x8001, ..Default::default() };
        assert_eq!(click_messages(&x, true, false, (10, 20)), [(7, 0x201), (7, 0x202)]);
        x.version = 4;
        let v = click_messages(&x, false, false, (10, 20));
        assert_eq!(v.len(), 3);
        assert_eq!(v[2], (10 | 20 << 16, 0x7B | 7 << 16));
        assert_eq!(click_messages(&x, true, true, (0, 0)).last().map(|m| m.1 & 0xFFFF), Some(0x203));
        x.callback = 0;
        assert!(click_messages(&x, true, false, (0, 0)).is_empty());
    }

    #[test]
    fn overflow_split() {
        assert_eq!(split(3, 8), (3, 0));
        assert_eq!(split(10, 8), (8, 2));
        assert_eq!(split(5, 0), (1, 4), "at least one icon stays on the bar");
        assert_eq!(split(0, 8), (0, 0));
    }

    #[test]
    fn hover_by_version() {
        let mut x = TrayIcon { uid: 7, callback: 0x8001, ..Default::default() };
        assert_eq!(hover_message(&x, (1, 2)), Some((7, 0x200)));
        x.version = 4;
        assert_eq!(hover_message(&x, (1, 2)), Some((1 | 2 << 16, 0x200 | 7 << 16)));
        x.callback = 0;
        assert_eq!(hover_message(&x, (1, 2)), None);
    }

    #[test]
    fn rect_queries() {
        let mut d = vec![0u8; 40];
        d[4] = 2;
        d[16] = 9;
        d[20] = 3;
        let q = parse_rect_query(&d).unwrap();
        assert_eq!((q.op, q.hwnd, q.uid), (2, 9, 3));
        assert_eq!(rect_answer(1, (100, 5, 132, 37)), Some(100 | 5 << 16));
        assert_eq!(rect_answer(2, (100, 5, 132, 37)), Some(32 | 32 << 16));
        assert_eq!(rect_answer(9, (0, 0, 0, 0)), None);
    }
}
