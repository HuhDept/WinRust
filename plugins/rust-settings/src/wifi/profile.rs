//! WLAN XML profile generation (PSK/WEP/open and 802.1X PEAP-MSCHAPv2) and profile installation.

use super::{Client, Sec, connect, forget, open_all, reason_text, same_iface, wide};
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{Foundation::{ERROR_ACCESS_DENIED, ERROR_INVALID_DATA}, NetworkManagement::WiFi::*},
    core::GUID,
};

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

impl Sec {
    /// (authentication, encryption) as the profile schema names them.
    fn names(self) -> (&'static str, &'static str) {
        let enc = |tkip| if tkip { "TKIP" } else { "AES" };
        match self {
            Sec::Open => ("open", "none"),
            Sec::Owe => ("OWE", "AES"),
            Sec::Wep { shared } => (if shared { "shared" } else { "open" }, "WEP"),
            Sec::Wpa { tkip } => ("WPAPSK", enc(tkip)),
            Sec::Wpa2 { tkip } => ("WPA2PSK", enc(tkip)),
            Sec::Wpa3 => ("WPA3SAE", "AES"),
        }
    }

    /// The profile's keyType for `key`, or why the key cannot be right (checked before Windows sees it).
    pub(super) fn key_type(self, key: &str) -> Result<&'static str, String> {
        let hex = |n: usize| key.len() == n && key.bytes().all(|b| b.is_ascii_hexdigit());
        match self {
            Sec::Open | Sec::Owe => Ok(""),
            Sec::Wep { .. } if [5, 13].contains(&key.len()) && key.is_ascii() || hex(10) || hex(26) => Ok("networkKey"),
            Sec::Wep { .. } => Err(tr!("rust_settings.wep_key_5_or_13_characters_or_10_26_hex").into()),
            Sec::Wpa { .. } | Sec::Wpa2 { .. } if hex(64) => Ok("networkKey"),
            _ if (8..=63).contains(&key.len()) => Ok("passPhrase"),
            _ => Err(tr!("rust_settings.password_8_to_63_characters").into()),
        }
    }
}

/// A WLAN profile (schema v1) for one network. The SSID goes in as hex too, so any bytes are matched exactly;
/// every text is escaped, a password with `<` or `&` cannot change the document.
pub(super) fn profile_xml(name: &str, raw: &[u8], sec: Sec, key: &str, key_type: &str, hidden: bool) -> String {
    let hex: String = raw.iter().map(|b| format!("{b:02X}")).collect();
    let (auth, enc) = sec.names();
    let name = xml_escape(name);
    let hidden = if hidden { "<nonBroadcast>true</nonBroadcast>" } else { "" };
    let shared = if sec.needs_key() {
        let idx = if matches!(sec, Sec::Wep { .. }) { "<keyIndex>0</keyIndex>" } else { "" };
        format!("<sharedKey><keyType>{key_type}</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>{idx}", xml_escape(key))
    } else {
        String::new()
    };
    format!(
        r#"<?xml version="1.0"?><WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1"><name>{name}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{name}</name></SSID>{hidden}</SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security><authEncryption><authentication>{auth}</authentication><encryption>{enc}</encryption><useOneX>false</useOneX></authEncryption>{shared}</security></MSM></WLANProfile>"#
    )
}

/// Saves a profile for a network that has none and starts connecting. Ok: the profile's name (delete it if the connection
/// fails, so a wrong password is not kept). Err: a text for the user.
pub fn add_and_connect(ssid: &str, raw: &[u8], sec: Sec, key: &str, hidden: bool, iface: Option<&GUID>) -> Result<String, String> {
    let kt = sec.key_type(key)?;
    let Some((c, guid)) = pick(iface) else { return Err(tr!("rust_settings.no_wi_fi_adapter").into()) };
    let mut xml = wide(&profile_xml(ssid, raw, sec, key, kt, hidden));
    let mut reason = 0u32;
    let rc = unsafe { WlanSetProfile(c.0, &guid, 0, xml.as_ptr(), null(), 1, null(), &mut reason) };
    xml.iter_mut().for_each(|w| *w = 0); // the password is in there: not left in freed memory
    if rc != 0 {
        return Err(if rc == ERROR_ACCESS_DENIED { tr!("rust_settings.windows_refused_to_save_networks_policy").into() } else { trf!("rust_settings.profile_rejected", reason_text(reason)) });
    }
    if !connect(ssid, &guid) {
        forget(ssid);
        return Err(tr!("rust_settings.could_not_start_connecting").into());
    }
    Ok(ssid.to_string())
}

