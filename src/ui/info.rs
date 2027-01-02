//! Factual micro-subtitles and "What / Touches / Undo" details for every plugin on `origin/main` (all 15 languages).

#[derive(Clone, Copy)]
pub(crate) struct PluginInfo {
    pub(crate) sub: &'static str,
    pub(crate) what: &'static str,
    pub(crate) touches: &'static str,
    pub(crate) undo: &'static str,
}

pub(crate) fn plugin_info(name: &str, keep_wsearch: bool) -> PluginInfo {
    match name {
        "rust-settings" => PluginInfo {
            sub: tr!("installer.standalone_app_windows_stays"),
            what: tr!("installer.lightweight_panel_for_display_sound_them"),
            touches: tr!("installer.files_in_program_files_and_start_shortcu"),
            undo: tr!("installer.uninstall_removes_the_app_and_restores_w"),
        },
        "photoview" => PluginInfo {
            sub: tr!("installer.standalone_app_windows_stays"),
            what: tr!("installer.instant_photo_viewer_with_arrow_browsing"),
            touches: tr!("installer.added_to_open_with_for_image_formats_def"),
            undo: tr!("installer.uninstall_deletes_the_app_and_cleans_up"),
        },
        "wiztree" => PluginInfo {
            sub: tr!("installer.standalone_app_windows_stays"),
            what: tr!("installer.visual_ntfs_mft_disk_space_treemap_in_se"),
            touches: tr!("installer.only_a_file_in_program_files_and_a_winru"),
            undo: tr!("installer.uninstall_deletes_the_app_folder_and_sho"),
        },
        "rust-shortcuts" => PluginInfo {
            sub: tr!("installer.winrust_hotkey_editor"),
            what: tr!("installer.global_and_in_window_shortcut_editor_wit"),
            touches: tr!("installer.only_program_files_binary_and_winrust_sh"),
            undo: tr!("installer.uninstall_removes_the_binary_and_start_m"),
        },
        "mod-store" => PluginInfo {
            sub: tr!("installer.standalone_app_windows_stays"),
            what: tr!("installer.browse_install_and_update_winrust_mods"),
            touches: tr!("installer.only_a_program_files_binary_and_start_menu_shortcut"),
            undo: tr!("installer.uninstall_removes_the_binary_and_start_m"),
        },
        "rust-explorer-app" => PluginInfo {
            sub: tr!("installer.app_only_explorer_untouched"),
            what: tr!("installer.fast_rust_file_manager_next_to_the_stock"),
            touches: tr!("installer.copies_rs_files_exe_and_start_shortcut_e"),
            undo: tr!("installer.uninstall_removes_only_the_standalone_bi"),
        },
        "topbar" => PluginInfo {
            sub: tr!("installer.replaces_windows_taskbar"),
            what: tr!("installer.lightweight_bottom_bar_start_menu_tray_a"),
            touches: tr!("installer.hides_stock_taskbar_adds_topbar_reshell"),
            undo: tr!("installer.uninstall_restores_the_stock_windows_tas"),
        },
        "rust-explorer" => PluginInfo {
            sub: tr!("installer.replaces_explorer_desktop"),
            what: tr!("installer.file_manager_and_desktop_shell_instead_o"),
            touches: tr!("installer.hkcu_folder_verbs_autorestartshell_0_rs"),
            undo: tr!("installer.uninstall_restores_explorer_as_shell_fol"),
        },
        "rust-search" => PluginInfo {
            sub: if keep_wsearch {
                tr!("installer.runs_next_to_windows_search")
            } else {
                tr!("installer.replaces_windows_search")
            },
            what: tr!("installer.instant_ntfs_file_search_triggered_with"),
            touches: if keep_wsearch {
                tr!("installer.installs_rs_service_and_launcher_keeps_w")
            } else {
                tr!("installer.disables_wsearch_blocks_searchhost_exe_i")
            },
            undo: tr!("installer.change_journal_restores_wsearch_and_regi"),
        },
        "rtaskmgr-win32" => PluginInfo {
            sub: tr!("installer.replaces_task_manager"),
            what: tr!("installer.lightweight_rust_monitor_for_processes_c"),
            touches: tr!("installer.redirects_taskmgr_exe_via_ifeo_registry"),
            undo: tr!("installer.uninstall_removes_the_ifeo_key_and_resto"),
        },
        "wintools" => PluginInfo {
            sub: tr!("installer.replaces_up_to_8_utilities"),
            what: tr!("installer.k_8_classic_utilities_in_one_light_exe_not"),
            touches: tr!("installer.redirects_only_the_tools_you_pick_via_if"),
            undo: tr!("installer.uninstall_removes_all_ifeo_redirects_ope"),
        },
        "debloat" => PluginInfo {
            sub: tr!("installer.turns_off_bloat_reversible"),
            what: tr!("installer.turns_off_telemetry_copilot_recall_start"),
            touches: tr!("installer.selected_services_and_registry_policies"),
            undo: tr!("installer.uninstall_runs_debloat_undo_and_restores"),
        },
        _ => PluginInfo {
            sub: tr!("installer.removes_apps_no_undo"),
            what: tr!("installer.permanently_uninstalls_bundled_junk_apps"),
            touches: tr!("installer.removes_appx_for_all_users_and_os_image"),
            undo: tr!("installer.irreversible_no_automatic_undo_reinstall"),
        },
    }
}
