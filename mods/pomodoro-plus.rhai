// name: Pomodoro Plus
// author: w8ffle
// description: Full Pomodoro cycle: focus and breaks, long break, auto-start, skip, reset and a progress widget
// permissions:

// ---------- настройки (редактируются в магазине модов: шестерёнка у мода) ----------

fn pp_int_setting(key, default_value, lo, hi) {
    let v = setting(key, default_value);
    if type_of(v) != "i64" { v = default_value; }
    if v < lo { v = lo; }
    if v > hi { v = hi; }
    v
}

fn pp_bool_setting(key, default_value) {
    let v = setting(key, default_value);
    if type_of(v) == "bool" { v } else { default_value }
}

fn pp_focus_secs() { pp_int_setting("focus_minutes", 25, 1, 180) * 60 }
fn pp_break_secs() { pp_int_setting("break_minutes", 5, 1, 60) * 60 }
fn pp_long_secs() { pp_int_setting("long_break_minutes", 15, 1, 120) * 60 }
fn pp_long_every() { pp_int_setting("long_break_every", 4, 1, 12) }

fn pp_settings_init() {
    setting("focus_minutes", 25);
    setting("break_minutes", 5);
    setting("long_break_minutes", 15);
    setting("long_break_every", 4);
    setting("auto_start_next", true);
    setting("show_message_box", false);
    setting("show_bar_widget", true);
}

// ---------- состояние (хранится в data/pomodoro-plus.txt) ----------

fn pp_phase() {
    let p = load("phase", "focus");
    if type_of(p) != "string" { return "focus"; }
    if p == "break" || p == "long_break" { return p; }
    "focus"
}

fn pp_done() {
    let d = load("done", 0);
    if type_of(d) != "i64" { d = 0; }
    if d < 0 { d = 0; }
    d
}

fn pp_phase_duration(phase) {
    if phase == "break" { return pp_break_secs(); }
    if phase == "long_break" { return pp_long_secs(); }
    pp_focus_secs()
}

fn pp_total_for(phase) {
    let total = load("total", -1);
    if type_of(total) != "i64" || total <= 0 {
        total = pp_phase_duration(phase);
        save("total", total);
    }
    total
}

fn pp_remaining_for(phase, total) {
    let rem = load("remaining", -1);
    if type_of(rem) != "i64" { rem = total; }
    if rem < 0 { rem = total; }
    if rem > total { rem = total; }
    rem
}

fn pp_phase_label(phase) {
    if phase == "break" { return "Перерыв"; }
    if phase == "long_break" { return "Длинный перерыв"; }
    "Фокус"
}

fn pp_fmt(sec) {
    if sec < 0 { sec = 0; }
    let m = sec / 60;
    let s = sec % 60;
    let mm = if m < 10 { `0${m}` } else { `${m}` };
    let ss = if s < 10 { `0${s}` } else { `${s}` };
    `${mm}:${ss}`
}

fn pp_init() {
    if load("initialized", false) { return; }
    let total = pp_focus_secs();
    save("phase", "focus");
    save("total", total);
    save("remaining", total);
    save("running", false);
    save("done", 0);
    save("notify", "");
    save("initialized", true);
}

fn pp_begin_phase(phase, run) {
    let total = pp_phase_duration(phase);
    save("phase", phase);
    save("total", total);
    save("remaining", total);
    save("running", run);
}

fn pp_start() {
    let phase = pp_phase();
    let total = pp_total_for(phase);
    let rem = pp_remaining_for(phase, total);
    if rem <= 0 {
        total = pp_phase_duration(phase);
        save("total", total);
        save("remaining", total);
    }
    save("running", true);
    print(`Старт: ${pp_phase_label(phase)} ${pp_fmt(pp_remaining_for(phase, pp_total_for(phase)))}`);
}

fn pp_finish_phase() {
    let phase = pp_phase();
    let finished_minutes = pp_total_for(phase) / 60;
    let next = "focus";
    if phase == "focus" {
        let done = pp_done() + 1;
        save("done", done);
        if done % pp_long_every() == 0 {
            next = "long_break";
        } else {
            next = "break";
        }
    }
    let auto = pp_bool_setting("auto_start_next", true);
    pp_begin_phase(next, auto);
    let next_minutes = pp_phase_duration(next) / 60;
    let tail = if auto {
        "Таймер уже идёт."
    } else {
        "Нажми «Старт», когда будешь готов."
    };
    if phase == "focus" {
        if next == "long_break" {
            save("notify", `Фокус ${finished_minutes} мин завершён. Длинный перерыв ${next_minutes} мин. ${tail}`);
        } else {
            save("notify", `Фокус ${finished_minutes} мин завершён. Перерыв ${next_minutes} мин. ${tail}`);
        }
    } else {
        save("notify", `Перерыв завершён. Фокус ${next_minutes} мин. ${tail}`);
    }
    let msg = load("notify", "");
    save("last_event", msg);
    let seq = load("event_seq", 0);
    if type_of(seq) != "i64" { seq = 0; }
    save("event_seq", seq + 1);
    print(`Завершён этап: ${pp_phase_label(phase)} → ${pp_phase_label(next)} (фокусов: ${pp_done()})`);
}

