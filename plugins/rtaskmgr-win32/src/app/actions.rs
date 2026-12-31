use crate::{startup, store, sys};
use native_windows_gui as nwg;
use super::*;

impl App {
    pub fn do_act(&self, act: Act) {
        match act {
            Act::ShowWindow => return self.show_window(),
            Act::Exit => return self.quit(),
            Act::RelaunchAdmin => {
                self.save_settings(); // the new instance reads them at start: same page, same columns
                if sys::relaunch_as_admin("--restart-admin") {
                    return self.quit();
                }
                return self.toast(tr!("rtaskmgr.running_as_administrator_was_cancelled"));
            }
            Act::Go(p) => return self.go_page(p),
            Act::RunTask => {
                // своё окно ввода: «Выполнить» проводника тянет за собой процесс explorer.exe,
                // который после закрытия диалога живёт ещё десятки секунд (время жизни COM-сервера)
                self.open_run_dialog();
                return;
            }
            Act::SetTheme(t) => {
                self.data.borrow_mut().cfg.theme = t;
                self.apply_theme();
                self.save_settings();
                return;
            }
            Act::ToggleTray => {
                let on = {
                    let mut d = self.data.borrow_mut();
                    d.cfg.to_tray = !d.cfg.to_tray;
                    d.cfg.tray_asked = true;
                    d.cfg.to_tray
                };
                self.toast(if on { tr!("rtaskmgr.closing_the_window_will_minimize_to_tray") } else { tr!("rtaskmgr.closing_the_window_will_quit_the_program") });
                self.save_settings();
                return;
            }
            Act::ToggleAutostart => {
                let want = !startup::self_autostart();
                let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
                let ok = startup::set_self_autostart(want, &exe);
                self.toast(match (ok, startup::self_autostart()) {
                    (true, true) => tr!("rtaskmgr.the_program_will_start_with_windows_stra"),
                    (true, false) => tr!("rtaskmgr.autostart_is_disabled"),
                    _ => tr!("rtaskmgr.could_not_change_autostart"),
                });
                return;
            }
            Act::ToggleEtw => {
                let msg = {
                    let mut d = self.data.borrow_mut();
                    if !d.is_admin {
                        tr!("rtaskmgr.per_process_network_needs_administrator").to_string()
                    } else if let Some(s) = d.etw.take() {
                        crate::net::stop(s);
                        d.net.clear();
                        d.cfg.etw = false;
                        tr!("rtaskmgr.per_process_network_is_off").into()
                    } else {
                        d.etw = crate::net::start();
                        d.cfg.etw = d.etw.is_some();
                        if d.etw.is_some() { tr!("rtaskmgr.per_process_network_is_on_network_column").into() } else { tr!("rtaskmgr.could_not_start_etw").into() }
                    }
                };
                self.toast(&msg);
                self.save_settings();
                return;
            }
            Act::ToggleGpuTemp => {
                let on = {
                    let mut d = self.data.borrow_mut();
                    d.cfg.gpu_temp_always = !d.cfg.gpu_temp_always;
                    d.cfg.gpu_temp_always
                };
                self.toast(if on { tr!("rtaskmgr.gpu_temperature_is_read_continuously") } else { tr!("rtaskmgr.gpu_temperature_is_read_only_on_the_gpu") });
                self.save_settings();
                return;
            }
            Act::ToggleAskEnd => {
                {
                    let mut d = self.data.borrow_mut();
                    d.cfg.ask_end = !d.cfg.ask_end;
                }
                self.save_settings();
                return;
            }
            Act::Export => return self.export(),
            Act::CpuGraph(v) => {
                self.data.borrow_mut().cfg.cpu_graph = v;
                let mut ui = self.ui.borrow_mut();
                ui.scroll = 0.0;
                ui.drag = None;
                drop(ui);
                self.save_settings();
                return self.invalidate();
            }
            Act::ToggleKernelTimes => {
                let mut d = self.data.borrow_mut();
                d.cfg.kernel_times = !d.cfg.kernel_times;
                drop(d);
                self.save_settings();
                return self.invalidate();
            }
            Act::ToggleSummary => {
                let mut d = self.data.borrow_mut();
                d.cfg.summary = !d.cfg.summary;
                drop(d);
                let mut ui = self.ui.borrow_mut();
                ui.lay = None; // раскладка другая: список ресурсов появляется или исчезает
                ui.scroll = 0.0;
                ui.drag = None;
                drop(ui);
                self.save_settings();
                return self.invalidate();
            }
            Act::HideGpu(i) => {
                {
                    let mut d = self.data.borrow_mut();
                    if let Some(name) = d.gpus.get(i).map(|g| g.adapter.name.clone()) {
                        crate::gpu::filter::add_hidden_name(&mut d.cfg.hide_gpu, &name);
                    }
                }
                return self.refresh_perf_gpu_visibility();
            }
            Act::ToggleHideVirtualGpus => {
                {
                    let mut d = self.data.borrow_mut();
                    d.cfg.hide_virtual_gpu = !d.cfg.hide_virtual_gpu;
                }
                return self.refresh_perf_gpu_visibility();
            }
            Act::ShowHiddenGpus => {
                self.data.borrow_mut().cfg.hide_gpu.clear();
                return self.refresh_perf_gpu_visibility();
            }
            // целый такт, а не только сбор данных: и сообщения правил, и таблицы, и перерисовка (в том числе на паузе)
            Act::RefreshNow => return self.tick(),
            Act::SetSpeed(v) => {
                self.data.borrow_mut().cfg.speed = v;
                self.apply_speed();
                self.save_settings();
                return;
            }
            Act::ToggleCol(i) => return self.toggle_col(i),
            Act::ResetCols => return self.reset_cols(),
            Act::CopyPerf | Act::CopyRow => {
                let text = if act == Act::CopyRow { self.row_text() } else { self.perf_text() };
                if text.is_empty() { return; }
                nwg::Clipboard::set_data_text(&self.win, &text);
                return self.toast(tr!("rtaskmgr.copied"));
            }
            _ => {}
        }
        let page = self.ui.borrow().page;
        let Some(row) = self.selected_row() else {
            self.toast(tr!("rtaskmgr.select_a_row_in_the_list_first"));
            return;
        };
        if act == Act::Toggle {
            return self.toggle_expand(&row.key);
        }
        if act == Act::Details {
            return self.go_details(&row.pids);
        }
        match page {
            Page::Services => return self.act_service(&row, act),
            Page::Startup => return self.act_startup(&row, act),
            Page::Boost => return self.act_boost(&row, act),
            Page::Rules => {
                if let Ok(i) = row.key.parse::<usize>() {
                    let mut d = self.data.borrow_mut();
                    if i < d.rules.len() {
                        match act {
                            Act::RuleDelete => { d.rules.remove(i); }
                            Act::RuleToggle => { d.rules[i].enabled = !d.rules[i].enabled; }
                            Act::RulePriority(class) => {
                                let name = d.rules[i].proc.clone();
                                if !matches!(d.rules[i].act, store::RuleAct::Priority(_)) { return; }
                                let enabled = d.rules[i].enabled;
                                store::set_priority_rule(&mut d.rules, &name, class);
                                d.rules[i].enabled = enabled;
                            }
                            _ => return,
                        }
                        d.reset_rule_timers();
                    }
                }
                self.save_settings();
                self.rebuild();
                return;
            }
            _ => {}
        }
        self.act_process(&row, act);
    }


