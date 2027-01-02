//! A mod's one-line `say` as an alert of the bar's Dynamic Island.
use super::*;

/// Extracts the first `NN%` percentage from an alert string, or -1 if none is present.
fn extract_pct(s: &str) -> i32 {
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'%' && i > 0 {
            let mut start = i;
            while start > 0 && bytes[start - 1].is_ascii_digit() {
                start -= 1;
            }
            if start < i {
                if let Ok(v) = s[start..i].parse::<i32>() {
                    return v.clamp(0, 100);
                }
            }
        }
    }
    -1
}

/// Routes single-line mod alerts to topbar's animated Dynamic Island HUD instead of a modal popup.
pub(super) fn try_island_say(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.contains('\n') {
        return false;
    }
    let has_island = unsafe { !FindWindowW(wide("topbar_island").as_ptr(), null()).is_null() };
    if !has_island {
        return false;
    }
    let low = trimmed.to_ascii_lowercase();
    let pct = extract_pct(trimmed);
    let (icon, accent_rgb, level, ms) = if low.contains("charger connected") || low.contains("charging") || low.contains("charge limit") {
        ("charging", 0x34C759, pct, 3200)
    } else if low.contains("critical battery") {
        ("battery_crit", 0xFF453A, pct, 4500)
    } else if low.contains("battery is low") || low.contains("low battery") {
        ("battery_low", 0xFF9F0A, pct, 4000)
    } else if low.contains("charger disconnected") || low.contains("on battery") || low.contains("battery") {
        ("battery", 0x64D2FF, pct, 3200)
    } else if low.contains("cpu") {
        ("cpu", 0xFF9F0A, pct, 3600)
    } else if low.contains("gpu") {
        ("gpu", 0xBF5AF2, pct, 3600)
    } else if low.contains("download") || low.contains("network") {
        ("net", 0x0A84FF, -1, 3200)
    } else {
        ("bell", 0, pct, 3000)
    };
    let seq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_millis() as u64);
    let alert = winrust_common::mods::IslandAlert {
        seq,
        icon: icon.to_string(),
        accent_rgb,
        level,
        ms,
        text: trimmed.to_string(),
    };
    winrust_common::mods::write_island_alert(&alert).is_ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_percentage_of_an_alert() {
        assert_eq!(super::extract_pct("Battery is low: 18%"), 18);
        assert_eq!(super::extract_pct("250% of it"), 100);
        assert_eq!(super::extract_pct("nothing % here"), -1);
    }
}