/// The adapter that has a saved profile of this name, if there is one.
pub fn saved(profile: &str, iface: Option<&GUID>) -> Option<GUID> {
    let (c, guid) = pick(iface)?;
    let mut xml = null_mut();
    if unsafe { WlanGetProfile(c.0, &guid, wide(profile).as_ptr(), null(), &mut xml, null_mut(), null_mut()) } != 0 {
        return None;
    }
    unsafe { WlanFreeMemory(xml as _) };
    Some(guid)
}

fn read_profile_xml(h: &Client, g: &GUID, name: &str) -> Result<String, u32> {
    let mut xml = null_mut();
    let rc = unsafe { WlanGetProfile(h.0, g, wide(name).as_ptr(), null(), &mut xml, null_mut(), null_mut()) };
    if rc != 0 || xml.is_null() {
        if !xml.is_null() {
            unsafe { WlanFreeMemory(xml as _) };
        }
        return Err(if rc == 0 { ERROR_INVALID_DATA } else { rc });
    }
    let mut len = 0usize;
    while unsafe { *xml.add(len) } != 0 {
        len += 1;
    }
    let profile = String::from_utf16_lossy(unsafe { core::slice::from_raw_parts(xml, len) });
    unsafe { WlanFreeMemory(xml as _) };
    Ok(profile)
}

fn auto_connect_in_xml(xml: &str) -> Option<bool> {
    match winrust_common::wifi::xml_tag(xml, "connectionMode").trim() {
        "auto" => Some(true),
        "manual" => Some(false),
        _ => None,
    }
}

fn with_auto_connect(xml: &str, enabled: bool) -> Option<String> {
    const OPEN: &str = "<connectionMode>";
    const CLOSE: &str = "</connectionMode>";
    if xml.match_indices(OPEN).count() != 1 || xml.match_indices(CLOSE).count() != 1 {
        return None;
    }
    let start = xml.find(OPEN)? + OPEN.len();
    let end = start + xml[start..].find(CLOSE)?;
    if auto_connect_in_xml(xml).is_none() {
        return None;
    }
    Some(format!("{}{}{}", &xml[..start], if enabled { "auto" } else { "manual" }, &xml[end..]))
}

pub(super) unsafe fn auto_connect(h: &Client, g: &GUID, profile: &str) -> Option<bool> {
    let xml = read_profile_xml(h, g, profile).ok()?;
    auto_connect_in_xml(&xml)
}

pub(super) unsafe fn set_auto_connect(h: &Client, g: &GUID, profile: &str, enabled: bool) -> Result<(), String> {
    let xml = read_profile_xml(h, g, profile).map_err(|code| trf!("rust_settings.code", code))?;
    let updated = with_auto_connect(&xml, enabled)
        .ok_or_else(|| trf!("rust_settings.code", ERROR_INVALID_DATA))?;
    let updated = wide(&updated);
    let mut reason = 0u32;
    let rc = unsafe { WlanSetProfile(h.0, g, 0, updated.as_ptr(), null(), 1, null(), &mut reason) };
    if rc == 0 { Ok(()) } else { Err(super::reason_text(reason)) }
}

/// The handle and the adapter to use: `iface` when it is still there, else the first one.
fn pick(iface: Option<&GUID>) -> Option<(Client, GUID)> {
    let (c, guids) = open_all()?;
    let g = iface.and_then(|w| guids.iter().find(|g| same_iface(g, w))).or(guids.first()).copied()?;
    Some((c, g))
}