    fn refresh_perf_gpu_visibility(&self) {
        let new_sel = {
            let d = self.data.borrow();
            let kinds = perf_kinds(&d);
            crate::gpu::filter::fallback_perf_sel(self.ui.borrow().perf_sel, &kinds)
        };
        {
            let mut ui = self.ui.borrow_mut();
            if ui.perf_sel != new_sel {
                ui.perf_sel = new_sel;
                ui.scroll = 0.0;
                ui.drag = None;
            }
            ui.lay = None;
        }
        self.data.borrow_mut().want_gpu_temp = matches!(new_sel, PerfKind::Gpu(_));
        self.save_settings();
        self.invalidate();
    }

    /// The columns of a page as they are on the screen.
    fn shown_cols(&self, page: Page) -> Vec<usize> {
        order::shown(&order::whole(self.data.borrow().cfg.cols.get(&(page as usize)), columns(page).len()))
    }

    /// The selected row as it is on the screen, one tab between two columns.
    fn row_text(&self) -> String {
        let page = self.ui.borrow().page;
        self.selected_row().map(|r| joined(&r.cells, &self.shown_cols(page))).unwrap_or_default()
    }

    pub(super) fn export(&self) {
        let ui = self.ui.borrow();
        if !ui.has_rows() {
            drop(ui);
            return self.toast(tr!("rtaskmgr.nothing_to_export_on_this_page"));
        }
        let esc = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut out = String::from("\u{feff}");
        let titles = columns(ui.page);
        let cols = self.shown_cols(ui.page);
        out += &cols.iter().map(|&i| esc(titles[i].title)).collect::<Vec<_>>().join(";");
        for r in ui.rows.iter().filter(|r| !r.header) {
            out += "\r\n";
            out += &cols.iter().map(|&i| esc(r.cells.get(i).map_or("", String::as_str))).collect::<Vec<_>>().join(";");
        }
        let (y, mo, d, h, mi, s) = sys::local_time();
        let dir = winrust_common::launch::desktop_dir();
        let name = format!("rtaskmgr-{}-{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}.csv", page_title(ui.page));
        drop(ui); // the dialog pumps messages: nothing may stay borrowed
        let Some(path) = save_csv_as(self.win.handle.hwnd().unwrap_or(std::ptr::null_mut()) as _, &dir, &name) else { return };
        match winrust_common::user_fs::write(&path, out) {
            Ok(()) => self.toast(&trf!("rtaskmgr.saved", path.display())),
            Err(e) => self.toast(&trf!("rtaskmgr.could_not_save_csv", e = e)),
        }
    }

    // ================= окно, тема, настройки =================
}

/// "Save as" for a CSV export, starting on the Desktop; None when cancelled.
fn save_csv_as(owner: windows_sys::Win32::Foundation::HWND, dir: &str, name: &str) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::UI::Controls::Dialogs::{GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let mut file = [0u16; 1024];
    for (to, c) in file.iter_mut().zip(name.encode_utf16().take(1023)) {
        *to = c;
    }
    let (dir, filter, ext) = (wide(dir.as_ref()), wide("CSV\0*.csv\0".as_ref()), wide("csv".as_ref()));
    let mut o: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    (o.hwndOwner, o.lpstrFile, o.nMaxFile) = (owner, file.as_mut_ptr(), file.len() as u32);
    (o.lpstrInitialDir, o.lpstrFilter, o.lpstrDefExt) = (dir.as_ptr(), filter.as_ptr(), ext.as_ptr());
    o.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    if unsafe { GetSaveFileNameW(&mut o) } == 0 {
        return None;
    }
    let n = file.iter().position(|&c| c == 0).unwrap_or(0);
    Some(std::ffi::OsString::from_wide(&file[..n]).into())
}

pub(super) fn joined(cells: &[String], cols: &[usize]) -> String {
    cols.iter().map(|&i| cells.get(i).map_or("", String::as_str)).collect::<Vec<_>>().join("\t")
}
