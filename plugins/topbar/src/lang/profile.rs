//! Several Chinese text services can share a single HKL. Keep the TSF identity
//! separate from both the layout and the IME's native/alphanumeric mode.
use super::*;
use windows::Win32::UI::TextServices::*;
use windows_core::GUID;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Profile {
    lang: u16,
    class: GUID,
    id: GUID,
}

thread_local! {
    // The bar's STA pumps the activation notifications.
    static MANAGER: Option<ITfInputProcessorProfileMgr> = unsafe {
        CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER).ok()
    };
}

impl Profile {
    fn from_tip(p: &TF_INPUTPROCESSORPROFILE, lang: u16) -> Option<Self> {
        (p.langid == lang && p.dwProfileType == TF_PROFILETYPE_INPUTPROCESSOR && p.catid == GUID_TFCAT_TIP_KEYBOARD)
            .then_some(Self { lang, class: p.clsid, id: p.guidProfile })
    }

    pub(super) unsafe fn activate(self) {
        MANAGER.with(|mgr| {
            if let Some(mgr) = mgr {
                let _ = mgr.ActivateProfile(TF_PROFILETYPE_INPUTPROCESSOR, self.lang, &self.class, &self.id,
                    Default::default(), TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE);
            }
        });
    }
}

pub(super) unsafe fn active(layout: HKL) -> Option<Profile> {
    if layout as usize & 0x3ff != LANG_CHINESE as usize { return None }
    MANAGER.with(|mgr| {
        let mut p = TF_INPUTPROCESSORPROFILE::default();
        mgr.as_ref()?.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut p).ok()?;
        Profile::from_tip(&p, layout as u16)
    })
}

pub(super) unsafe fn enabled(lang: u16) -> Vec<Profile> {
    let mut tips = Vec::new();
    MANAGER.with(|mgr| {
        let Some(list) = mgr.as_ref().and_then(|m| m.EnumProfiles(lang).ok()) else { return };
        let mut row = [TF_INPUTPROCESSORPROFILE::default()];
        let mut fetched = 0;
        while list.Next(&mut row, &mut fetched).is_ok() && fetched == 1 {
            if row[0].dwFlags & TF_IPP_FLAG_ENABLED != 0 && let Some(tip) = Profile::from_tip(&row[0], lang) {
                tips.push(tip);
            }
        }
    });
    tips
}

#[test]
fn keyboard_profiles_are_distinct_even_with_the_same_language_and_class() {
    let mut p = TF_INPUTPROCESSORPROFILE {
        langid: 0x404, dwProfileType: TF_PROFILETYPE_INPUTPROCESSOR,
        catid: GUID_TFCAT_TIP_KEYBOARD, guidProfile: GUID::from_u128(1), ..Default::default()
    };
    let first = Profile::from_tip(&p, 0x404).unwrap();
    p.guidProfile = GUID::from_u128(2);
    assert_ne!(Profile::from_tip(&p, 0x404).unwrap(), first);
    assert_eq!(Profile::from_tip(&p, 0x804), None);
    p.catid = GUID_TFCAT_TIP_SPEECH;
    assert_eq!(Profile::from_tip(&p, 0x404), None);
}