/// The profile of an 802.1X network: WPA/WPA2-Enterprise with PEAP and MSCHAPv2 inside; the credentials come separately (user data).
/// The server certificate is checked against the system's trusted roots without a prompt (a prompt cannot show in this window).
pub(super) fn eap_profile_xml(name: &str, raw: &[u8], auth: &str, hidden: bool) -> String {
    let hex: String = raw.iter().map(|b| format!("{b:02X}")).collect();
    let name = xml_escape(name);
    let enc = if auth == "WPA" { "TKIP" } else { "AES" };
    let hidden = if hidden { "<nonBroadcast>true</nonBroadcast>" } else { "" };
    format!(
        r#"<?xml version="1.0"?><WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1"><name>{name}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{name}</name></SSID>{hidden}</SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security><authEncryption><authentication>{auth}</authentication><encryption>{enc}</encryption><useOneX>true</useOneX></authEncryption><OneX xmlns="http://www.microsoft.com/networking/OneX/v1"><authMode>user</authMode><EAPConfig><EapHostConfig xmlns="http://www.microsoft.com/provisioning/EapHostConfig" xmlns:eapCommon="http://www.microsoft.com/provisioning/EapCommon" xmlns:baseEap="http://www.microsoft.com/provisioning/BaseEapConnectionPropertiesV1"><EapMethod><eapCommon:Type>25</eapCommon:Type><eapCommon:AuthorId>0</eapCommon:AuthorId></EapMethod><Config xmlns:baseEap="http://www.microsoft.com/provisioning/BaseEapConnectionPropertiesV1" xmlns:msPeap="http://www.microsoft.com/provisioning/MsPeapConnectionPropertiesV1" xmlns:msChapV2="http://www.microsoft.com/provisioning/MsChapV2ConnectionPropertiesV1"><baseEap:Eap><baseEap:Type>25</baseEap:Type><msPeap:EapType><msPeap:ServerValidation><msPeap:DisableUserPromptForServerValidation>true</msPeap:DisableUserPromptForServerValidation><msPeap:ServerNames></msPeap:ServerNames></msPeap:ServerValidation><msPeap:FastReconnect>true</msPeap:FastReconnect><msPeap:InnerEapOptional>false</msPeap:InnerEapOptional><baseEap:Eap><baseEap:Type>26</baseEap:Type><msChapV2:EapType><msChapV2:UseWinLogonCredentials>false</msChapV2:UseWinLogonCredentials></msChapV2:EapType></baseEap:Eap><msPeap:EnableQuarantineChecks>false</msPeap:EnableQuarantineChecks><msPeap:RequireCryptoBinding>false</msPeap:RequireCryptoBinding><msPeap:PeapExtensions/></msPeap:EapType></baseEap:Eap></Config></EapHostConfig></EAPConfig></OneX></security></MSM></WLANProfile>"#
    )
}

