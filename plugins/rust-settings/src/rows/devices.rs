//! Row builders for network, display, sound, power, and Bluetooth pages.

use super::pages::{drive_name, topbar_installed};
use super::*;

/// Lit bars (1..=4) for a WLAN signal quality (0..=100).
pub(crate) fn bars(q: u32) -> u32 {
    match q {
        0..=19 => 1,
        20..=44 => 2,
        45..=69 => 3,
        _ => 4,
    }
}

pub(crate) fn wifi_note(n: &wifi::Net) -> String {
    use wifi::Sec::*;
    match (n.connected, &n.profile, n.sec) {
        (true, ..) => tr!("rust_settings.connected_right_click_disconnect_forget").into(),
        (_, Some(_), _) => tr!("rust_settings.saved").into(),
        (_, _, None) if n.eap.is_some() => tr!("rust_settings.enterprise_802_1x_user_name_and_password").into(),
        (_, _, None) => tr!("rust_settings.enterprise_with_certificates_not_support").into(),
        (_, _, Some(Open | Owe)) => tr!("rust_settings.open_network").into(),
        (_, _, Some(s)) => {
            let kind = match s {
                Wep { .. } => "WEP",
                Wpa { .. } => "WPA",
                Wpa3 => "WPA3",
                _ => "WPA2",
            };
            trf!("rust_settings.secured", kind)
        }
    }
}

pub(crate) fn wifi_offline(adapters: &[net::Adapter], networks: &[wifi::Net]) -> bool {
    networks.iter().any(|n| n.connected) && adapters.iter().any(|a| a.wifi && a.up && a.internet == Some(false))
}

fn portal_row() -> Row {
    Row::Item(
        tr!("rust_settings.sign_in_required").into(),
        tr!("rust_settings.open_login_page").into(),
        Cmd::Portal,
    )
}

fn connection_status_label() -> String {
    tr!("rust_settings.connection_status")
    .into()
}

fn adapter_status_row(guid: String, up: bool) -> Row {
    let label = if up {
        connection_status_label()
    } else {
        tr!("rust_settings.adapter_properties")
        .into()
    };
    Row::Item(label, String::new(), Cmd::AdapterStatus(guid, up))
}

fn push_adapter_rows(rows: &mut Vec<Row>, adapters: Vec<net::Adapter>, expanded: Option<&str>) {
    for a in adapters {
        let open = expanded == Some(a.name.as_str());
        let details = if open { a.details() } else { vec![] };
        let guid = a.guid.clone();
        let up = a.up;
        rows.push(Row::Adapter(a, open));
        if open {
            rows.extend(details.into_iter().map(|(l, v)| Row::Info(l, v)));
            if net::status::is_braced_guid(&guid) {
                rows.push(adapter_status_row(guid, up));
            }
        }
    }
}

fn push_wifi_rows(rows: &mut Vec<Row>, networks: Vec<wifi::Net>, has_portal: bool) {
    for n in networks.into_iter().take(12) {
        let connected = n.connected;
        let note = wifi_note(&n);
        rows.push(Row::Wifi(n, note));
        if connected && has_portal {
            rows.push(portal_row());
        }
    }
}

/// The direct action for the active connection: Disconnect for each connected Wi-Fi network, otherwise the native
/// connection status/properties dialog of the first connected Ethernet adapter (it has Disable and Properties).
fn push_connection_rows(rows: &mut Vec<Row>, adapters: &[net::Adapter], networks: &[wifi::Net]) {
    let connected: Vec<&wifi::Net> = networks.iter().filter(|n| n.connected).collect();
    if !connected.is_empty() {
        for n in connected {
            rows.push(Row::Item(
                tr!("rust_settings.disconnect_from_network").into(),
                n.ssid.clone(),
                Cmd::DisconnectWifi(n.clone()),
            ));
        }
    } else if let Some(a) = adapters.iter().find(|a| !a.wifi && a.up && net::status::is_braced_guid(&a.guid)) {
        rows.push(Row::Item(connection_status_label(), a.name.clone(), Cmd::AdapterStatus(a.guid.clone(), a.up)));
    }
}

