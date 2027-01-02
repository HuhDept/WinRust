//! Map a registered extension to its visible command. Never infer identity from a translated name.
use super::{Group, detail::Facts, known};

const ONEDRIVE: &str = "{CB3D0F55-BC2C-4C1A-85ED-23ED75B5106B}";
const ACROBAT: &str = "{A6595CD1-BF77-430A-A452-18696685F7C7}";
const SYNC: &str = "{2A118EB5-5797-4F5E-8B3D-F4ECBA3C98E4}";

/// A known handler is more specific than a shared install directory or an uninstall icon.
pub(super) fn owner(id: &str) -> Option<&'static str> {
    Some(match id {
        ONEDRIVE => "Microsoft OneDrive",
        ACROBAT | "{D25B2CAB-8A9A-4517-A9B2-CB5F68A5A802}" => "Adobe Acrobat",
        SYNC => "Adobe Creative Cloud",
        "{0440049F-D1DC-4E46-B27B-98393D79486B}" | "{84D68575-E186-46AD-B0CB-BAEB45EE29C0}" => "Microsoft PowerToys",
        _ => return None,
    })
}

fn app(id: &str) -> Option<(&'static str, &'static str)> {
    Some(match id {
        ONEDRIVE => ("OneDrive", tr!("rust_settings.share_keep_offline_or_free_up")),
        ACROBAT => ("Adobe Acrobat", tr!("rust_settings.convert_combine_and_edit_pdfs")),
        SYNC => ("Adobe Creative Cloud", tr!("rust_settings.sync_and_share_files")),
        "{B41DB860-64E4-11D2-9906-E49FADC173CA}" => ("WinRAR (64-bit)", ""),
        "{B41DB860-8EE4-11D2-9906-E49FADC173CA}" => ("WinRAR (32-bit)", ""),
        "{0440049F-D1DC-4E46-B27B-98393D79486B}" => ("PowerToys · PowerRename", ""),
        "{84D68575-E186-46AD-B0CB-BAEB45EE29C0}" => ("PowerToys · File Locksmith", ""),
        "{3D1975AF-48C6-4F8E-A182-BE0E08FA86A9}" => (tr!("rust_settings.nvidia_control_panel"), ""),
        _ => return None,
    })
}

fn windows(id: &str) -> Option<&'static str> {
    Some(match id {
        "{F3D06E7C-1E45-4A26-847E-F9FCDEE59BE0}" => tr!("rust_settings.copy_as_path"),
        "{E2BF9676-5F8F-435C-97EB-11607A5BEDF7}" => tr!("rust_settings.share"),
        "{F81E9010-6EA4-11CE-A7FF-00AA003CA9F6}" => tr!("rust_settings.give_access_to"),
        "{09A47860-11B0-4DA5-AFA5-26D86198A780}" => tr!("rust_settings.scan_with_microsoft_defender"),
        "{D969A300-E7FF-11D0-A93B-00A0C90F2719}" => tr!("rust_settings.new_ui"),
        "{3DAD6C5D-2167-4CAE-9914-F99E41C12CFA}" => tr!("rust_settings.include_in_library"),
        "{09799AFB-AD67-11D1-ABCD-00C04FC30936}" => tr!("rust_settings.open_with"),
        "{A470F8CF-A1E8-4F65-8335-227475AA5C46}" => tr!("rust_settings.encrypt_or_decrypt"),
        "{7BA4C740-9E81-11CF-99D3-00AA004AE837}" => tr!("rust_settings.send_to"),
        "{E61BF828-5E63-4287-BEF1-60B1A4FDE0E3}" => tr!("rust_settings.work_folders"),
        "{596AB062-B4D2-4215-9F74-E9109B0A8153}" => tr!("rust_settings.restore_previous_versions"),
        "{470C0EBD-5D73-4D58-9CED-E91E22E23282}" => tr!("rust_settings.pin_to_start"),
        "{A2A9545D-A0C2-42B4-9708-A0B2BADD77C8}" => tr!("rust_settings.pin_to_start_legacy"),
        "{90AA3A4E-1CBA-4233-B8BB-535773D48449}" => tr!("rust_settings.pin_to_taskbar"),
        "{D6791A63-E7E2-4FEE-BF52-5DED8E86E9B8}" => tr!("rust_settings.portable_devices"),
        "{FBEB8A05-BEEE-4442-804E-409D6C4515E9}" => tr!("rust_settings.burn_to_disc"),
        _ => return None,
    })
}

pub(super) fn present(f: &Facts) -> (Option<Group>, String, String) {
    if let Some((name, hint)) = app(&f.clsid) { return (None, name.into(), hint.into()); }
    if let Some(name) = windows(&f.clsid) { return (Some(Group::Windows), name.into(), String::new()); }
    let feature = known::describe(&f.clsid);
    let group = if known::windows(&f.clsid) { Some(Group::Windows) }
        else if feature.is_some() || !f.program.is_empty() { None } else { Some(Group::Other) };
    let hint = feature.and_then(|s| s.split_once([':', '：'])).map_or("", |(_, action)| action.trim());
    let hint = if hint.eq_ignore_ascii_case(&f.name) || hint.len() > 84 { "" } else { hint };
    (group, f.name.clone(), hint.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_owner_overrides_an_unrelated_install_directory() {
        assert_eq!(owner(ONEDRIVE), Some("Microsoft OneDrive"));
        let f = Facts { clsid: ONEDRIVE.into(), program: "Photos".into(), ..Facts::default() };
        let (group, title, hint) = present(&f);
        assert_eq!((group, title.as_str()), (None, "OneDrive"));
        assert!(!hint.is_empty() && !hint.contains("Photos") && !hint.contains("OneDrive"));
        let adobe = Facts { clsid: ACROBAT.into(), program: "Adobe Acrobat".into(), ..Facts::default() };
        assert!(!present(&adobe).2.contains("Adobe"));
    }

    #[test]
    fn windows_commands_and_unidentified_handlers_are_separate() {
        let f = Facts { clsid: "{F3D06E7C-1E45-4A26-847E-F9FCDEE59BE0}".into(), name: "CopyAsPathMenu".into(), ..Facts::default() };
        assert_eq!(present(&f).0, Some(Group::Windows));
        assert_ne!(present(&f).1, f.name);
        let unknown = Facts { name: "Custom".into(), ..Facts::default() };
        assert_eq!(present(&unknown), (Some(Group::Other), "Custom".into(), String::new()));
    }
}