/// The per-user credentials of a PEAP-MSCHAPv2 profile (`domain\user` is split; every text is escaped).
pub(super) fn eap_user_xml(user: &str, pass: &str) -> String {
    let (domain, user) = user.split_once('\\').unwrap_or(("", user));
    let (d, u, p) = (xml_escape(domain), xml_escape(user), xml_escape(pass));
    format!(
        r#"<?xml version="1.0"?><EapHostUserCredentials xmlns="http://www.microsoft.com/provisioning/EapHostUserCredentials" xmlns:eapCommon="http://www.microsoft.com/provisioning/EapCommon" xmlns:baseEap="http://www.microsoft.com/provisioning/BaseEapMethodUserCredentials"><EapMethod><eapCommon:Type>25</eapCommon:Type><eapCommon:AuthorId>0</eapCommon:AuthorId></EapMethod><Credentials xmlns:eapUser="http://www.microsoft.com/provisioning/EapUserPropertiesV1" xmlns:baseEap="http://www.microsoft.com/provisioning/BaseEapUserPropertiesV1" xmlns:MsPeap="http://www.microsoft.com/provisioning/MsPeapUserPropertiesV1" xmlns:MsChapV2="http://www.microsoft.com/provisioning/MsChapV2UserPropertiesV1"><baseEap:Eap><baseEap:Type>25</baseEap:Type><MsPeap:EapType><baseEap:Eap><baseEap:Type>26</baseEap:Type><MsChapV2:EapType><MsChapV2:Username>{u}</MsChapV2:Username><MsChapV2:Password>{p}</MsChapV2:Password><MsChapV2:LogonDomain>{d}</MsChapV2:LogonDomain></MsChapV2:EapType></baseEap:Eap></MsPeap:EapType></baseEap:Eap></Credentials></EapHostUserCredentials>"#
    )
}

/// Saves an 802.1X profile with the user's credentials and starts connecting. Ok: the profile's name (deleted again if the
/// connection fails, so wrong credentials are not kept).
pub fn add_eap_and_connect(ssid: &str, raw: &[u8], auth: &str, user: &str, pass: &str, hidden: bool, iface: Option<&GUID>) -> Result<String, String> {
    let Some((c, guid)) = pick(iface) else { return Err(tr!("rust_settings.no_wi_fi_adapter").into()) };
    let xml = wide(&eap_profile_xml(ssid, raw, auth, hidden));
    let mut reason = 0u32;
    let rc = unsafe { WlanSetProfile(c.0, &guid, 0, xml.as_ptr(), null(), 1, null(), &mut reason) };
    if rc != 0 {
        return Err(if rc == ERROR_ACCESS_DENIED { tr!("rust_settings.windows_refused_to_save_networks_policy").into() } else { trf!("rust_settings.profile_rejected", reason_text(reason)) });
    }
    let mut creds = wide(&eap_user_xml(user, pass));
    let rc = unsafe { WlanSetProfileEapXmlUserData(c.0, &guid, wide(ssid).as_ptr(), 0, creds.as_ptr(), null()) };
    creds.fill(0); // the password is in there: not left in freed memory
    if rc != 0 {
        forget(ssid);
        return Err(trf!("rust_settings.could_not_save_the_credentials", reason_text(rc)));
    }
    if !connect(ssid, &guid) {
        forget(ssid);
        return Err(tr!("rust_settings.could_not_start_connecting").into());
    }
    Ok(ssid.to_string())
}

#[cfg(test)]
mod tests {
    use super::{auto_connect_in_xml, with_auto_connect};

    #[test]
    fn connection_mode_can_be_read_and_toggled_without_changing_other_profile_data() {
        let xml = "<WLANProfile><name>home</name><connectionMode>manual</connectionMode><MSM><security>kept</security></MSM></WLANProfile>";
        assert_eq!(auto_connect_in_xml(xml), Some(false));
        let enabled = with_auto_connect(xml, true).unwrap();
        assert_eq!(auto_connect_in_xml(&enabled), Some(true));
        assert!(enabled.contains("<name>home</name><connectionMode>auto</connectionMode><MSM><security>kept</security></MSM>"));
        let disabled = with_auto_connect(&enabled, false).unwrap();
        assert_eq!(auto_connect_in_xml(&disabled), Some(false));
    }

    #[test]
    fn unknown_or_ambiguous_connection_modes_are_not_treated_as_manual() {
        assert_eq!(auto_connect_in_xml("<connectionMode>auto</connectionMode>"), Some(true));
        assert_eq!(auto_connect_in_xml("<connectionMode>on-demand</connectionMode>"), None);
        assert_eq!(with_auto_connect("<connectionMode>on-demand</connectionMode>", true), None);
        assert_eq!(with_auto_connect("<connectionMode>manual</connectionMode><connectionMode>auto</connectionMode>", false), None);
    }
}
