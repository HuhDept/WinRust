//! Custom keyboard-hook input classification for WinRust.
//!
//! The bar synthesizes keys itself (the released-Win mask, virtual-desktop taps, app actions). Upstream ignored every
//! `LLKHF_INJECTED` event to avoid reacting to its own output, but that also ignored real input arriving from remote
//! desktop clients, macro keyboards and accessibility tools. Tag our own synthetic events and ignore only those.

use super::*;

/// `dwExtraInfo` marker for every key this bar synthesizes itself.
pub(crate) const SYNTH_TAG: usize = 0x5752_5543;

/// True for events that are not the user's input: this bar's own tagged SendInput events and Unicode packet events.
/// An untagged injected key (remote desktop, macro keyboard, accessibility tool) is deliberately accepted.
pub(super) fn own_synthetic(vk: u32, extra: usize) -> bool {
    extra == PROBE_TAG || extra == SYNTH_TAG || vk == 0 || vk == VK_PACKET as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_LWIN, VK_RWIN};

    #[test]
    fn ignores_only_its_own_synthetic_keys_not_external_injected_input() {
        // own worker/probe and Unicode text injection
        assert!(own_synthetic(0xE8, SYNTH_TAG));
        assert!(own_synthetic(0xE8, PROBE_TAG));
        assert!(own_synthetic(VK_LWIN as u32, SYNTH_TAG));
        assert!(own_synthetic(0, 0));
        assert!(own_synthetic(VK_PACKET as u32, 0));
        // a remote-desktop / macro-keyboard / automation key carries no tag of ours, even with LLKHF_INJECTED set
        assert!(!own_synthetic(VK_LWIN as u32, 0));
        assert!(!own_synthetic(b'I' as u32, 0));
        assert!(!own_synthetic(VK_LWIN as u32, 0x1234_5678));
        assert!(!own_synthetic(VK_RWIN as u32, 0));
    }
}
