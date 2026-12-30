// name: ByteOn Stats
// author: alimul-avro
// description: Customizable coloured CPU, RAM, GPU, VRAM, internet speed & battery pills for taskbar and Dynamic Island
// permissions: system
//
// ByteOn Stats v2.0 — WinRust mod edition of ByteOn.
// Mod guide: https://github.com/HuhDept/WinRust/blob/main/mods/README.md
//
// Settings metadata for WinRust's native Mod Settings UI (also editable directly in byteon-stats.ini):
// @setting show_cpu        | Show CPU pill            | bool   |
// @setting show_ram        | Show RAM pill            | bool   |
// @setting show_gpu        | Show GPU pill            | bool   |
// @setting show_vram       | Show VRAM pill           | bool   |
// @setting show_net        | Show Internet Speed pill | bool   |
// @setting show_battery    | Show Battery pill        | bool   |
// @setting view_mode       | Taskbar view mode        | enum   | compact,full,icons
// @setting compact_labels  | Compact short labels     | bool   |
// @setting palette         | Color palette            | enum   | traffic,cyber,ocean,pastel,sunset,mono,custom
// @setting cpu_style       | CPU visual style         | enum   | graph,meter,ring,text
// @setting ram_style       | RAM visual style         | enum   | ring,meter,graph,text
// @setting gpu_style       | GPU visual style         | enum   | graph,meter,ring,text
// @setting vram_style      | VRAM visual style        | enum   | ring,meter,graph,text
// @setting battery_style   | Battery visual style     | enum   | battery,ring,meter,text
// @setting net_unit        | Network speed unit       | enum   | auto,MB/s,Mb/s,KB/s
// @setting low_threshold   | Low-to-mid % threshold   | int    | 0..100
// @setting mid_threshold   | Mid-to-high % threshold  | int    | 0..100
// @setting warning_percent | High warning % (!)       | int    | 0..100
// @setting battery_low     | Low battery % threshold  | int    | 0..100
// @setting battery_alert   | Low battery popup alert  | bool   |
// @setting net_high_mbps   | High network speed Mb/s  | int    | 1..10000
// @setting color_low       | Custom low color         | color  |
// @setting color_mid       | Custom mid color         | color  |
// @setting color_high      | Custom high color        | color  |
// @setting color_crit      | Custom critical color    | color  |
// @setting color_net       | Custom network color     | color  |
// @setting color_charge    | Custom charging color    | color  |
// @setting cpu_graph       | Legacy CPU graph switch  | bool   |

fn clamp_int(v, lo, hi) {
    if v < lo { lo } else if v > hi { hi } else { v }
}

fn clamp_pct(v) {
    clamp_int(v, 0, 100)
}

fn safe_int(v, fallback, lo, hi) {
    let t = type_of(v);
    let n = if t == "i64" || t == "i32" {
        v
    } else if t == "f64" {
        v.to_int()
    } else {
        fallback
    };
    clamp_int(n, lo, hi)
}

fn safe_bool(v, fallback) {
    if type_of(v) == "bool" { v } else { fallback }
}

fn safe_choice(v, allowed, fallback) {
    if type_of(v) != "string" { return fallback; }
    let s = v;
    s.trim();
    for item in allowed {
        if s == item { return s; }
    }
    fallback
}

fn safe_color(v, fallback) {
    if type_of(v) != "string" { return fallback; }
    let s = v;
    s.trim();
    if s == "" { return ""; }
    if s.len() == 7 && s.sub_string(0, 1) == "#" { s } else { fallback }
}

fn mark(v, warn) {
    if v >= warn { "!" } else { "" }
}

fn resolve_palette(name, c_low, c_mid, c_high, c_crit, c_net, c_chg) {
    if name == "cyber" {
        ["#00F5D4", "#00BBF9", "#9B5DE5", "#F15BB5", "#00F5D4", "#00F5D4"]
    } else if name == "ocean" {
        ["#2EC4B6", "#3A86FF", "#8338EC", "#FF006E", "#38BDF8", "#2EC4B6"]
    } else if name == "pastel" {
        ["#80ED99", "#FFE66D", "#FFAD60", "#FF6B6B", "#72EFDD", "#80ED99"]
    } else if name == "sunset" {
        ["#FFD166", "#F78C6B", "#EF476F", "#D90429", "#4CC9F0", "#FFD166"]
    } else if name == "mono" {
        ["", "", "", "", "", ""]
    } else if name == "custom" {
        [c_low, c_mid, c_high, c_crit, c_net, c_chg]
    } else {
        // default: "traffic" (green -> yellow -> orange -> red)
        ["#30D158", "#FFD60A", "#FF9F0A", "#FF453A", "#38BDF8", "#30D158"]
    }
}

