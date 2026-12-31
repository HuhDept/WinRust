//! Pure tooltip formatting, localization labels, and monitor-clamped placement helpers.
use super::pe_info::{PeField, PeVersionInfo};
use windows_sys::Win32::Foundation::RECT;
use winrust_common::tr;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TipContent {
    pub(crate) title: String,
    pub(crate) details: String,
}

#[derive(Clone)]
pub(super) struct BaseTip {
    pub(super) title: String,
    pub(super) kind: String,
    pub(super) size: Option<String>,
    pub(super) modified: String,
    pub(super) location: Option<String>,
}

pub(super) fn type_label() -> &'static str { tr!("rust_explorer.type_4") }
pub(super) fn size_label() -> &'static str { tr!("rust_explorer.size_3") }
pub(super) fn modified_label() -> &'static str { tr!("rust_explorer.date_modified_3") }
pub(super) fn location_label() -> &'static str { tr!("rust_explorer.location") }

pub(super) fn pe_label(field: PeField) -> &'static str {
    match field {
        PeField::Description => tr!("rust_explorer.file_description"),
        PeField::Company => tr!("rust_explorer.company"),
        PeField::Product => tr!("rust_explorer.product_name"),
        PeField::Version => tr!("rust_explorer.file_version"),
    }
}

pub(crate) fn format_item_tip(
    title: &str,
    kind: &str,
    size: Option<String>,
    modified: &str,
    location: Option<&str>,
    pe: Option<&PeVersionInfo>,
) -> Option<TipContent> {
    if title.is_empty() { return None; }
    let mut lines = Vec::with_capacity(8);
    if let Some(pe) = pe {
        for (field, val) in pe.display_fields() {
            lines.push(format!("{}: {val}", pe_label(field)));
        }
    }
    if !kind.is_empty() { lines.push(format!("{}: {kind}", type_label())); }
    if let Some(s) = size.filter(|s| !s.is_empty()) { lines.push(format!("{}: {s}", size_label())); }
    if !modified.is_empty() { lines.push(format!("{}: {modified}", modified_label())); }
    if let Some(loc) = location.filter(|l| !l.is_empty()) { lines.push(format!("{}: {loc}", location_label())); }
    Some(TipContent { title: title.to_string(), details: lines.join("\n") })
}

pub(super) fn format_base(base: &BaseTip, pe: Option<&PeVersionInfo>) -> Option<TipContent> {
    format_item_tip(&base.title, &base.kind, base.size.clone(), &base.modified, base.location.as_deref(), pe)
}

/// Top-left of a `w x h` tooltip near pointer `(x, y)` inside monitor work area `a`,
/// placed below-right by default so it does not cover the hovered filename line.
pub(crate) fn place_tip((x, y): (i32, i32), (w, h): (i32, i32), a: RECT, (gx, gy): (i32, i32)) -> (i32, i32) {
    let px = if x + gx + w <= a.right { x + gx } else { (x - gx - w).max(a.left) };
    let py = if y + gy + h <= a.bottom { y + gy } else { (y - gy - h).max(a.top) };
    (px.clamp(a.left, (a.right - w).max(a.left)), py.clamp(a.top, (a.bottom - h).max(a.top)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_item_tip_keeps_full_untruncated_name_and_skips_empty_fields() {
        let long = "2020_06_14_02_05_IMG_0270_very_long_unbroken_filename.JPG";
        let tip = format_item_tip(long, "JPG File", Some("2.34 MB".into()), "2020-06-14 02:05", None, None).unwrap();
        assert_eq!(tip.title, long);
        assert!(tip.details.contains("JPG File"));
        assert!(tip.details.contains("2.34 MB"));
        assert!(tip.details.contains("2020-06-14 02:05"));
        assert_eq!(tip.details.lines().count(), 3);

        let folder = format_item_tip("ArtoriaRelease", "File folder", None, "", Some(r"D:\BackUp"), None).unwrap();
        assert_eq!(folder.title, "ArtoriaRelease");
        assert_eq!(folder.details.lines().count(), 2);
        assert!(folder.details.contains(r"D:\BackUp"));
        assert_eq!(format_item_tip("", "JPG File", None, "", None, None), None);
    }

    #[test]
    fn format_item_tip_includes_pe_metadata_and_avoids_duplicate_product() {
        let pe = PeVersionInfo {
            description: "Windows Notepad".into(),
            company: "Microsoft Corporation".into(),
            product: "Microsoft Corporation".into(),
            file_version: "10.0.26100.1".into(),
        };
        let tip = format_item_tip("notepad.exe", "Application", Some("348 KB".into()), "2026-01-01 00:00", None, Some(&pe)).unwrap();
        let lines: Vec<&str> = tip.details.lines().collect();
        assert_eq!(lines.len(), 6, "3 PE lines + Type + Size + Date modified: {lines:?}");
        assert_eq!(lines[0], format!("{}: Windows Notepad", pe_label(PeField::Description)));
        assert_eq!(lines[1], format!("{}: Microsoft Corporation", pe_label(PeField::Company)));
        assert_eq!(lines[2], format!("{}: 10.0.26100.1", pe_label(PeField::Version)));
        assert!(!tip.details.contains(pe_label(PeField::Product)));

        let distinct = PeVersionInfo { product: "Microsoft Windows".into(), ..pe };
        let tip2 = format_item_tip("notepad.exe", "Application", None, "", None, Some(&distinct)).unwrap();
        assert!(tip2.details.contains(&format!("{}: Microsoft Windows", pe_label(PeField::Product))));
        assert_eq!(tip2.details.lines().count(), 5);

        let empty = PeVersionInfo::default();
        let tip3 = format_item_tip("bare.exe", "Application", None, "", None, Some(&empty)).unwrap();
        assert_eq!(tip3.details.lines().count(), 1);
    }

    #[test]
    fn place_tip_keeps_popup_inside_monitor_work_area() {
        let a = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        assert_eq!(place_tip((200, 300), (300, 90), a, (14, 22)), (214, 322));
        assert_eq!(place_tip((1850, 1000), (300, 90), a, (14, 22)), (1536, 888));
        assert_eq!(place_tip((5, 5), (2200, 1200), a, (14, 22)), (0, 0));
    }
}
