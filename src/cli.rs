//! Command line: list / install / update / uninstall / rollback (see README).
use crate::*;

mod list;
mod preview;
mod wintools;

fn preview_usage() -> &'static str {
    tr!("installer.usage_plugin_launcher_install_plugin_all")
}

fn plugin_index(name: &str) -> Option<usize> {
    PLUGINS.iter().position(|p| p.name == name)
}

fn install_indices<'a>(names: &[&'a str]) -> Result<Vec<usize>, &'a str> {
    install_order(names, || ready().filter(|&i| selected_by_default(PLUGINS[i].name, false)), plugin_index)
}

fn unknown_plugin(n: &str) -> String {
    trf!("installer.unknown_plugin", n = n)
}

fn install_preview(args: Result<preview::PreviewArgs<'_>, preview::PreviewError>) -> i32 {
    let req = match args {
        Ok(req) => req,
        Err(preview::PreviewError::Usage) => {
            eprintln!("{}", preview_usage());
            return 2;
        }
        Err(preview::PreviewError::InvalidWintools(bad)) => {
            let err = if bad.is_empty() { wintools::WtArgError::MissingValue } else { wintools::WtArgError::InvalidTool(bad) };
            eprintln!("{}", wintools::format_wintools_error(&err));
            return 2;
        }
    };
    let indices = match install_indices(&req.names) {
        Ok(indices) => indices,
        Err(name) => {
            eprintln!("{}", unknown_plugin(name));
            return 2;
        }
    };

    let topbar_after = bar_dir().join("topbar.exe").is_file() || indices.iter().any(|&i| PLUGINS[i].name == "topbar");
    let wt_sel = req.wintools.unwrap_or_else(wt_effective_selection);
    let rows: Vec<(&str, String, Option<Vec<&'static str>>)> = indices.into_iter().map(|i| {
        let plugin = &PLUGINS[i];
        let (warning, tools) = if plugin.name == "wintools" {
            (wt_warning(wt_sel, plugin.warn.get()), Some(wt_sel.ids()))
        } else if plugin.name == RUST_EXPLORER && !rx_will_replace_shell(topbar_after) {
            (rx_folder_only_warn().to_string(), None)
        } else if plugin.actions.is_some() {
            (kept_text(plugin.name).unwrap_or(plugin.warn.get()).to_string(), None)
        } else {
            (plugin.desc.get().to_string(), None)
        };
        (plugin.name, warning, tools)
    }).collect();
    let document = preview::json_with_tools(rows.iter().map(|(n, w, t)| (*n, w.as_str(), t.clone())));
    let mut stdout = std::io::stdout().lock();
    match writeln!(stdout, "{document}").and_then(|_| stdout.flush()) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{}", winrust_common::trf!("installer.could_not_write_the_install_preview", error = error));
            1
        }
    }
}

// ---------- command line ----------
//
//   plugin-launcher list
//   plugin-launcher install <plugin>... --yes   (several names, or `all` for the defaults; without --yes it only prints warnings)
//   plugin-launcher uninstall <plugin>
//   plugin-launcher rollback --yes [--settings]   (--settings: the settings of the user go too)
//   plugin-launcher try [minutes]           (the bar for a while from a temporary folder, then everything as it was)
//   plugin-launcher autoupdate               (what the WinRust-update task runs as SYSTEM: src/update)
// Exit code 0 = done, 1 = failed, 2 = bad arguments or --yes missing. Run it from an elevated terminal: the manifest
// demands admin, and from a normal one Windows opens a separate elevated console whose output is lost.

