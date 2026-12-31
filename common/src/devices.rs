//! Whether the PC has a graphics card or an NPU: the settings pages offer their monitors only then.
use std::sync::OnceLock;

#[link(name = "cfgmgr32")]
unsafe extern "system" {
    fn CM_Get_Device_ID_List_SizeW(len: *mut u32, filter: *const u16, flags: u32) -> u32;
    fn CM_Get_Device_ID_ListW(filter: *const u16, buffer: *mut u16, len: u32, flags: u32) -> u32;
}

/// CM_GETIDLIST_FILTER_CLASS | CM_GETIDLIST_FILTER_PRESENT
const PRESENT_OF_CLASS: u32 = 0x200 | 0x100;

/// The instance ids of the present devices of a setup class; empty when there are none or Windows does not answer.
fn present(class: &str) -> Vec<String> {
    let filter: Vec<u16> = class.encode_utf16().chain([0]).collect();
    let mut len = 0;
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut len, filter.as_ptr(), PRESENT_OF_CLASS) != 0 {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_ID_ListW(filter.as_ptr(), buf.as_mut_ptr(), len, PRESENT_OF_CLASS) != 0 {
            return Vec::new();
        }
        buf.split(|&c| c == 0).filter(|id| !id.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// A display adapter on a bus: the root-enumerated ones are virtual displays of remote-desktop and capture tools.
fn is_card(id: &str) -> bool { !id.to_ascii_uppercase().starts_with(r"ROOT\") }

pub fn has_gpu() -> bool {
    static GPU: OnceLock<bool> = OnceLock::new();
    *GPU.get_or_init(|| present("{4d36e968-e325-11ce-bfc1-08002be10318}").iter().any(|id| is_card(id)))
}

pub fn has_npu() -> bool {
    static NPU: OnceLock<bool> = OnceLock::new();
    *NPU.get_or_init(|| !present("{f01a9d53-3ff6-48d2-9f97-c8a7004be10c}").is_empty()) // ComputeAccelerator
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_virtual_display_is_not_a_graphics_card() {
        assert!(is_card(r"ACPI\QCOM0C36\0") && is_card(r"PCI\VEN_10DE&DEV_2684\4&1"));
        assert!(!is_card(r"ROOT\DISPLAY\0000") && !is_card(r"root\display\0001"));
    }

    #[test]
    fn asking_for_the_devices_does_no_harm() {
        eprintln!("GPU {}, NPU {}", has_gpu(), has_npu());
    }
}
