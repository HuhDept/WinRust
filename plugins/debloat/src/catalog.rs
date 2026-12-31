use winrust_common::tr;

// (service, what it is for). A function, not a `const`: `t!` needs the language at run time.
pub(crate) fn services() -> Vec<(&'static str, &'static str)> {
    vec![
        ("DiagTrack", tr!("debloat.connected_user_experiences_and_telemetry")),
        ("dmwappushservice", tr!("debloat.wap_push_message_routing_telemetry")),
        ("MapsBroker", tr!("debloat.downloaded_maps")),
        ("RetailDemo", tr!("debloat.retail_demo_mode")),
        // WerSvc is deliberately absent: disabling it exposes Fail Fast dialogs after ctfmon /
        // CoreUIComponents crashes (issue #5148). Undo still restores it from older journals.
        ("Fax", tr!("debloat.fax")),
        ("DPS", tr!("debloat.diagnostic_policy_service_troubleshooters")),
        ("WdiServiceHost", tr!("debloat.diagnostic_service_host_needs_dps")),
        ("WdiSystemHost", tr!("debloat.diagnostic_system_host_needs_dps")),
        ("whesvc", tr!("debloat.windows_health_and_optimized_experiences")),
        ("TrkWks", tr!("debloat.distributed_link_tracking")),
        ("WSAIFabricSvc", tr!("debloat.windows_ai_fabric_copilot_recall")),
        // InventorySvc: rust-explorer's install already disables them with its own backup; PcaSvc stays on (older games)
    ]
}

// (key, value, DWORD data, what it does). A function, not a `const`: `t!` needs the language at run time.
pub(crate) fn regs() -> Vec<(&'static str, &'static str, u32, &'static str)> {
    vec![
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection", "AllowTelemetry", 0, tr!("debloat.telemetry_to_the_minimum")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection", "DoNotShowFeedbackNotifications", 1, tr!("debloat.no_feedback_pop_ups")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsCopilot", "TurnOffWindowsCopilot", 1, tr!("debloat.copilot_off")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsAI", "DisableAIDataAnalysis", 1, tr!("debloat.recall_no_snapshots_of_your")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent", "DisableWindowsConsumerFeatures", 1, tr!("debloat.no_suggested_promoted_apps")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent", "DisableCloudOptimizedContent", 1, tr!("debloat.no_cloud_driven_content")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent", "DisableSoftLanding", 1, tr!("debloat.no_windows_tips_and_tricks")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\AdvertisingInfo", "DisabledByGroupPolicy", 1, tr!("debloat.no_advertising_id")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System", "EnableActivityFeed", 0, tr!("debloat.no_activity_history_timeline")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System", "PublishUserActivities", 0, tr!("debloat.activity_history_stays_local")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\GameDVR", "AllowGameDVR", 0, tr!("debloat.game_bar_background_capture_off")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "StartupBoostEnabled", 0, tr!("debloat.edge_does_not_preload_at")),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Edge", "BackgroundModeEnabled", 0, tr!("debloat.edge_does_not_run_after")),
        (r"HKCU\Software\Policies\Microsoft\Windows\Explorer", "DisableSearchBoxSuggestions", 1, tr!("debloat.no_web_results_in_search")),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SilentInstalledAppsEnabled", 0, tr!("debloat.no_apps_installed_behind_your")),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "PreInstalledAppsEnabled", 0, tr!("debloat.no_pre_installed_promoted_apps")),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "OemPreInstalledAppsEnabled", 0, tr!("debloat.no_oem_promoted_apps")),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SystemPaneSuggestionsEnabled", 0, tr!("debloat.no_ads_in_start")),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SubscribedContent-338388Enabled", 0, tr!("debloat.no_suggestions_in_start")),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SubscribedContent-338389Enabled", 0, tr!("debloat.no_tips_and_suggestions")),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SubscribedContent-353694Enabled", 0, tr!("debloat.no_suggestions_in_settings")),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "SubscribedContent-353696Enabled", 0, tr!("debloat.no_suggestions_in_settings")),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager", "RotatingLockScreenOverlayEnabled", 0, tr!("debloat.no_ads_on_the_lock")),
    ]
}