/// Adapters with their addresses, Wi-Fi on/off, the visible networks, then the system pages for VPN and proxy.
pub(crate) fn network_rows() -> Vec<Row> {
    let Some(data) = netdata::get() else {
        return vec![Row::Header(tr!("rust_settings.loading").into())];
    };
    let portal = if wifi_offline(&data.adapters, &data.networks) { winrust_common::portal::current() } else { None };
    let mut rows = vec![];
    let adapters = data.adapters;
    if !adapters.is_empty() {
        rows.push(Row::Header(tr!("rust_settings.connections").into()));
        push_connection_rows(&mut rows, &adapters, &data.networks);
    }
    let multi_ad = adapters.len() > 1;
    let dns_hint = net::dns::selected_adapter_from(&adapters).map(|ad| net::dns::preset_hint(ad, !multi_ad));
    let expanded = EXPANDED.with_borrow(|e| e.clone());
    push_adapter_rows(&mut rows, adapters, expanded.as_deref());
    if let Some(hint) = dns_hint {
        rows.push(Row::Header(tr!("rust_settings.ip_dns").into()));
        if multi_ad {
            rows.push(Row::Cycle(tr!("rust_settings.adapter").into(), net::dns::adapter_text, Op::DnsAdapter));
        }
        rows.push(Row::Cycle(tr!("rust_settings.ip_assignment_2").into(), net::ip::mode_text, Op::IpMode));
        rows.push(Row::Cycle(tr!("rust_settings.ipv4_address").into(), net::ip::address_text, Op::IpCustom));
        let preset_row = Row::Cycle(tr!("rust_settings.dns_server").into(), net::dns::preset_text, Op::DnsPreset);
        rows.push(Row::Hint(Box::new(preset_row), hint));
        rows.push(Row::Cycle(tr!("rust_settings.dns_addresses").into(), net::dns::addresses_text, Op::DnsCustom));
    }
    let radio = data.radio;
    RADIO.set(radio);
    if let Some((_, hw)) = radio {
        rows.push(Row::Header("Wi-Fi".into()));
        let label = if hw { "Wi-Fi".into() } else { tr!("rust_settings.wi_fi_is_off_by_the_hardware_switch").into() };
        rows.push(Row::Switch(label, radio_on, Op::Radio));
        push_wifi_rows(&mut rows, data.networks, portal.is_some());
        if wifi::DENIED.load(std::sync::atomic::Ordering::Relaxed) {
            rows.push(Row::Info(tr!("rust_settings.windows_hides_the_networks").into(), tr!("rust_settings.turn_on_location_for_desktop_apps").into()));
        }
        if radio.is_some_and(|r| r.0 && r.1) {
            rows.push(Row::Cycle(tr!("rust_settings.other_network").into(), String::new, Op::Hidden));
        }
    }
    rows.push(Row::Header(tr!("rust_settings.mobile_hotspot").into()));
    let hs = hotspot::state();
    // one name in both states: the searches find the switch by it
    let share = Row::Switch(tr!("rust_settings.share_the_internet_over_wi_fi").into(), hot_on, Op::Hot);
    rows.push(if hs.on.is_some() { share } else { hinted(share, tr!("rust_settings.no_internet_connection_to_share")) });
    if hs.on.is_some() {
        rows.push(Row::Cycle(tr!("rust_settings.network_name").into(), hot_name, Op::HotName));
        rows.push(Row::Cycle(tr!("rust_settings.network_password").into(), hot_pass, Op::HotPass));
    }
    if !hs.note.is_empty() {
        rows.push(Row::Info(tr!("rust_settings.last_error").into(), hs.note));
    }
    rows.push(Row::Header("VPN".into()));
    let vpns = data.vpns;
    if vpns.is_empty() {
        rows.push(Row::Info(tr!("rust_settings.vpn_connections").into(), tr!("rust_settings.none_set_up").into()));
    }
    for v in vpns {
        let state = if v.on { tr!("rust_settings.connected") } else { tr!("rust_settings.disconnected") };
        rows.push(Row::Item(v.name.clone(), state.into(), Cmd::Vpn(v)));
    }
    rows.push(Row::Header(tr!("rust_settings.proxy").into()));
    rows.push(hinted(toggle_row(tr!("rust_settings.use_a_proxy_server"), ext::INET, "ProxyEnable", 1, 0), tr!("rust_settings.routes_web_traffic_through_a_manual_prox")));
    rows.push(Row::Cycle(tr!("rust_settings.proxy_address").into(), ext::proxy_text, Op::Proxy));
    rows.push(hinted(Row::Cycle(tr!("rust_settings.setup_script_pac").into(), ext::pac_text, Op::Pac), tr!("rust_settings.url_of_a_script_that_chooses_a_proxy_per")));
    rows
}

