//! Which of a Store app's logo files to draw. The shell's picture of an Apps folder entry is the "plated" tile: the
//! logo small on a square of the app's color. Start draws the unplated logo instead, a file next to the one the
//! manifest names (`Assets\CalculatorAppList.png`), told apart by qualifiers in its name:
//! `CalculatorAppList.targetsize-48_altform-unplated.png`, `CalculatorAppList.scale-200.png`, ... Pure, tested.

/// How good a file is for a logo drawn at `px`; None when it is not a variant of `logo` or is a high-contrast one.
/// Unplated sizes beat plain sizes beat scales; within a kind, the smallest at least `px` wins, then the largest.
fn rank(logo: &str, file: &str, px: u32) -> Option<(u8, u32)> {
    let (stem, ext) = logo.rsplit_once('.').unwrap_or((logo, ""));
    let f = file.to_ascii_lowercase();
    let (stem, ext) = (stem.to_ascii_lowercase(), ext.to_ascii_lowercase());
    let middle = f.strip_prefix(&stem)?.strip_suffix(&ext)?.strip_suffix('.')?;
    if middle.is_empty() {
        return Some((1, 0)); // the file the manifest names: the last choice
    }
    let middle = middle.strip_prefix('.')?;
    let (mut target, mut scale, mut unplated, mut light) = (None, None, false, false);
    for q in middle.split('_') {
        if let Some(n) = q.strip_prefix("targetsize-") {
            target = n.parse::<u32>().ok();
        } else if let Some(n) = q.strip_prefix("scale-") {
            scale = n.parse::<u32>().ok();
        } else if q == "altform-unplated" {
            unplated = true;
        } else if q == "altform-lightunplated" {
            light = true;
        } else if q.starts_with("contrast-") || q.starts_with("theme-") || q.starts_with("altform-") {
            return None;
        }
    }
    // The size the file is drawn for: a target size, or the 44 px logo times its scale.
    let (kind, size) = match (target, scale) {
        (Some(t), _) if unplated => (5, t),
        (Some(t), _) if light => (4, t),
        (Some(t), _) => (3, t),
        (None, Some(s)) => (2, 44 * s / 100),
        _ => return None,
    };
    // Big enough beats too small; among big enough, smaller is closer; among too small, bigger is closer.
    let fit = if size >= px { u32::MAX / 2 - size } else { size };
    Some((kind, fit))
}

/// The best of `files` (names in the logo's folder) for `logo` (the manifest's file name) drawn at `px` pixels.
pub fn pick(logo: &str, files: &[String], px: u32) -> Option<String> {
    files.iter().filter_map(|f| rank(logo, f, px).map(|r| (r, f))).max_by_key(|(r, _)| *r).map(|(_, f)| f.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn unplated_target_sizes_win() {
        let files = names(&[
            "CalculatorAppList.png",
            "CalculatorAppList.scale-200.png",
            "CalculatorAppList.targetsize-32.png",
            "CalculatorAppList.targetsize-32_altform-unplated.png",
            "CalculatorAppList.targetsize-64_altform-unplated.png",
            "CalculatorAppList.targetsize-256_altform-unplated.png",
            "CalculatorAppList.targetsize-64_altform-lightunplated.png",
            "CalculatorAppList.targetsize-64_contrast-black.png",
            "CalculatorStoreLogo.png",
        ]);
        assert_eq!(pick("CalculatorAppList.png", &files, 64).unwrap(), "CalculatorAppList.targetsize-64_altform-unplated.png");
        assert_eq!(pick("CalculatorAppList.png", &files, 48).unwrap(), "CalculatorAppList.targetsize-64_altform-unplated.png");
        assert_eq!(pick("CalculatorAppList.png", &files, 512).unwrap(), "CalculatorAppList.targetsize-256_altform-unplated.png");
    }

    #[test]
    fn falls_back_to_sizes_then_scales_then_the_named_file() {
        let files = names(&["Logo.scale-100.png", "Logo.scale-400.png", "Logo.png"]);
        assert_eq!(pick("Logo.png", &files, 64).unwrap(), "Logo.scale-400.png"); // 176 px
        assert_eq!(pick("Logo.png", &names(&["Logo.png", "Other.png"]), 64).unwrap(), "Logo.png");
        assert_eq!(pick("Logo.png", &names(&["Logo.targetsize-48.png", "Logo.scale-200.png"]), 64).unwrap(), "Logo.targetsize-48.png");
        assert_eq!(pick("Logo.png", &names(&["Other.png", "Logo.targetsize-48_contrast-white.png"]), 64), None);
    }

    #[test]
    fn names_are_compared_without_case() {
        assert_eq!(pick("logo.PNG", &names(&["LOGO.targetsize-64_altform-unplated.png"]), 64).unwrap(), "LOGO.targetsize-64_altform-unplated.png");
    }
}