fn usage_color(pct, t_low, t_mid, t_warn, pal) {
    if pal[0] == "" { return ""; }
    if pct >= t_warn {
        pal[3]
    } else if pct >= t_mid {
        pal[2]
    } else if pct >= t_low {
        pal[1]
    } else {
        pal[0]
    }
}

fn bat_color(pct, is_chg, t_low, pal) {
    if pal[0] == "" { return ""; }
    if is_chg {
        pal[5]
    } else if pct <= t_low {
        pal[3]
    } else if pct <= t_low + 15 {
        pal[2]
    } else if pct <= 50 {
        pal[1]
    } else {
        pal[0]
    }
}

fn net_color(down_bps, up_bps, high_mbps, pal) {
    if pal[0] == "" { return ""; }
    let tot = down_bps + up_bps;
    let hi = high_mbps * 125000;
    if tot >= hi {
        pal[3]
    } else if tot >= hi / 2 {
        pal[2]
    } else if tot >= hi / 8 {
        pal[1]
    } else if tot > 1024 {
        pal[4]
    } else {
        pal[0]
    }
}

fn format_speed(bps, unit) {
    let b = if bps < 0 { 0 } else { bps };
    if unit == "KB/s" {
        let kb = b / 1024;
        if kb > 9999 { `${kb / 1024}M` } else { `${kb}K` }
    } else if unit == "MB/s" {
        let t10 = (b * 10) / 1048576;
        if t10 < 100 { `${t10 / 10}.${t10 % 10}MB` } else { `${t10 / 10}MB` }
    } else if unit == "Mb/s" {
        let t10 = (b * 80) / 1000000;
        if t10 < 100 { `${t10 / 10}.${t10 % 10}Mb` } else { `${t10 / 10}Mb` }
    } else {
        if b < 1000 {
            `${b}B`
        } else if b < 1024000 {
            `${b / 1024}K`
        } else if b < 10485760 {
            let t10 = (b * 10) / 1048576;
            `${t10 / 10}.${t10 % 10}M`
        } else {
            let mb = b / 1048576;
            if mb > 999 { "999M" } else { `${mb}M` }
        }
    }
}

fn draw_pill(parts, col) {
    if col == "" {
        #{ draw: parts }
    } else {
        #{ draw: parts, color: col }
    }
}