pub(crate) fn hinted(row: Row, hint: &str) -> Row { Row::Hint(Box::new(row), hint.into()) }

pub(crate) fn toggle_row(label: &str, key: &'static str, name: &'static str, on_when: u32, default: u32) -> Row {
    Row::Toggle { label: label.into(), key, name, on_when, default }
}

pub(crate) fn display_rows() -> Vec<Row> {
    bright::probe_light_sensor(ping);
    // One read of the layout per refresh: each read enumerates every display device and its current mode.
    display_rows_for(display::layout().len(), bright::has_light_sensor())
}

/// The Display page for `monitors` attached displays and `sensor` ambient light sensor presence.
pub(super) fn display_rows_for(monitors: usize, sensor: Option<bool>) -> Vec<Row> {
    let head = |s: &str| Row::Header(s.into());
    let multi = monitors > 1;
    let mut rows = vec![head(tr!("rust_settings.displays"))];
    if multi {
        rows.extend((0..4).map(Row::Arrange));
    }
    rows.extend([
        Row::Cycle(tr!("rust_settings.display_4").into(), monitor_text, Op::Monitor),
        Row::Cycle(tr!("rust_settings.multiple_displays").into(), topo_text, Op::Topology),
        Row::Cycle(tr!("rust_settings.main_display").into(), primary_text, Op::Primary),
        head(tr!("rust_settings.selected_display")),
        Row::Cycle(tr!("rust_settings.resolution").into(), res_text, Op::Res),
        hinted(Row::Cycle(tr!("rust_settings.refresh_rate").into(), hz_text, Op::Hz), tr!("rust_settings.higher_hz_makes_motion_smoother_but_uses")),
        Row::Cycle(tr!("rust_settings.scale").into(), scale_text, Op::Scale),
        Row::Cycle(tr!("rust_settings.orientation").into(), orient_text, Op::Orient),
        hinted(Row::Switch(tr!("rust_settings.hdr").into(), hdr_on, Op::Hdr), tr!("rust_settings.wider_brightness_and_color_range_on_supp")),
    ]);
    if bright::level().is_some() {
        rows.push(Row::Slider(brightness_text().into(), Dial::Bright, None));
    }
    let adaptive = Row::Switch(tr!("rust_settings.adaptive_brightness").into(), adaptive_brightness_on, Op::AdaptiveBrightness);
    let adaptive_hint = if sensor == Some(false) { tr!("rust_settings.no_ambient_light_sensor_detected") } else { tr!("rust_settings.adjusts_screen_brightness_automatically") };
    rows.push(hinted(adaptive, adaptive_hint));
    // the topbar's bar on a second display, or none there; the main display always keeps its own
    if multi && topbar_installed() {
        rows.push(Row::Switch(tr!("rust_settings.taskbar_on_this_display").into(), bar_here_on, Op::BarHere));
    }
    rows.extend([
        head(tr!("rust_settings.colour")),
        hinted(Row::Switch(tr!("rust_settings.night_light").into(), ext::night_on, Op::Night), tr!("rust_settings.uses_warmer_colors_to_reduce_blue_light")),
        night_strength_row(),
    ]);
    if winrust_common::night_light::winrust_schedule() {
        rows.push(Row::Cycle(tr!("rust_settings.night_light_schedule").into(), ext::schedule_text, Op::NightSchedule));
    }
    rows
}

