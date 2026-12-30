//! Offline Live Tile content providers (zero network traffic).

use super::grid::TileSize;

/// Content that can render inside a Live Tile. Fully local, no network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveTileContent {
    Static,
    ClockDate { time: String, date: String },
    BatteryNet { pct: u8, charging: bool, online: bool },
    NowPlaying { title: String, artist: String },
    NotifBadge { count: u32, summary: String },
}

impl LiveTileContent {
    /// Secondary summary text rendered depending on tile size.
    /// Small -> numeric badge only; Medium/Wide/Large -> title + subtitle.
    pub fn secondary(&self, size: TileSize) -> String {
        match size {
            TileSize::Small => match self {
                LiveTileContent::NotifBadge { count, .. } if *count > 0 => count.to_string(),
                LiveTileContent::BatteryNet { pct, .. } => format!("{pct}%"),
                LiveTileContent::ClockDate { time, .. } => time.clone(),
                LiveTileContent::NowPlaying { title, .. } => title.clone(),
                _ => String::new(),
            },
            _ => match self {
                LiveTileContent::ClockDate { time, date } => format!("{time}  •  {date}"),
                LiveTileContent::BatteryNet { pct, charging, online } => {
                    let state = if *charging { "charging" } else { "discharging" };
                    let net = if *online { "online" } else { "offline" };
                    format!("Battery {pct}%  •  {state}  •  {net}")
                }
                LiveTileContent::NowPlaying { title, artist } => {
                    format!("{title}  •  {artist}")
                }
                LiveTileContent::NotifBadge { count, summary } => {
                    format!("{count} new  •  {summary}")
                }
                LiveTileContent::Static => String::new(),
            },
        }
    }

    /// Primary title for Medium/Wide/Large tiles.
    pub fn title(&self) -> String {
        match self {
            LiveTileContent::ClockDate { date, .. } => date.clone(),
            LiveTileContent::BatteryNet { .. } => "Battery & network".into(),
            LiveTileContent::NowPlaying { title, .. } => title.clone(),
            LiveTileContent::NotifBadge { summary, .. } => summary.clone(),
            LiveTileContent::Static => String::new(),
        }
    }
}

/// Free helper: summary for `content` at `size` (re-exported from `tiles_engine`).
pub fn secondary_summary(content: &LiveTileContent, size: TileSize) -> String {
    content.secondary(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_shows_numeric_badge_only() {
        let c = LiveTileContent::NotifBadge { count: 5, summary: "mail".into() };
        assert_eq!(c.secondary(TileSize::Small), "5");
        let c = LiveTileContent::BatteryNet { pct: 42, charging: true, online: true };
        assert_eq!(c.secondary(TileSize::Small), "42%");
    }

    #[test]
    fn larger_shows_title_and_subtitle() {
        let c = LiveTileContent::NowPlaying { title: "Song".into(), artist: "Artist".into() };
        let s = c.secondary(TileSize::Medium);
        assert!(s.contains("Song") && s.contains("Artist"));
        let c = LiveTileContent::ClockDate { time: "10:00".into(), date: "Mon".into() };
        let s = c.secondary(TileSize::Large);
        assert!(s.contains("10:00") && s.contains("Mon"));
    }
}