fn stat_pill(style, view_mode, val, hist, label, col) {
    let parts = [];
    if view_mode == "icons" {
        if style == "graph" || style == "meter" {
            parts.push(#{ meter: val });
        } else {
            parts.push(#{ ring: val });
        }
        parts.push(label);
        return draw_pill(parts, col);
    }
    if style == "graph" {
        if view_mode == "compact" && hist.len() > 6 {
            let short = [];
            let i = hist.len() - 6;
            while i < hist.len() {
                short.push(hist[i]);
                i += 1;
            }
            parts.push(#{ graph: short });
        } else {
            parts.push(#{ graph: hist });
        }
    } else if style == "meter" {
        parts.push(#{ meter: val });
    } else if style == "ring" {
        parts.push(#{ ring: val });
    }
    parts.push(label);
    draw_pill(parts, col)
}

// --- User settings (editable via Mod Store gear UI or byteon-stats.ini) ---
let show_cpu = safe_bool(setting("show_cpu", true), true);
let show_ram = safe_bool(setting("show_ram", true), true);
let show_gpu = safe_bool(setting("show_gpu", true), true);
let show_vram = safe_bool(setting("show_vram", true), true);
let show_net = safe_bool(setting("show_net", true), true);
let show_battery = safe_bool(setting("show_battery", true), true);

let view_modes = ["compact", "full", "icons"];
let view_mode = safe_choice(setting("view_mode", "compact"), view_modes, "compact");
let compact_opt = safe_bool(setting("compact_labels", true), true);
let compact = compact_opt || view_mode != "full";

let styles = ["graph", "meter", "ring", "text"];
let bat_styles = ["battery", "ring", "meter", "text"];
let units = ["auto", "MB/s", "Mb/s", "KB/s"];
let palettes = ["traffic", "cyber", "ocean", "pastel", "sunset", "mono", "custom"];

let legacy_graph = safe_bool(setting("cpu_graph", true), true);
let cpu_style_raw = safe_choice(setting("cpu_style", "graph"), styles, "graph");
let cpu_style = if !legacy_graph && cpu_style_raw == "graph" { "text" } else { cpu_style_raw };
let ram_style = safe_choice(setting("ram_style", "ring"), styles, "ring");
let gpu_style = safe_choice(setting("gpu_style", "graph"), styles, "graph");
let vram_style = safe_choice(setting("vram_style", "ring"), styles, "ring");
let bat_style = safe_choice(setting("battery_style", "battery"), bat_styles, "battery");
let net_unit = safe_choice(setting("net_unit", "auto"), units, "auto");

let warn = safe_int(setting("warning_percent", 85), 85, 0, 100);
let mid_t = safe_int(setting("mid_threshold", 75), 75, 0, warn);
let low_t = safe_int(setting("low_threshold", 50), 50, 0, mid_t);
let low = safe_int(setting("battery_low", 15), 15, 0, 100);
let low_reset = clamp_pct(low + 2);
let bat_alert = safe_bool(setting("battery_alert", true), true);
let net_high = safe_int(setting("net_high_mbps", 50), 50, 1, 10000);

let pal_name = safe_choice(setting("palette", "traffic"), palettes, "traffic");
let c_low = safe_color(setting("color_low", "#30D158"), "#30D158");
let c_mid = safe_color(setting("color_mid", "#FFD60A"), "#FFD60A");
let c_high = safe_color(setting("color_high", "#FF9F0A"), "#FF9F0A");
let c_crit = safe_color(setting("color_crit", "#FF453A"), "#FF453A");
let c_net = safe_color(setting("color_net", "#38BDF8"), "#38BDF8");
let c_chg = safe_color(setting("color_charge", "#30D158"), "#30D158");
let pal = resolve_palette(pal_name, c_low, c_mid, c_high, c_crit, c_net, c_chg);

// History buffers (12 samples, oldest first) and in-memory session peaks.
let cpu_hist = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
let ram_hist = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
let gpu_hist = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
let vram_hist = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
let peak_cpu = 0;
let peak_ram = 0;
let peak_gpu = 0;
let peak_vram = 0;
let peak_down = 0;
let peak_up = 0;

// Pill 1: CPU
widget "ByteOn CPU" 2.sec {
    if !show_cpu { return ""; }
    let c = clamp_pct(cpu());
    if c > peak_cpu { peak_cpu = c; }
    if cpu_style == "graph" {
        cpu_hist.shift();
        cpu_hist.push(c);
    }
    let lbl = if view_mode == "icons" { `${c}%${mark(c, warn)}` } else if compact { `C${c}%${mark(c, warn)}` } else { `CPU ${c}%${mark(c, warn)}` };
    let col = usage_color(c, low_t, mid_t, warn, pal);
    stat_pill(cpu_style, view_mode, c, cpu_hist, lbl, col)
}

// Pill 2: RAM
widget "ByteOn RAM" 5.sec {
    if !show_ram { return ""; }
    let m = clamp_pct(ram());
    if m > peak_ram { peak_ram = m; }
    if ram_style == "graph" {
        ram_hist.shift();
        ram_hist.push(m);
    }
    let lbl = if view_mode == "icons" { `${m}%${mark(m, warn)}` } else if compact { `R${m}%${mark(m, warn)}` } else { `RAM ${m}%${mark(m, warn)}` };
    let col = usage_color(m, low_t, mid_t, warn, pal);
    stat_pill(ram_style, view_mode, m, ram_hist, lbl, col)
}

// Pill 3: GPU
widget "ByteOn GPU" 2.sec {
    if !show_gpu { return ""; }
    let g = gpu();
    if g < 0 { return ""; }
    let g = clamp_pct(g);
    if g > peak_gpu { peak_gpu = g; }
    if gpu_style == "graph" {
        gpu_hist.shift();
        gpu_hist.push(g);
    }
    let lbl = if view_mode == "icons" { `${g}%${mark(g, warn)}` } else if compact { `G${g}%${mark(g, warn)}` } else { `GPU ${g}%${mark(g, warn)}` };
    let col = usage_color(g, low_t, mid_t, warn, pal);
    stat_pill(gpu_style, view_mode, g, gpu_hist, lbl, col)
}

// Pill 4: VRAM
widget "ByteOn VRAM" 3.sec {
    if !show_vram { return ""; }
    let v = vram();
    if v < 0 { return ""; }
    let v = clamp_pct(v);
    if v > peak_vram { peak_vram = v; }
    if vram_style == "graph" {
        vram_hist.shift();
        vram_hist.push(v);
    }
    let lbl = if view_mode == "icons" { `${v}%${mark(v, warn)}` } else if compact { `V${v}%${mark(v, warn)}` } else { `VRAM ${v}%${mark(v, warn)}` };
    let col = usage_color(v, low_t, mid_t, warn, pal);
    stat_pill(vram_style, view_mode, v, vram_hist, lbl, col)
}

// Pill 5: Internet speed (down / up)
widget "ByteOn Net" 2.sec {
    if !show_net { return ""; }
    let d = net_down();
    let u = net_up();
    if d < 0 { d = 0; }
    if u < 0 { u = 0; }
    if d > peak_down { peak_down = d; }
    if u > peak_up { peak_up = u; }
    let col = net_color(d, u, net_high, pal);
    let ds = format_speed(d, net_unit);
    let us = format_speed(u, net_unit);
    let parts = if view_mode == "icons" {
        [#{ icon: "down" }, ds]
    } else if compact {
        [`↓${ds} ↑${us}`]
    } else {
        [#{ icon: "down" }, ds, #{ icon: "up" }, us]
    };
    draw_pill(parts, col)
}

// Pill 6: Battery (hidden when no battery is present)
widget "ByteOn Battery" 30.sec {
    if !show_battery { return ""; }
    let b = battery();
    if b < 0 { return ""; }
    let b = clamp_pct(b);
    let chg = charging();
    let col = bat_color(b, chg, low, pal);
    let text = if !chg && b <= low && view_mode == "full" { `${b}% LOW` } else if !chg && b <= low { `${b}!` } else { `${b}%` };
    let parts = [];
    if bat_style == "battery" {
        parts.push(#{ battery: b, charging: chg });
    } else if bat_style == "ring" {
        parts.push(#{ ring: b });
    } else if bat_style == "meter" {
        parts.push(#{ meter: b });
    }
    parts.push(text);
    draw_pill(parts, col)
}

// Summary from the search card: type "ByteOn".
command "ByteOn: stats" {
    let c = clamp_pct(cpu());
    let m = clamp_pct(ram());
    let g = gpu();
    let v = vram();
    let d = net_down();
    let u = net_up();
    let b = battery();
    let chg = charging();
    if c > peak_cpu { peak_cpu = c; }
    if m > peak_ram { peak_ram = m; }
    if g >= 0 && g > peak_gpu { peak_gpu = clamp_pct(g); }
    if v >= 0 && v > peak_vram { peak_vram = clamp_pct(v); }
    if d > peak_down { peak_down = d; }
    if u > peak_up { peak_up = u; }
    let g_txt = if g < 0 { "n/a" } else { `${clamp_pct(g)}%${mark(clamp_pct(g), warn)} (peak ${peak_gpu}%)` };
    let v_txt = if v < 0 { "n/a" } else { `${clamp_pct(v)}%${mark(clamp_pct(v), warn)} (peak ${peak_vram}%)` };
    let b_txt = if b < 0 {
        "no battery"
    } else {
        let bp = clamp_pct(b);
        if chg { `${bp}% (charging)` } else if bp <= low { `${bp}% LOW` } else { `${bp}%` }
    };
    let net_txt = `↓${format_speed(d, net_unit)} ↑${format_speed(u, net_unit)}`;
    let msg = `CPU ${c}%${mark(c, warn)} (peak ${peak_cpu}%)\n` +
        `RAM ${m}%${mark(m, warn)} (peak ${peak_ram}%)\n` +
        `GPU ${g_txt}\n` +
        `VRAM ${v_txt}\n` +
        `Net ${net_txt}\n` +
        `Battery ${b_txt}\n` +
        `Palette: ${pal_name} | Thresholds: ${low_t}/${mid_t}/${warn}% | Bat low: ${low}%`;
    say("ByteOn Stats", msg);
}

// Fast scoped search rows when typing "byteon" or "stats".
search q {
    let ql = q;
    ql.trim();
    ql.to_lower();
    if ql != "byteon" && ql != "stats" && ql.sub_string(0, 7) != "byteon " { return []; }
    let c = clamp_pct(cpu());
    let m = clamp_pct(ram());
    let g = gpu();
    let v = vram();
    let d = net_down();
    let u = net_up();
    let g_s = if g < 0 { "n/a" } else { `${clamp_pct(g)}%` };
    let v_s = if v < 0 { "n/a" } else { `${clamp_pct(v)}%` };
    let line = `CPU ${c}% | RAM ${m}% | GPU ${g_s} | VRAM ${v_s} | ↓${format_speed(d, net_unit)} ↑${format_speed(u, net_unit)}`;
    [
        #{ title: line, subtitle: `ByteOn Stats (${pal_name}) — Enter to copy`, copy: line },
        #{ title: "ByteOn: Battery & Power settings", subtitle: "Open Windows Power & battery", open: "ms-settings:powersleep" },
    ]
}

// Warn once when the battery drops to the low mark while discharging; reset after rising 2% above it.
on battery(level) {
    if !bat_alert { return; }
    if level >= 0 {
        let b = clamp_pct(level);
        if b <= low && !charging() {
            if !load("low_said", false) {
                save("low_said", true);
                say("ByteOn Stats", `Battery is low: ${b}% (threshold ${low}%)`);
            }
        } else if b > low_reset || b == 100 || charging() {
            save("low_said", false);
        }
    }
}