pub(crate) fn cli(args: &[String]) -> i32 {
    // A windows-subsystem exe has no console of its own: use stdout if the caller redirected it (pipe, file),
    // else attach to the parent's console and write to it directly.
    let stdout_available = || {
        let output = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        !output.is_null() && output != INVALID_HANDLE_VALUE
    };
    let redirected = stdout_available();
    if let Some(args) = preview::install_args(args) {
        if !redirected {
            unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
            if !stdout_available() {
                return 1;
            }
        }
        return install_preview(args);
    }
    let mut out: Box<dyn Write> = if redirected {
        Box::new(std::io::stdout())
    } else {
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
        winrust_common::utf8_console();
        fs::OpenOptions::new().write(true).open("CONOUT$").map_or_else(|_| Box::new(std::io::sink()) as Box<dyn Write>, |f| Box::new(f))
    };
    let mut say = |s: &str| {
        let _ = writeln!(out, "{s}");
    };
    let yes = args.iter().any(|a| a == "--yes");
    // `--lang zh` (or `--lang=zh`) also switches the interface language, so one elevated command installs and enables
    // it: the components restarted below read lang.txt and start in it.
    let lang_arg = args.iter().enumerate().find_map(|(i, a)| match a.strip_prefix("--lang=") {
        Some(v) => Some(v.to_string()),
        None if a == "--lang" => args.get(i + 1).cloned(),
        None => None,
    });
    let (wt_sel, raw_words) = match wintools::extract_wintools_arg(args) {
        Ok(v) => v,
        Err(e) => return { say(&wintools::format_wintools_error(&e)); 2 },
    };
    set_wt_target(wt_sel);
    let mut words: Vec<&str> = Vec::new();
    let mut skip = false;
    for a in raw_words {
        if skip {
            skip = false;
        } else if a == "--yes" || a.starts_with("--lang=") {
            continue;
        } else if a == "--lang" {
            skip = true;
        } else {
            words.push(a);
        }
    }
    if let Some(code) = &lang_arg {
        let l = i18n::Lang::parse(code);
        i18n::set_lang(l);
        say(&trf!("installer.language", l.name()));
    }
    let usage = tr!("installer.usage_plugin_launcher_list_install_plugi");
    let result = match words.as_slice() {
        ["list"] => {
            let rows: Vec<(&str, &str)> = PLUGINS.iter().map(|p| {
                let status = if p.actions.is_none() {
                    tr!("installer.stub")
                } else if (p.installed)() {
                    tr!("installer.installed")
                } else {
                    tr!("installer.not_installed")
                };
                (p.name, status)
            }).collect();
            for line in list::format_rows(&rows) {
                say(&line);
            }
            return 0;
        }
        ["install", names @ ..] if !names.is_empty() => {
            let idx = match install_indices(names) {
                Ok(indices) => indices,
                Err(name) => return { say(&unknown_plugin(name)); 2 },
            };
            if !yes {
                let topbar_after = bar_dir().join("topbar.exe").is_file() || idx.iter().any(|&i| PLUGINS[i].name == "topbar");
                for &i in &idx {
                    let warn = if PLUGINS[i].name == "wintools" {
                        wt_warning(wt_sel.unwrap_or_else(wt_effective_selection), PLUGINS[i].warn.get())
                    } else if PLUGINS[i].name == RUST_EXPLORER && !rx_will_replace_shell(topbar_after) {
                        rx_folder_only_warn().to_string()
                    } else {
                        kept_text(PLUGINS[i].name).unwrap_or(PLUGINS[i].warn.get()).to_string()
                    };
                    say(&format!("{}: {}", PLUGINS[i].name, warn));
                    if let Some(note) = (PLUGINS[i].name == RUST_EXPLORER && rx_will_replace_shell(topbar_after)).then(rx_guests_note).flatten() {
                        say(&note);
                    }
                }
                return { say(tr!("installer.nothing_changed_repeat_with_yes_to_insta")); 2 };
            }
            // one that fails or is already there does not stop the rest
            let mut failed = false;
            for i in idx {
                if (PLUGINS[i].installed)() && !(PLUGINS[i].name == "wintools" && wt_sel.is_some()) {
                    say(&trf!("installer.is_already_installed", PLUGINS[i].name));
                    continue;
                }
                match install_plugin(i) {
                    Ok(m) => say(&m),
                    Err(e) => {
                        failed = true;
                        say(&trf!("installer.error", PLUGINS[i].name, e));
                    }
                }
            }
            return if failed { 1 } else { 0 };
        }
        // every installed non-cleanup plugin in table order (one UAC prompt for all); cleanup tools like purge/debloat are skipped
        ["update", "all"] => {
            let mut failed = false;
            for i in updatable_all((0..PLUGINS.len()).map(|i| (i, PLUGINS[i].actions.is_some(), PLUGINS[i].group != CLEANUP, (PLUGINS[i].installed)()))) {
                match install_plugin(i) {
                    Ok(m) => say(&m),
                    Err(e) => {
                        failed = true;
                        say(&trf!("installer.error", PLUGINS[i].name, e));
                    }
                }
            }
            return if failed { 1 } else { 0 };
        }
        ["update", n] => match plugin_index(n) {
            None => return { say(&trf!("installer.unknown_plugin", n = n)); 2 },
            Some(i) if !(PLUGINS[i].installed)() => return { say(&trf!("installer.is_not_installed_use_install", n = n)); 2 },
            Some(i) => match update_action(n, PLUGINS[i].group != CLEANUP, yes) {
                UpdateAction::Confirm => {
                    let warn = if PLUGINS[i].name == "wintools" {
                        wt_warning(wt_sel.unwrap_or_else(wt_effective_selection), PLUGINS[i].warn.get())
                    } else {
                        PLUGINS[i].warn.get().to_string()
                    };
                    say(&format!("{}: {}", PLUGINS[i].name, warn));
                    return { say(tr!("installer.nothing_changed_repeat_with_yes_to_updat")); 2 };
                }
                UpdateAction::RefreshPurge => tool_install("purge.exe", &pu_dir(), None).map(|_| n.to_string()),
                UpdateAction::RefreshDebloat => tool_install("debloat.exe", &db_dir(), None).map(|_| n.to_string()),
                UpdateAction::Install => install_plugin(i),
            },
        },
        ["uninstall", n] => match plugin_index(n) {
            None => return { say(&trf!("installer.unknown_plugin", n = n)); 2 },
            Some(i) if !(PLUGINS[i].installed)() && !leftovers(n) => return { say(&trf!("installer.is_not_installed", n = n)); 0 },
            Some(i) => uninstall_plugin(i),
        },
        ["autoupdate"] => autoupdate(None),
        ["autoupdate", "apply"] => autoupdate_apply(),
        ["autoupdate", "approved", ver] => autoupdate(Some(ver)),
        ["autoupdate", "restart", "all"] => updater_ui::restart_all_stale().map(|n| format!("restarted {n}")),
        ["autoupdate", "restart", id] => updater_ui::restart_component(id).map(|()| format!("restarted {id}")),
        ["autoupdate", "watch"] => autoupdate_watch(),
        ["autoupdate", "restore-previous"] => restore_previous_version(),
        ["autoupdate", "notify", "on"] => set_notify_only(true),
        ["autoupdate", "notify", "off"] => set_notify_only(false),
        ["autoupdate", "channel", "stable"] => set_channel(i18n::install::UpdateChannel::Stable),
        ["autoupdate", "channel", "dev"] => set_channel(i18n::install::UpdateChannel::Developer),
        ["autoupdate", "channel", "wait-stable", ver] => wait_for_next_stable(ver),
        ["autoupdate", "return-stable", ver] => return_to_stable(ver),
        words @ ["autoupdate", "dev-auto" | "dev-notify" | "dev-check" | "dev-apply" | "dev-install-unsigned", ..] => update::dev_cli(words),
        #[cfg(debug_assertions)]
        ["--debug-check"] => {
            let online = internet_online();
            let ver = tracked_version();
            let comps: Vec<&str> = i18n::install::installed_components().into_iter().map(|(id, _)| id).collect();
            let busy = i18n::install::is_fullscreen_or_busy();
            let res = if online { probe_latest() } else { Ok(None) };
            say(&format!("online={online} metered={} fullscreen_busy={busy} installed={ver} components={comps:?} probe={res:?}", metered()));
            Ok(String::new())
        }
        #[cfg(debug_assertions)]
        ["--debug-notify"] => {
            let shown = notify_ui::show("v0.8.8", false);
            say(&format!("debug-notify: shown={shown} (false means suppressed due to fullscreen/busy mode)"));
            Ok(String::new())
        }
        #[cfg(debug_assertions)]
        ["--debug-notify", ver] => {
            let shown = notify_ui::show(ver, false);
            say(&format!("debug-notify: ver={ver} shown={shown}"));
            Ok(String::new())
        }
        // Settings > About > Check for updates: the answer in a box, the caller has no console
        ["autoupdate", "now"] => {
            let r = manual_check(|new| {
                let old = current();
                let prompt = trf!("installer.install_winrust_over_this_replaces_local", new = new, old = old);
                unsafe { MessageBoxW(std::ptr::null_mut(), wide(&prompt).as_ptr(), wide("WinRust").as_ptr(), MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) == IDYES }
            });
            let text = match &r {
                Ok(m) if m.is_empty() => tr!("installer.up_to_date").to_string(),
                Ok(m) | Err(m) => m.clone(),
            };
            let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
            let icon = if r.is_ok() { MB_ICONINFORMATION } else { MB_ICONWARNING };
            unsafe { MessageBoxW(std::ptr::null_mut(), wide(&text).as_ptr(), wide("WinRust").as_ptr(), icon) };
            r
        }
        ["autoupdate", "on"] => set_autoupdate(true),
        ["autoupdate", "off"] => set_autoupdate(false),
        ["try", rest @ ..] if rest.len() <= 1 => match minutes(rest.first().copied()) {
            Some(m) => trial(m),
            None => return { say(usage); 2 },
        },
        ["rollback"] if yes => rollback(Settings::Keep),
        ["rollback", "--settings"] if yes => rollback(Settings::Delete),
        ["rollback", "--ask"] if yes => rollback(Settings::Ask), // "Installed apps" of Windows
        ["rollback"] => return { say(tr!("installer.removes_every_installed_plugin_repeat_wi")); 2 },
        _ => return { say(usage); say(preview_usage()); 2 },
    };
    match result {
        Ok(m) => { say(&m); 0 }
        Err(e) => { say(&trf!("installer.error_2", e = e)); 1 }
    }
}
