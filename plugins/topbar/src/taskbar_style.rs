use std::cell::Cell;
use std::fs::File;
use std::io::{ErrorKind, Read};
use winrust_common::style::{self, Pal};
use winrust_common::taskbar_style::{MAX_BYTES, TaskbarStyle, path};

thread_local! {
    static LOADED: Cell<Option<TaskbarStyle>> = const { Cell::new(None) };
    static PAINT: Cell<Option<(Pal, Option<u8>)>> = const { Cell::new(None) };
}

fn read() -> Option<TaskbarStyle> {
    let file = match File::open(path()?) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Some(TaskbarStyle::default()),
        Err(_) => return None,
    };
    let mut body = String::new();
    file.take(MAX_BYTES as u64 + 1).read_to_string(&mut body).ok()?;
    TaskbarStyle::decode(&body)
}

pub(super) fn poll() -> bool {
    read().is_some_and(|new| LOADED.replace(Some(new)).unwrap_or_default() != new)
}

pub(super) struct PaintScope(Option<(Pal, Option<u8>)>);

impl Drop for PaintScope {
    fn drop(&mut self) {
        PAINT.set(self.0);
    }
}

pub(super) fn scope() -> PaintScope {
    if LOADED.get().is_none() {
        LOADED.set(Some(read().unwrap_or_default()));
    }
    let taskbar = LOADED.get().unwrap_or_default();
    let paint = (taskbar != TaskbarStyle::default()).then(|| (taskbar.palette(*style::pal()), taskbar.button_radius));
    PaintScope(PAINT.replace(paint))
}

pub(super) fn pal() -> Pal {
    PAINT.get().map_or_else(|| *style::pal(), |(pal, _)| pal)
}

pub(super) fn button_diameter() -> i32 {
    crate::sc(PAINT.get().and_then(|(_, radius)| radius).map_or(8, |radius| 2 * i32::from(radius)))
}