// ---------- optional groups ----------

/// Updater services of non-browser apps; winget updates the apps instead.
pub(crate) fn upd_services() -> Vec<(&'static str, &'static str)> {
    vec![
        ("AdobeARMservice", tr!("debloat.adobe_acrobat_updater")),
        ("AdobeUpdateService", tr!("debloat.adobe_updater")),
        ("AGSService", tr!("debloat.adobe_genuine_software_check")),
        ("AGMService", tr!("debloat.adobe_genuine_monitor")),
        ("MozillaMaintenance", tr!("debloat.mozilla_maintenance_firefox_still_updates")),
        ("dbupdate", tr!("debloat.dropbox_updater")),
        ("dbupdatem", tr!("debloat.dropbox_updater")),
        ("ccleaner", tr!("debloat.ccleaner_updater")),
        ("ccleanerm", tr!("debloat.ccleaner_updater")),
    ]
}

/// Scheduled tasks whose path starts with one of these (case ignored).
pub(crate) const UPD_TASKS: &[&str] = &[
    r"\Adobe Acrobat Update Task",
    r"\AdobeGCInvoker",
    r"\Mozilla\Firefox Background Update",
    r"\Mozilla\Firefox Default Browser Agent",
    r"\DropboxUpdateTaskMachine",
    r"\CCleaner Update",
    r"\CCleanerSkipUAC",
    r"\Opera scheduled Autoupdate",
    r"\Opera GX scheduled Autoupdate",
    r"\Opera scheduled assistant Autoupdate",
    r"\AppleSoftwareUpdate",
    r"\OneDrive Standalone Update Task",
    r"\OneDrive Reporting Task",
    r"\ZoomUpdateTask",
];

pub(crate) const WINGET_TASK: &str = r"\WinRust\Update apps";

pub(crate) const DEF_PROCS: &[&str] = &["cargo.exe", "rustc.exe"];

pub(crate) const HOSTS_BEGIN: &str = "# >>> WinRust DNS block >>>";
pub(crate) const HOSTS_END: &str = "# <<< WinRust DNS block <<<";

