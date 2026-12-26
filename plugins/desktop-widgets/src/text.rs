//! A single DirectWrite pass per frame: every text of a card is collected first and drawn together.

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HDC};
use winrust_common::dwrite::{self, Run, TNUM};
use crate::theme::Ui;

pub const LEFT: u32 = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
pub const CENTER: u32 = LEFT | DT_CENTER;
pub const RIGHT: u32 = LEFT | DT_RIGHT;

struct Item {
    text: String,
    face: &'static str,
    weight: i32,
    px: i32,
    rect: RECT,
    color: u32,
    alpha: f32,
    flags: u32,
}

#[derive(Default)]
pub struct Texts {
    items: Vec<Item>,
}

impl Texts {
    pub fn new() -> Texts {
        Texts::default()
    }

    /// Adds a text whose box is in card-relative DIP.
    pub fn add(&mut self, ui: &Ui, text: impl Into<String>, face: &'static str, weight: i32, dip: f32, (x, y, w, h): (f32, f32, f32, f32), color: u32, flags: u32, alpha: f32) {
        let text = text.into();
        if text.is_empty() || w <= 0.0 || h <= 0.0 {
            return;
        }
        self.items.push(Item { text, face, weight, px: ui.font(dip), rect: ui.tr(x, y, w, h), color, alpha: alpha.clamp(0.0, 1.0), flags });
    }

    /// Draws every text in one pass; returns false when DirectWrite was unavailable.
    pub fn draw(&self, dc: HDC, bounds: RECT) -> bool {
        if self.items.is_empty() {
            return true;
        }
        let _pm = dwrite::premultiplied_scope(true);
        let runs: Vec<Run> = self
            .items
            .iter()
            .map(|i| Run { text: &i.text, face: i.face, weight: i.weight, px: i.px, flags: i.flags, rect: i.rect, clip: bounds, color: i.color, alpha: i.alpha })
            .collect();
        unsafe { dwrite::draw_runs(dc, bounds, &runs) }
    }
}

/// Tabular figures flag for numeric readouts.
pub const TAB: u32 = TNUM;