fn pp_tick() {
    if !load("running", false) { return; }
    let phase = pp_phase();
    let total = pp_total_for(phase);
    let rem = pp_remaining_for(phase, total);
    if rem <= 1 {
        pp_finish_phase();
    } else {
        save("remaining", rem - 1);
    }
}

pp_settings_init();
pp_init();

// ---------- поиск (Alt+Space): набери «Pomodoro Plus» ----------

command "Pomodoro Plus: Старт" {
    pp_start();
}

command "Pomodoro Plus: Пауза" {
    save("running", false);
    print("Пауза");
}

command "Pomodoro Plus: Старт / Пауза" {
    if load("running", false) {
        save("running", false);
        print("Пауза");
    } else {
        pp_start();
    }
}

command "Pomodoro Plus: Пропустить этап" {
    let was_running = load("running", false);
    let phase = pp_phase();
    if phase == "focus" {
        pp_begin_phase("break", was_running);
        print(`Пропуск: фокус → перерыв (фокусов: ${pp_done()})`);
    } else {
        pp_begin_phase("focus", was_running);
        print("Пропуск: перерыв → фокус");
    }
}

command "Pomodoro Plus: Сброс этапа" {
    let phase = pp_phase();
    let total = pp_phase_duration(phase);
    save("total", total);
    save("remaining", total);
    save("running", false);
    print(`Сброс этапа: ${pp_phase_label(phase)} ${pp_fmt(total)}`);
}

command "Pomodoro Plus: Новый цикл" {
    save("done", 0);
    pp_begin_phase("focus", false);
    print(`Новый цикл: счётчик сброшен, фокус ${pp_focus_secs() / 60} мин на паузе`);
}

command "Pomodoro Plus: Статус" {
    let phase = pp_phase();
    let total = pp_total_for(phase);
    let rem = pp_remaining_for(phase, total);
    let state = if load("running", false) { "идёт" } else { "на паузе" };
    say("Pomodoro Plus", `${pp_phase_label(phase)} · ${state} · осталось ${pp_fmt(rem)} · завершено фокусов: ${pp_done()} · длинный перерыв каждые ${pp_long_every()}`);
}

// ---------- горячая клавиша ----------

hotkey "Ctrl+Alt+Shift+P" {
    if load("running", false) {
        save("running", false);
        print("Пауза (горячая клавиша)");
    } else {
        pp_start();
    }
}

hotkey "Ctrl+Alt+Shift+Right" {
    let was_running = load("running", false);
    let phase = pp_phase();
    if phase == "focus" {
        pp_begin_phase("break", was_running);
        print(`Пропуск (горячая клавиша): фокус → перерыв (фокусов: ${pp_done()})`);
    } else {
        pp_begin_phase("focus", was_running);
        print("Пропуск (горячая клавиша): перерыв → фокус");
    }
}

hotkey "Ctrl+Alt+Shift+Down" {
    let phase = pp_phase();
    let total = pp_phase_duration(phase);
    save("total", total);
    save("remaining", total);
    save("running", false);
    print(`Сброс этапа (горячая клавиша): ${pp_phase_label(phase)} ${pp_fmt(total)}`);
}

hotkey "Ctrl+Alt+Shift+Up" {
    save("done", 0);
    pp_begin_phase("focus", false);
    print(`Новый цикл (горячая клавиша): счётчик сброшен, фокус ${pp_focus_secs() / 60} мин на паузе`);
}

// ---------- таймеры ----------
// Тик и уведомление специально в разных блоках: окно say не останавливает отсчёт.

every 1.sec {
    pp_tick();
}

every 1.sec {
    let msg = load("notify", "");
    if type_of(msg) != "string" || msg == "" { return; }
    save("notify", "");
    print(msg);
    if pp_bool_setting("show_message_box", false) {
        say("Pomodoro Plus", msg);
    }
}

// ---------- виджет на панели ----------

widget "Pomodoro Plus" 1.sec {
    if !pp_bool_setting("show_bar_widget", false) {
        ""
    } else {
        let phase = pp_phase();
        let total = pp_total_for(phase);
        let rem = pp_remaining_for(phase, total);
        let mark = if load("running", false) { "▶" } else { "⏸" };
        let label = "Фокус";
        if phase == "break" { label = "Перерыв"; }
        if phase == "long_break" { label = "Длинный перерыв"; }
        let glyph = if phase == "focus" { "🍅" } else { "☕" };
        `${glyph} ${mark} ${label} ${pp_fmt(rem)}`
    }
}