/// Ad and tracker hosts. No Microsoft domains: Defender reports hosts entries for them as SettingsModifier:Win32/HostsFileHijack.
pub(crate) const BLOCK: &[&str] = &[
    "doubleclick.net", "ad.doubleclick.net", "static.doubleclick.net", "stats.g.doubleclick.net", "googleads.g.doubleclick.net",
    "pubads.g.doubleclick.net", "securepubads.g.doubleclick.net", "cm.g.doubleclick.net", "googleadservices.com", "www.googleadservices.com",
    "pagead2.googlesyndication.com", "tpc.googlesyndication.com", "adservice.google.com", "partner.googleadservices.com",
    "google-analytics.com", "www.google-analytics.com", "ssl.google-analytics.com", "analytics.google.com", "googletagservices.com",
    "www.googletagservices.com", "app-measurement.com", "adnxs.com", "ib.adnxs.com", "secure.adnxs.com", "acdn.adnxs.com",
    "ads.yahoo.com", "analytics.yahoo.com", "advertising.com", "ads.pubmatic.com", "image6.pubmatic.com", "simage2.pubmatic.com",
    "ads.rubiconproject.com", "fastlane.rubiconproject.com", "pixel.rubiconproject.com", "openx.net", "us-ads.openx.net",
    "rtb.openx.net", "criteo.com", "static.criteo.net", "bidder.criteo.com", "dis.criteo.com", "taboola.com", "cdn.taboola.com",
    "trc.taboola.com", "outbrain.com", "widgets.outbrain.com", "log.outbrain.com", "amazon-adsystem.com", "aax.amazon-adsystem.com",
    "c.amazon-adsystem.com", "s.amazon-adsystem.com", "adsrvr.org", "match.adsrvr.org", "insight.adsrvr.org", "casalemedia.com",
    "as.casalemedia.com", "smartadserver.com", "www.smartadserver.com", "moatads.com", "z.moatads.com", "px.moatads.com",
    "scorecardresearch.com", "sb.scorecardresearch.com", "b.scorecardresearch.com", "quantserve.com", "pixel.quantserve.com",
    "quantcount.com", "hotjar.com", "static.hotjar.com", "script.hotjar.com", "vars.hotjar.com", "mouseflow.com", "cdn.mouseflow.com",
    "crazyegg.com", "script.crazyegg.com", "mixpanel.com", "api.mixpanel.com", "cdn.mxpnl.com", "segment.io", "api.segment.io",
    "cdn.segment.com", "amplitude.com", "api.amplitude.com", "api2.amplitude.com", "branch.io", "api2.branch.io", "app.adjust.com",
    "adjust.com", "appsflyer.com", "t.appsflyer.com", "inapps.appsflyer.com", "adcolony.com", "ads30.adcolony.com", "unityads.unity3d.com",
    "auction.unityads.unity3d.com", "applovin.com", "ms.applovin.com", "rt.applovin.com", "mopub.com", "ads.mopub.com", "inmobi.com",
    "chartboost.com", "live.chartboost.com", "vungle.com", "api.vungle.com", "yieldmo.com", "sharethrough.com", "btlr.sharethrough.com",
    "33across.com", "ssc.33across.com", "media.net", "contextual.media.net", "zedo.com", "revcontent.com", "trends.revcontent.com",
    "mgid.com", "servicer.mgid.com", "propellerads.com", "popads.net", "popcash.net", "exoclick.com", "syndication.exoclick.com",
    "adform.net", "track.adform.net", "serving-sys.com", "bs.serving-sys.com", "flashtalking.com", "servedby.flashtalking.com",
    "bluekai.com", "tags.bluekai.com", "krxd.net", "cdn.krxd.net", "demdex.net", "dpm.demdex.net", "everesttech.net",
    "omtrdc.net", "2o7.net", "tapad.com", "addthis.com", "s7.addthis.com", "sharethis.com", "w.sharethis.com", "ads.tiktok.com",
    "analytics.tiktok.com", "ads-api.tiktok.com", "an.facebook.com", "pixel.facebook.com", "ads.linkedin.com", "px.ads.linkedin.com",
    "ads.twitter.com", "static.ads-twitter.com", "ads-api.twitter.com", "analytics.twitter.com", "ads.reddit.com", "events.reddit.com",
    "ads.pinterest.com", "ct.pinterest.com", "an.yandex.ru", "mc.yandex.ru", "adfox.yandex.ru", "ads.adfox.ru", "top-fwz1.mail.ru",
    "ad.mail.ru", "rs.mail.ru", "counter.yadro.ru", "ssp.rambler.ru", "kraken.rambler.ru",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Group {
    Base,
    Updaters,
    Defender,
    Ntfs,
    Dns,
    Background,
    Vbs,
    Hdd,
}

impl Group {
    pub(crate) fn parse(s: &str) -> Option<Group> {
        Some(match s.to_ascii_lowercase().as_str() {
            "updaters" => Group::Updaters,
            "defender" => Group::Defender,
            "ntfs" => Group::Ntfs,
            "dns" => Group::Dns,
            "background" => Group::Background,
            "vbs" => Group::Vbs,
            "hdd" => Group::Hdd,
            _ => return None,
        })
    }
    pub(crate) fn file(self) -> &'static str {
        match self {
            Group::Base => "undo.txt",
            Group::Updaters => "undo-updaters.txt",
            Group::Defender => "undo-defender.txt",
            Group::Ntfs => "undo-ntfs.txt",
            Group::Dns => "undo-dns.txt",
            Group::Background => "undo-background.txt",
            Group::Vbs => "undo-vbs.txt",
            Group::Hdd => "undo-hdd.txt",
        }
    }
}

