//! What a window shows, as a flat list of shapes and texts in window pixels, plus the areas a click acts on.
//! Builders (`bar`, `flyout`) are pure and tested; the renderer only draws the list. Colors are palette tokens
//! (`Paint`), never literal values.

use crate::layout::Bounds;

/// A palette color, resolved by `Palette::paint`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Surface,
    /// The flyouts' background (`flyout_bg`).
    Panel,
    Hover,
    Active,
    Border,
    Accent,
    Danger,
    Success,
    Primary,
    Muted,
    /// Text on an `Accent` fill: the surface color, opaque.
    OnAccent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Bold,
}

/// The UI font of `palette.toml`, or the Windows icon font (Segoe Fluent Icons / Segoe MDL2 Assets).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
    Ui,
    Icons,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A rounded rectangle filled with `paint` at `alpha` (0..=1) of its own opacity.
    Fill { bounds: Bounds, radius: f32, paint: Paint, alpha: f32 },
    /// A rounded outline whose stroke is centred on `bounds` (builders inset it by half the width).
    Stroke { bounds: Bounds, radius: f32, paint: Paint, width: f32 },
    Circle { cx: f32, cy: f32, r: f32, paint: Paint },
    /// One line, vertically centred in `bounds`, aligned horizontally by `align`.
    Text { bounds: Bounds, text: String, font: Font, size_px: f32, weight: Weight, align: Align, paint: Paint },
    /// A picture the renderer holds under the key `image` (an app icon), scaled into `bounds`. Nothing when it has none.
    Image { bounds: Bounds, image: u64 },
}

/// What a click on part of a window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    PrevMonth,
    NextMonth,
    ThisMonth,
    /// Start the launcher's row n.
    Launch(usize),
    /// The launcher's footer: the list or the "all apps" grid.
    ToggleGrid,
    /// The tray overflow's icon n.
    TrayIcon(usize),
    /// Quick settings: a radio tile, the mute button, a slider (dragged), a Wi-Fi network, the way to Settings.
    Tile(crate::quick::Tile),
    Mute,
    VolumeSlider,
    BrightnessSlider,
    Network(usize),
    /// The connection line: Windows' network status page.
    NetworkStatus,
    AllSettings,
    /// Notifications: open one (its full text), dismiss one, clear all, the privacy page that allows reading them.
    Note(usize),
    DismissNote(usize),
    ClearNotes,
    NotesAccess,
    /// A power button of the system flyout.
    Power(crate::flyout::Power),
    /// Clipboard history: paste clip n, tick it for a multi-paste, pin or remove it, clear all, paste the ticked ones.
    Clip(usize),
    TickClip(usize),
    PinClip(usize),
    RemoveClip(usize),
    ClearClips,
    PasteClips,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub width: f32,
    pub height: f32,
    pub items: Vec<Item>,
    pub hits: Vec<(Bounds, Action)>,
}

impl Scene {
    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        self.hits.iter().find(|(b, _)| b.contains_rounded(0.0, x, y)).map(|(_, a)| *a)
    }

    /// The texts, in order (for tests).
    #[cfg(test)]
    pub fn texts(&self) -> Vec<&str> {
        self.items
            .iter()
            .filter_map(|i| match i {
                Item::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }
}

/// `Stroke` bounds for a 1px-crisp outline of `b`: half the width inside, so it lands on pixel centres.
pub fn inset_stroke(b: Bounds, radius: f32, width: f32) -> (Bounds, f32) {
    let h = width / 2.0;
    (Bounds { x: b.x + h, y: b.y + h, w: (b.w - width).max(0.0), h: (b.h - width).max(0.0) }, (radius - h).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroke_lands_on_pixel_centres() {
        let (b, r) = inset_stroke(Bounds { x: 10.0, y: 8.0, w: 100.0, h: 40.0 }, 12.0, 1.0);
        assert_eq!(b, Bounds { x: 10.5, y: 8.5, w: 99.0, h: 39.0 });
        assert_eq!(r, 11.5);
    }

    #[test]
    fn hits_find_their_action() {
        let s = Scene {
            hits: vec![(Bounds { x: 0.0, y: 0.0, w: 10.0, h: 10.0 }, Action::PrevMonth)],
            ..Default::default()
        };
        assert_eq!(s.hit(5.0, 5.0), Some(Action::PrevMonth));
        assert_eq!(s.hit(15.0, 5.0), None);
    }
}
