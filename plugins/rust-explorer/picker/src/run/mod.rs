//! The message loop, and what is open: a folder arrives, its rows, names and buttons follow.
mod act;

use super::*;
use controls::text;
use listing::Result as Answer;
use trail::{Step, Trail, child_towards};
use window::shown;
use windows_sys::Win32::UI::Accessibility::NotifyWinEvent;
use winrust_common::file_text::items_text;

const HOST: usize = 1; // timers: is the hidden dialog of the other program still there
const SLOW: usize = 2; // the folder takes long

struct Run<'a> {
    v: &'a View,
    reader: &'a Reader,
    filters: &'a [(&'a str, &'a str)],
    current: PathBuf,
    trail: Trail,
    going: Option<Step>, // a folder is being read
    mask: String,        // `*.txt` typed as the name; empty = the chosen file type
    put: String,         // what the name field has from us, or from an Enter that went on with it: anything else is being typed
    row: bool,           // and it is the name of a row, to be taken as it is
    query: String,       // what the rows are filtered by
    address: bool,       // the folder being read was typed as an address
    into: Option<String>, // files: the folder selected in the list, which Open goes into
    held: Option<(String, Vec<(i32, u32, isize)>)>, // the folder of this name is getting another: what was pressed meanwhile waits for it
}

pub(crate) unsafe fn run(v: &View, reader: &Reader, filters: &[(&str, &str)], host: HWND) -> Choice {
    let h = v.hwnd.get();
    let mut s = Run { v, reader, filters, current: PathBuf::new(), trail: Trail::default(), going: Some(Step::To), mask: String::new(), put: String::new(), row: false, query: String::new(), address: false, into: None, held: None };
    if !host.is_null() {
        // A second native Show can arrive while we are creating the controls.
        if IsWindowVisible(host) != 0 {
            let start = std::time::Instant::now();
            if ShowWindowAsync(host, SW_HIDE) == 0 { return Choice::Windows; }
            while IsWindowVisible(host) != 0 {
                if start.elapsed().as_millis() >= 100 { return Choice::Windows; }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        if IsWindow(host) == 0 || SetTimer(h, HOST, 500, None) == 0 { return Choice::Windows; }
    }
    // most folders are read by now: the window opens with its rows, not empty first
    match reader.soon(Duration::from_millis(60)) {
        Some(a) => if let Some(choice) = s.arrived(a) { return choice; },
        None => s.slow(),
    }
    s.show();
    SetFocus(v.control(if v.folders { LIST } else { NAME }));
    let mut m = MSG::default();
    while IsWindow(h) != 0 {
        v.keep_focus(); // a clipboard tool takes it before this window is told that it is no longer the active one (#5493)
        if !winrust_common::msg::next(&mut m) {
            if m.message == WM_QUIT { PostQuitMessage(m.wParam as i32); return Choice::Windows; }
            return Choice::Cancel;
        }
        let choice = match m.message {
            READY if m.hwnd == h => reader.next().and_then(|a| s.arrived(a)),
            ACTION if m.hwnd == h => s.act((m.wParam & 0xFFFF) as i32, (m.wParam >> 16) as u32, m.lParam),
            WM_TIMER if m.hwnd == h && m.wParam == HOST => (IsWindow(host) == 0 || IsWindowVisible(host) != 0).then_some(Choice::Windows),
            WM_TIMER if m.hwnd == h && m.wParam == SLOW => { s.slow(); None }
            WM_KEYDOWN | WM_SYSKEYDOWN if m.hwnd == h || IsChild(h, m.hwnd) != 0 => match s.key(&m) {
                Some(done) => done,
                None => { s.pass(&m); None }
            },
            _ => { s.pass(&m); None }
        };
        if let Some(choice) = choice { return choice; }
    }
    Choice::Windows
}

impl Run<'_> {
    /// Shows the window once it is painted: until then what is on screen would be white. A cloaked window can paint.
    unsafe fn show(&self) {
        let h = self.v.hwnd.get();
        let cloak = |on: i32| { DwmSetWindowAttribute(h, DWMWA_CLOAK as u32, &on as *const _ as _, 4); };
        cloak(1);
        ShowWindow(h, SW_SHOWNORMAL);
        RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE|RDW_ERASE|RDW_FRAME|RDW_ALLCHILDREN|RDW_UPDATENOW);
        cloak(0);
        SetForegroundWindow(h);
    }

    unsafe fn pass(&self, m: &MSG) {
        // the field in a row and the open list of file types end with Enter and Esc themselves
        let own = !list::editing(self.v).is_null() && m.hwnd == list::editing(self.v);
        if own || IsDialogMessageW(self.v.hwnd.get(), m) == 0 { TranslateMessage(m); DispatchMessageW(m); }
        for (msg, wp, lp) in self.v.late.take() { PostMessageW(self.v.hwnd.get(), msg, wp, lp); }
    }

    unsafe fn go(&mut self, path: PathBuf, want: Want, step: Step) -> Option<Choice> {
        if path.as_os_str().is_empty() { return None; }
        self.going = Some(step);
        SetTimer(self.v.hwnd.get(), SLOW, 150, None);
        (!self.reader.request(path, want)).then_some(Choice::Windows)
    }

    unsafe fn slow(&self) {
        KillTimer(self.v.hwnd.get(), SLOW);
        if self.going.is_none() { return; }
        if self.current.as_os_str().is_empty() { list::loading(self.v, true); }
        self.say(strings::loading(), false);
    }

    unsafe fn say(&self, s: &str, failed: bool) {
        let status = self.v.control(STATUS);
        self.v.failed.set(failed);
        if text(status) == s { InvalidateRect(status, null(), 1); return; }
        SetWindowTextW(status, w(s).as_ptr());
        NotifyWinEvent(EVENT_OBJECT_LIVEREGIONCHANGED, status, OBJID_CLIENT, CHILDID_SELF as i32);
    }

    unsafe fn arrived(&mut self, a: Answer) -> Option<Choice> {
        KillTimer(self.v.hwnd.get(), SLOW);
        let step = self.going.take().unwrap_or(Step::Stay);
        let (held, address) = (self.held.take(), std::mem::take(&mut self.address));
        match a {
            Answer::Picked(p) => return Some(Choice::File(p)),
            Answer::Failed(e) => {
                if self.current.as_os_str().is_empty() { return Some(Choice::Windows); }
                self.trail.gone(step);
                if !self.v.folders { self.put.clear(); } // the name was wrong here, but may be right in another folder
                self.buttons();
                // what was typed stays in its field, to be corrected
                let why = e.to_string();
                self.say(if e.raw_os_error().is_some() { why.split(" (os error").next().unwrap_or_default() } else { strings::unavailable() }, true);
            }
            Answer::Folder(p, rows, made) => {
                let same = p == self.current;
                let from = std::mem::replace(&mut self.current, p);
                self.trail.went(step, &from, &self.current);
                let kept = if same { list::selected(self.v).map(|(name, _)| name) } else { None };
                list::loading(self.v, false);
                list::fill(self.v, &self.current, rows);
                crumbs::set(self.v, &self.current);
                places::follow(self.v, &self.current);
                // another row was clicked to end typing the name: that one is meant
                let made = made.filter(|_| held.as_ref().is_none_or(|(old, _)| kept.as_ref().is_none_or(|k| k == old)));
                let typing = GetFocus() == self.v.control(LOCATION) && !address && text(self.v.control(LOCATION)) != shown(&from);
                if !typing { SetWindowTextW(self.v.control(LOCATION), w(&shown(&self.current)).as_ptr()); }
                if !same {
                    self.mask.clear();
                    self.into = None;
                }
                // a new folder is to be seen, whatever is searched for
                if (!same || made.is_some()) && GetWindowTextLengthW(self.v.control(QUERY)) > 0 { SetWindowTextW(self.v.control(QUERY), w("").as_ptr()); }
                let reveal = made.clone().or(kept.clone()).or_else(|| child_towards(&self.current, &from));
                self.arrange(reveal.as_deref(), made.is_some() || kept.is_some());
                // the open folder is the one to choose until a row or a name says otherwise
                if self.v.folders && (!same || made.is_some()) { match &made { Some(n) => self.name(n, true), None => self.name_here() } }
                // the name of a row is that of a file in the folder left; one that was typed stays
                if !self.v.folders && !same && text(self.v.control(NAME)) == self.put { self.name_here(); }
                self.buttons();
                if made.is_some() {
                    SetFocus(self.v.control(LIST));
                    if step == Step::Stay { list::rename(self.v); }
                } else if GetFocus() == self.v.control(LOCATION) && !typing || GetFocus() == self.v.control(PLACES) && step == Step::To { SetFocus(self.v.control(LIST)); }
            }
        }
        if let Some((_, held)) = held.filter(|_| !self.v.failed.get()) { for (id, event, data) in held { self.v.act(id, event, data); } } // "Select folder" right after typing the name means the new name
        // a button disabled while it had the focus leaves none behind
        if (GetFocus().is_null() || GetFocus() == self.v.hwnd.get() || IsWindowEnabled(GetFocus()) == 0) && GetForegroundWindow() == self.v.hwnd.get() { SetFocus(self.v.control(LIST)); }
        None
    }

    /// The name without a row: folders have the open one (This PC is none), files nothing.
    unsafe fn name_here(&mut self) {
        let here = if !self.v.folders || self.current == Path::new(THIS_PC) { String::new() } else { shown(&self.current) };
        self.name(&here, false);
    }

    unsafe fn name(&mut self, s: &str, row: bool) {
        self.put = s.into();
        self.row = row;
        SetWindowTextW(self.v.control(NAME), w(s).as_ptr());
    }

    /// Filters and sorts the rows, and says how many there are.
    unsafe fn arrange(&mut self, reveal: Option<&str>, select: bool) {
        self.query = text(self.v.control(QUERY));
        let i = SendMessageW(self.v.control(TYPES), CB_GETCURSEL, 0, 0) as usize;
        let mask = if !self.mask.is_empty() { &self.mask } else { self.filters.get(i).map_or("", |f| f.1) }; // "": no file
        let n = list::arrange(self.v, &self.query, mask, reveal, select);
        self.say(&if n == 0 { list::empty(self.v).into() } else { format!("{}  ·  {}", items_text(n), list::order_text(self.v)) }, false);
    }

    unsafe fn buttons(&self) {
        let pc = self.current == Path::new(THIS_PC);
        let named = self.into.is_some() || GetWindowTextLengthW(self.v.control(NAME)) > 0;
        for (id, on) in [(IDOK, named), (BACK, self.trail.target(Step::Back).is_some()), (FORWARD, self.trail.target(Step::Forward).is_some()), (UP, !pc), (NEW, !pc)] {
            let h = self.v.control(id);
            if !h.is_null() && (IsWindowEnabled(h) != 0) != on { EnableWindow(h, on as _); }
        }
    }
}
