//! veloce: a top bar, a dock and a launcher that take the taskbar's place while they run (plugins/veloce). Explorer keeps
//! running; nothing in Windows' own settings is changed. What the install puts down, all of it taken away again by the
//! uninstall:
//! - `Program Files\veloce\veloce.exe` and the Start menu shortcut "Veloce";
//! - `%ProgramData%\WinRust\veloce.toml` and `palette.toml`, only when there are none (an update keeps the user's);
//! - start at sign-in: the scheduled task `veloce`, with the user's normal rights (Windows starts the `Run` key's programs
//!   late and one after another: minutes on a busy PC). Only when the task cannot be made: the value `Veloce` under `Run`.
//!
//! veloce itself runs from a copy in `%LOCALAPPDATA%\Veloce\run\` (plugins/veloce/src/runcopy.rs), so the file here is
//! never in use: an update replaces it, and the next start picks it up.
use crate::*;

pub(crate) fn vl_dir() -> PathBuf {
    program_files().join("veloce")
}

const VL_EXE: &str = "veloce.exe";
const VL_LNK: &str = "Veloce";
const VL_RUN: &str = "Veloce";
/// The sign-in task: the same name as in plugins/veloce/src/runcopy.rs, which keeps it pointing at its newest copy.
const VL_TASK: &str = "veloce";

/// The settings shipped with veloce: written only where the user has none.
const VL_SETTINGS: [(&str, &str); 2] = [("veloce.toml", include_str!("../../veloce.toml")), ("palette.toml", include_str!("../../palette.toml"))];

fn settings_dir() -> PathBuf {
    program_data().join("WinRust")
}

/// Asks a running veloce to end as on its "Quit veloce" (it gives the taskbar and the screen's work area back, and ends
/// WinRust's desktop if it started it), waits for it, then ends what is left: its copies and their watchers.
fn vl_quit() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, RegisterWindowMessageW};
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    for _ in 0..25 {
        let host = unsafe { FindWindowW(w("WinRustVeloce").as_ptr(), w("veloce").as_ptr()) };
        if host.is_null() {
            break;
        }
        // the message veloce answers by ending, also from a process with other rights (runcopy::sys::quit_message)
        unsafe { PostMessageW(host, RegisterWindowMessageW(w("WinRustVeloceQuit").as_ptr()), 0, 0) };
        thread::sleep(std::time::Duration::from_millis(200));
    }
    // the copies are named veloce-<size>-<time>.exe; the build itself may be running too (a developer's)
    for (pid, name) in i18n::proc::list() {
        let n = name.to_lowercase();
        if n == VL_EXE || (n.starts_with("veloce-") && n.ends_with(".exe")) {
            i18n::proc::kill(pid);
        }
    }
}

pub(crate) fn vl_install() -> Result<(), String> {
    vl_quit();
    tool_install(VL_EXE, &vl_dir(), Some(VL_LNK))?;
    let exe = vl_dir().join(VL_EXE);
    // a veloce that was killed may have left the taskbar hidden
    soft("veloce --restore", run(&exe.to_string_lossy(), &["--restore"]));
    let dir = settings_dir();
    for (name, text) in VL_SETTINGS {
        let p = dir.join(name);
        if !p.exists() {
            soft(&p.display().to_string(), fs::create_dir_all(&dir).and_then(|_| fs::write(&p, text)).map_err(|e| e.to_string()));
        }
    }
    // start at sign-in: veloce points the task at its newest copy each time it starts, and its menu switches it on and off
    let _ = crate::task::delete(VL_TASK);
    if user_task(VL_TASK, &exe, "--autostart", false, crate::task::When::Logon).is_ok() {
        soft("veloce task", crate::task::let_user_change(VL_TASK, &task_sid()));
        let _ = run("reg", &["delete", RUN_KEY, "/v", VL_RUN, "/f"]);
    } else {
        WARN.lock().unwrap().push(t!("задача veloce не создана: запуск через Run, с задержкой Windows", "veloce task was not created: it starts via Run, with a Windows startup delay", ja: "veloce タスクを作成できませんでした: Windows の起動遅延付きで Run 経由で起動します", pt: "a tarefa veloce não foi criada: ela inicia pelo Run, com o atraso de inicialização do Windows", zh: "veloce 计划任务未创建：它将通过 Run 启动，会有 Windows 启动延迟", tw: "未建立 veloce 排程工作：它將透過 Run 機碼啟動，並會有 Windows 啟動延遲", ko: "veloce 작업을 만들지 못했습니다: Run을 통해 Windows 시작 지연과 함께 시작됩니다", cs: "úloha veloce nebyla vytvořena: spouští se přes Run, se zpožděním při startu Windows", es: "no se creó la tarea veloce: se inicia mediante Run, con el retraso de inicio de Windows", de: "Aufgabe veloce wurde nicht erstellt: Sie startet über Run, mit Windows-Startverzögerung", fr: "la tâche veloce n’a pas été créée : elle démarre via Run, avec un délai au démarrage de Windows", tr: "veloce görevi oluşturulamadı: Run üzerinden, Windows başlangıç gecikmesiyle başlar").into());
        run("reg", &["add", RUN_KEY, "/v", VL_RUN, "/t", "REG_SZ", "/d", &format!("\"{}\" --autostart", exe.display()), "/f"])?;
    }
    let _ = winrust_common::launch::program(&exe.to_string_lossy()); // now, with the user's normal rights
    Ok(())
}

pub(crate) fn vl_uninstall() -> Result<(), String> {
    vl_quit();
    let _ = crate::task::delete(VL_TASK);
    let _ = run("reg", &["delete", RUN_KEY, "/v", VL_RUN, "/f"]);
    let exe = vl_dir().join(VL_EXE);
    if exe.is_file() {
        soft("veloce --restore", run(&exe.to_string_lossy(), &["--restore"]));
    }
    tool_remove(VL_EXE, &vl_dir(), Some(VL_LNK));
    // the settings go only while they are still the shipped ones: the user's own edits stay
    for (name, text) in VL_SETTINGS {
        let p = settings_dir().join(name);
        if fs::read_to_string(&p).is_ok_and(|t| t == text) {
            let _ = fs::remove_file(&p);
        }
    }
    // the folders go only when nothing else is in them (other WinRust plugins and the user's pins live there too)
    let _ = fs::remove_dir(settings_dir());
    if let Some(roaming) = std::env::var_os("APPDATA") {
        let _ = fs::remove_dir(Path::new(&roaming).join("WinRust"));
    }
    // the copies veloce ran from and its log (the signed-in user's, as rust-search does)
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let _ = fs::remove_dir_all(Path::new(&local).join("Veloce"));
    }
    Ok(())
}