fn night_strength_row() -> Row {
    Row::Slider(tr!("rust_settings.strength").into(), Dial::Night, None)
}

pub(crate) fn sound_rows() -> Vec<Row> {
    let head = |s: &str| Row::Header(s.into());
    let mut rows = vec![
        head(tr!("rust_settings.output")),
        Row::Cycle(tr!("rust_settings.output_device").into(), out_dev_text, Op::OutDev),
        Row::Slider(tr!("rust_settings.volume").into(), Dial::Sound(audio::Src::Out), None),
        Row::Switch(tr!("rust_settings.mute").into(), sound_muted, Op::Mute),
        head(tr!("rust_settings.input")),
        Row::Cycle(tr!("rust_settings.input_device").into(), in_dev_text, Op::InDev),
        Row::Slider(tr!("rust_settings.microphone").into(), Dial::Sound(audio::Src::Mic), None),
        Row::Switch(tr!("rust_settings.microphone_muted").into(), mic_muted, Op::MicMute),
        head(tr!("rust_settings.volume_per_app")),
    ];
    audio::forget(); // read again: the timer asks before anything marked the values stale
    let apps = audio::apps();
    if apps.is_empty() {
        rows.push(Row::Info(tr!("rust_settings.apps_with_sound").into(), tr!("rust_settings.none_right_now").into()));
    }
    for (pid, name, path) in apps {
        rows.push(Row::Slider(name, Dial::Sound(audio::Src::App(pid)), path.map(|p| (p, 0))));
        if audio::app_out::offered(pid) {
            rows.push(Row::Cycle(tr!("rust_settings.output_device").into(), String::new, Op::AppOut(pid)));
        }
    }
    push_advanced_sound_rows(&mut rows);
    rows
}

fn push_advanced_sound_rows(rows: &mut Vec<Row>) {
    rows.extend([
        Row::Header(tr!("rust_settings.advanced").into()),
        hinted(Row::Item(tr!("rust_settings.more_sound_settings").into(), "mmsys.cpl".into(), Cmd::ControlApplet("mmsys.cpl")), tr!("rust_settings.classic_sound_panel_device_properties_fo")),
        hinted(Row::Item(tr!("rust_settings.windows_sound_settings").into(), String::new(), Cmd::NativeSettings(winrust_common::settings::native_uri("sound"))), tr!("rust_settings.system_sound_page_spatial_sound_troubles")),
    ]);
}

pub(crate) fn power_rows() -> Vec<Row> {
    let head = |s: &str| Row::Header(s.into());
    let snap = power_cache::power_snapshot();
    let mode_op = if snap.as_ref().is_some_and(|s| s.mode_choosable) { Op::PowerMode } else { Op::Nop };
    let saver_rows = snap
        .as_ref()
        .and_then(|s| s.saver_at)
        .map_or_else(Vec::new, |_| vec![
            Row::Cycle(tr!("rust_settings.turn_energy_saver_on_at_battery_level").into(), power_cache::saver_text, Op::SaverAt),
        ]);
    let lid_rows = snap
        .as_ref()
        .and_then(|s| s.lid_actions)
        .map_or_else(Vec::new, |actions| vec![
            Row::Cycle(tr!("rust_settings.lid_close_action_on_battery").into(), power_cache::lid_battery_text, Op::Lid { battery: true, actions }),
            Row::Cycle(tr!("rust_settings.lid_close_action_plugged_in").into(), power_cache::lid_ac_text, Op::Lid { battery: false, actions }),
        ]);
    let drive_rows = power_cache::drives_snapshot()
        .unwrap_or_default()
        .into_iter()
        .map(|(l, free, total, disk_label)| {
            // "Drive C: · Samsung SSD 990 PRO 2TB · SSD": the disk's model and type when Windows reports them
            let drive = drive_name(l);
            let label = match disk_label {
                Some(d) => format!("{drive} · {d}"),
                None => drive,
            };
            Row::Info(label, trf!("rust_settings.free_of", power::size(free), power::size(total)))
        })
        .collect();
    [
        vec![
            head(tr!("rust_settings.power")),
            Row::Cycle(tr!("rust_settings.battery").into(), power_cache::battery_text, Op::Nop),
            hinted(Row::Cycle(tr!("rust_settings.power_plan").into(), power_cache::plan_text, Op::Plan), tr!("rust_settings.classic_windows_profile_controlling_slee")),
            hinted(Row::Cycle(tr!("rust_settings.power_mode").into(), power_cache::mode_text, mode_op), tr!("rust_settings.balances_performance_and_battery_life_on")),
            Row::Cycle(tr!("rust_settings.turn_screen_off_after").into(), power_cache::screen_text, Op::Screen),
            Row::Cycle(tr!("rust_settings.sleep_after").into(), power_cache::sleep_text, Op::Sleep),
        ],
        saver_rows,
        lid_rows,
        vec![
            head(tr!("rust_settings.storage")),
            hinted(toggle_row(tr!("rust_settings.storage_sense_auto_cleanup"), STORAGE_SENSE, "01", 1, 0), tr!("rust_settings.automatically_deletes_temporary_files_an")),
        ],
        drive_rows,
        vec![
            head(tr!("rust_settings.disk_cleanup")),
            Row::Item(tr!("rust_settings.temporary_files_older_than_a_day").into(), ext::temp_text(), Cmd::CleanTemp),
            Row::Item(tr!("rust_settings.recycle_bin_2").into(), ext::bin_text(), Cmd::EmptyBin),
        ],
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// What a row says while something runs for its device.
pub(super) fn doing_text(what: bt::Doing) -> &'static str {
    match what {
        bt::Doing::Pairing => tr!("rust_settings.pairing"),
        bt::Doing::Connecting => tr!("rust_settings.connecting_2"),
        bt::Doing::Disconnecting => tr!("rust_settings.disconnecting"),
        bt::Doing::Removing => tr!("rust_settings.removing"),
    }
}

pub(crate) fn bt_rows() -> Vec<Row> {
    let s = bt::state();
    let head = |x: &str| Row::Header(x.into());
    let label = if s.bt.is_some() { "Bluetooth".into() } else { tr!("rust_settings.bluetooth_no_adapter").into() };
    let radio = Row::Switch(label, bt_on, Op::Bt);
    if s.search != bt::Search::Folded { return super::bt_picker::rows(&s, radio); }
    let mut rows = vec![head("Bluetooth"), radio, Row::Switch(tr!("rust_settings.airplane_mode").into(), air_on, Op::Air)];
    if s.bt.is_some() { rows.push(super::bt_picker::find_row()); }
    if s.bt == Some(true) {
        rows.push(head(tr!("rust_settings.paired_devices")));
        if s.paired.is_empty() {
            let title = tr!("rust_settings.no_paired_devices_yet");
            rows.push(Row::State(title.into(), String::new(), Tone::Off));
        }
        for d in &s.paired {
            let st = if let Some(what) = s.doing(&d.id) { doing_text(what) } else if d.connected { tr!("rust_settings.connected") } else { tr!("rust_settings.paired") };
            rows.push(Row::Item(d.name.clone(), st.into(), Cmd::BtDevice(d.id.clone())));
        }
        // Explorer's tray icon for this is gone without Explorer (#341)
        rows.push(head(tr!("rust_settings.file_transfer")));
        rows.push(Row::Item(tr!("rust_settings.send_files").into(), String::new(), Cmd::BtFiles("-send")));
        rows.push(Row::Item(tr!("rust_settings.receive_files").into(), String::new(), Cmd::BtFiles("-receive")));
    }
    // there is no page of our own for them yet (#5084)
    rows.push(head(tr!("rust_settings.printers")));
    rows.push(hinted(Row::Item(tr!("rust_settings.windows_printer_settings").into(), String::new(), Cmd::NativeSettings("ms-settings:printers")), tr!("rust_settings.system_printers_page_add_remove_queue")));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(wifi: bool, up: bool, internet: Option<bool>) -> net::Adapter {
        net::Adapter {
            name: "Net".into(), desc: String::new(), guid: "{00000000-0000-0000-0000-000000000001}".into(),
            if_index: 1, ipv6_if_index: 1, wifi, up, speed: 0,
            ipv4: vec![], ipv6: vec![], gateway: vec![], dns: vec![], static_dns: vec![],
            mac: String::new(), traffic: (0, 0), dhcp: true, internet,
        }
    }

    fn wifi_net_on(connected: bool, iface: u128) -> wifi::Net {
        wifi::Net { ssid: "Campus".into(), raw: b"Campus".to_vec(), quality: 80, connected, profile: Some("Campus".into()), sec: Some(wifi::Sec::Open), eap: None, iface: windows_sys::core::GUID::from_u128(iface) }
    }

    fn wifi_net(connected: bool) -> wifi::Net {
        wifi_net_on(connected, 1)
    }

    #[test]
    fn wifi_offline_requires_connected_wifi_adapter_without_internet() {
        assert!(wifi_offline(&[adapter(true, true, Some(false))], &[wifi_net(true)]));
        assert!(!wifi_offline(&[adapter(true, true, Some(true))], &[wifi_net(true)]));
        assert!(!wifi_offline(&[adapter(true, true, None)], &[wifi_net(true)]));
        assert!(!wifi_offline(&[adapter(true, false, Some(false))], &[wifi_net(true)]));
        assert!(!wifi_offline(&[adapter(false, true, Some(false))], &[wifi_net(true)]));
        assert!(!wifi_offline(&[adapter(true, true, Some(false))], &[wifi_net(false)]));
    }

    #[test]
    fn push_wifi_rows_places_portal_only_under_connected_network() {
        let mut with_portal = vec![];
        push_wifi_rows(&mut with_portal, vec![wifi_net(true), wifi_net(false)], true);
        assert_eq!(with_portal.len(), 3);
        assert!(matches!(with_portal[0], Row::Wifi(ref n, _) if n.connected));
        assert!(matches!(with_portal[1], Row::Item(_, _, Cmd::Portal)));
        assert!(matches!(with_portal[2], Row::Wifi(ref n, _) if !n.connected));

        let mut without_portal = vec![];
        push_wifi_rows(&mut without_portal, vec![wifi_net(true), wifi_net(false)], false);
        assert_eq!(without_portal.len(), 2);
        assert!(without_portal.iter().all(|r| !matches!(r, Row::Item(_, _, Cmd::Portal))));
    }

    #[test]
    fn night_light_strength_uses_a_slider() {
        assert!(matches!(night_strength_row(), Row::Slider(_, Dial::Night, ..)));
    }

    #[test]
    fn push_advanced_sound_rows_exposes_control_panel_and_native_sound_settings() {
        let mut rows = vec![];
        push_advanced_sound_rows(&mut rows);
        assert_eq!(rows.len(), 3);
        assert!(matches!(rows[0], Row::Header(_)));
        assert!(matches!(rows[1], Row::Hint(ref inner, ref h) if !h.is_empty() && matches!(inner.as_ref(), Row::Item(_, val, Cmd::ControlApplet("mmsys.cpl")) if val == "mmsys.cpl")));
        assert!(matches!(rows[2], Row::Hint(ref inner, ref h) if !h.is_empty() && matches!(inner.as_ref(), Row::Item(_, _, Cmd::NativeSettings("ms-settings:sound")))));
    }

    #[test]
    fn printers_open_windows_own_page_even_without_bluetooth() {
        let rows = bt_rows();
        let [.., Row::Header(_), Row::Hint(row, hint)] = &rows[..] else { panic!("no printers at the end of the page") };
        assert!(!hint.is_empty() && matches!(row.as_ref(), Row::Item(_, _, Cmd::NativeSettings("ms-settings:printers"))));
    }

    #[test]
    fn push_adapter_rows_adds_status_action_only_when_expanded_with_valid_guid() {
        let mut collapsed = vec![];
        push_adapter_rows(&mut collapsed, vec![adapter(false, true, Some(true))], None);
        assert_eq!(collapsed.len(), 1);
        assert!(matches!(collapsed[0], Row::Adapter(_, false)));

        let mut expanded_up = vec![];
        push_adapter_rows(&mut expanded_up, vec![adapter(false, true, Some(true))], Some("Net"));
        assert!(matches!(
            expanded_up.last(),
            Some(Row::Item(_, v, Cmd::AdapterStatus(g, true))) if v.is_empty() && g == "{00000000-0000-0000-0000-000000000001}"
        ));

        let mut expanded_down = vec![];
        push_adapter_rows(&mut expanded_down, vec![adapter(false, false, None)], Some("Net"));
        assert!(matches!(
            expanded_down.last(),
            Some(Row::Item(_, v, Cmd::AdapterStatus(g, false))) if v.is_empty() && g == "{00000000-0000-0000-0000-000000000001}"
        ));

        let mut bad_guid = adapter(false, true, Some(true));
        bad_guid.guid = "not-a-guid".into();
        let mut expanded_bad = vec![];
        push_adapter_rows(&mut expanded_bad, vec![bad_guid], Some("Net"));
        assert!(expanded_bad.iter().all(|r| !matches!(r, Row::Item(_, _, Cmd::AdapterStatus(..)))));
    }

    #[test]
    fn connection_rows_disconnect_wifi_else_open_ethernet_status() {
        // A connected Wi-Fi network gets a Disconnect row with its SSID and that adapter's GUID, even with Ethernet up.
        let mut rows = vec![];
        push_connection_rows(&mut rows, &[adapter(true, true, Some(true)), adapter(false, true, Some(true))], &[wifi_net_on(true, 7)]);
        assert_eq!(rows.len(), 1);
        let want7 = windows_sys::core::GUID::from_u128(7);
        assert!(matches!(&rows[0], Row::Item(_, ssid, Cmd::DisconnectWifi(n)) if ssid == "Campus" && n.connected && n.ssid == "Campus" && wifi::same_iface(&n.iface, &want7)));

        // Two adapters connected to the same SSID give one row per adapter, each with its own GUID.
        let (want1, want2) = (windows_sys::core::GUID::from_u128(1), windows_sys::core::GUID::from_u128(2));
        let mut rows = vec![];
        push_connection_rows(&mut rows, &[adapter(true, true, Some(true))], &[wifi_net_on(true, 1), wifi_net_on(true, 2)]);
        assert_eq!(rows.len(), 2);
        assert!(matches!(&rows[0], Row::Item(_, _, Cmd::DisconnectWifi(n)) if wifi::same_iface(&n.iface, &want1)));
        assert!(matches!(&rows[1], Row::Item(_, _, Cmd::DisconnectWifi(n)) if wifi::same_iface(&n.iface, &want2)));

        // Without connected Wi-Fi, a wired connection opens the native status/properties dialog.
        let mut rows = vec![];
        push_connection_rows(&mut rows, &[adapter(false, true, Some(true))], &[wifi_net(false)]);
        assert_eq!(rows.len(), 1);
        assert!(matches!(&rows[0], Row::Item(label, name, Cmd::AdapterStatus(g, true)) if label == "Состояние подключения…" && name == "Net" && g == "{00000000-0000-0000-0000-000000000001}"));

        // Ethernet with a non-GUID adapter id is not offered as a dead status row.
        let mut bad = adapter(false, true, Some(true));
        bad.guid = "not-a-guid".into();
        let mut rows = vec![];
        push_connection_rows(&mut rows, &[bad], &[]);
        assert!(rows.is_empty());

        // No active connection: no action rows.
        let mut rows = vec![];
        push_connection_rows(&mut rows, &[adapter(false, false, None)], &[wifi_net(false)]);
        assert!(rows.is_empty());
    }
}
