// name: ByteOn Stats
// author: alimul-avro
// description: Customizable coloured CPU, RAM, GPU, VRAM, internet speed & battery pills for taskbar and Dynamic Island
// permissions: system
//
// ByteOn Stats v2.0 — WinRust mod edition of ByteOn.
// Mod guide: https://github.com/HuhDept/WinRust/blob/main/mods/README.md
//
// Settings metadata for the settings window of the mod store (also editable directly in byteon-stats.ini):
// @setting show_cpu        | Show CPU pill            | bool   |
// @setting show_cpu_temp   | Show CPU temperature     | bool   |
// @setting show_cpu_power  | Show CPU power (W)       | bool   |
// @setting show_ram        | Show RAM pill            | bool   |
// @setting show_gpu        | Show GPU pill            | bool   |
// @setting show_gpu_temp   | Show GPU temperature     | bool   |
// @setting show_gpu_power  | Show GPU power (W)       | bool   |
// @setting show_vram       | Show VRAM pill           | bool   |
// @setting show_mobo       | Show Motherboard pill    | bool   |
// @setting show_mobo_temp  | Show Motherboard temp    | bool   |
// @setting show_mobo_power | Show Motherboard power   | bool   |
// @setting show_sys        | Show Whole System pill   | bool   |
// @setting show_sys_temp   | Show Whole System temp   | bool   |
// @setting show_sys_power  | Show Whole System power  | bool   |
// @setting show_net        | Show Internet Speed pill | bool   |
// @setting show_battery    | Show Battery pill        | bool   |
// @setting cpu_place       | CPU target surface       | enum   | all,bar,mini,open,bar+mini,bar+open,island
// @setting ram_place       | RAM target surface       | enum   | all,bar,mini,open,bar+mini,bar+open,island
// @setting gpu_place       | GPU target surface       | enum   | all,bar,mini,open,bar+mini,bar+open,island
// @setting vram_place      | VRAM target surface      | enum   | all,bar,mini,open,bar+mini,bar+open,island
// @setting mobo_place      | Motherboard surface      | enum   | all,bar,mini,open,bar+mini,bar+open,island
// @setting sys_place       | System target surface    | enum   | all,bar,mini,open,bar+mini,bar+open,island
// @setting net_place       | Net target surface       | enum   | all,bar,mini,open,bar+mini,bar+open,island
// @setting battery_place   | Battery target surface   | enum   | all,bar,mini,open,bar+mini,bar+open,island
// @setting temp_unit       | Temperature unit         | enum   | C,F
// @setting temp_warn_c     | High temp warning (°C)   | int    | 40..115
// @setting power_warn_w    | High power warning (W)   | int    | 5..1500
// @setting view_mode       | Taskbar view mode        | enum   | compact,full,icons
// @setting compact_labels  | Compact short labels     | bool   |
// @setting palette|Color palette|enum|traffic,cyber,ocean,pastel,sunset,nord,dracula,catppuccin,solarized,high_contrast,heat,colorblind,emerald,crimson,gruvbox,tokyo_night,rose_pine,monokai,one_dark,everforest,aura,synthwave,kanagawa,nightfox,ayu,horizon,material,mono,custom
// @setting color_smooth     | Smooth gradient colors   | bool   |
// @setting custom_palette_csv | Custom palette CSV     | text   |
// @setting eco_on_battery   | Eco mode on low battery  | bool   |
// @setting cpu_style        | CPU visual style         | enum   | graph,meter,ring,text
// @setting ram_style        | RAM visual style         | enum   | ring,meter,graph,text
// @setting gpu_style        | GPU visual style         | enum   | graph,meter,ring,text
// @setting gpu_idle_hide    | Hide GPU/VRAM when <2%   | bool   |
// @setting vram_style       | VRAM visual style        | enum   | ring,meter,graph,text
// @setting battery_style    | Battery visual style     | enum   | battery,ring,meter,text
// @setting net_unit         | Network speed unit       | enum   | auto,MB/s,Mb/s,KB/s
// @setting net_min_unit     | Network idle floor unit  | enum   | B/s,KB/s
// @setting net_hide_idle    | Hide Net when idle (<1K) | bool   |
// @setting net_show_zero    | Show zero Net direction  | bool   |
// @setting net_graph        | Network download graph   | bool   |
// @setting trend_window     | Trend arrow window (2-6) | int    | 2..6
// @setting low_threshold    | Low-to-mid % threshold   | int    | 0..100
// @setting mid_threshold    | Mid-to-high % threshold  | int    | 0..100
// @setting warning_percent  | High warning % (!)       | int    | 0..100
// @setting gpu_warn_percent | GPU warning % (!)        | int    | 0..100
// @setting vram_warn_percent| VRAM warning % (!)       | int    | 0..100
// @setting sustained_warn_sec | Sustained alert (sec)  | int    | 0..300
// @setting battery_low      | Low battery % threshold  | int    | 0..100
// @setting battery_critical | Critical battery % alert | int    | 0..50
// @setting charge_limit_alert | Charge limit % alert   | int    | 0..100
// @setting battery_alert    | Battery popup alerts     | bool   |
// @setting net_high_mbps   | High network speed Mb/s  | int    | 1..10000
// @setting net_peak_alert_mbps | Net speed alert Mb/s | int    | 0..10000
// @setting color_low       | Custom low color         | color  |
// @setting color_mid       | Custom mid color         | color  |
// @setting color_high      | Custom high color        | color  |
// @setting color_crit      | Custom critical color    | color  |
// @setting color_net       | Custom network color     | color  |
// @setting color_charge    | Custom charging color    | color  |
// @setting cpu_tint        | Fixed CPU color override | color  |
// @setting ram_tint        | Fixed RAM color override | color  |
// @setting gpu_tint        | Fixed GPU color override | color  |
// @setting vram_tint       | Fixed VRAM color override| color  |
// @setting cpu_graph       | Legacy CPU graph switch  | bool   |
//
// Several settings at once, and the colours shown next to a palette:
// @preset Gamer | show_cpu=true,show_ram=true,show_gpu=true,show_vram=true,show_net=true,show_battery=false,view_mode=icons,compact_labels=true,palette=cyber,color_smooth=true,cpu_style=graph,ram_style=meter,gpu_style=graph,gpu_idle_hide=false,vram_style=ring,net_unit=Mb/s,net_hide_idle=false,sustained_warn_sec=30
// @preset Minimal | show_cpu=true,show_ram=true,show_gpu=false,show_vram=false,show_net=false,show_battery=true,view_mode=compact,compact_labels=true,palette=nord,color_smooth=true,cpu_style=meter,ram_style=meter,battery_low=20,charge_limit_alert=80
// @preset Laptop | show_cpu=true,show_ram=true,show_gpu=true,show_vram=false,show_net=true,show_battery=true,view_mode=icons,compact_labels=true,palette=catppuccin,color_smooth=true,gpu_idle_hide=true,net_hide_idle=true,net_show_zero=false,eco_on_battery=true,battery_low=20,charge_limit_alert=80
// @swatch palette | traffic | #30D158,#FFD60A,#FF9F0A,#FF453A
// @swatch palette | cyber | #00F5D4,#00BBF9,#9B5DE5,#F15BB5
// @swatch palette | ocean | #2EC4B6,#3A86FF,#8338EC,#FF006E
// @swatch palette | pastel | #80ED99,#FFE66D,#FFAD60,#FF6B6B
// @swatch palette | sunset | #FFD166,#F78C6B,#EF476F,#D90429
// @swatch palette | nord | #A3BE8C,#EBCB8B,#D08770,#BF616A
// @swatch palette | dracula | #50FA7B,#F1FA8C,#FFB86C,#FF5555
// @swatch palette | catppuccin | #A6E3A1,#F9E2AF,#FAB387,#F38BA8
// @swatch palette | solarized | #859900,#B58900,#CB4B16,#DC322F
// @swatch palette | high_contrast | #00FF66,#FFFF00,#FF8800,#FF2222
// @swatch palette | heat | #3B82F6,#14B8A6,#FACC15,#EF4444
// @swatch palette | colorblind | #0072B2,#56B4E9,#E69F00,#D55E00
// @swatch palette | emerald | #10B981,#34D399,#FBBF24,#EF4444
// @swatch palette | crimson | #F4A261,#E76F51,#E63946,#9D0208
// @swatch palette | gruvbox | #B8BB26,#FABD2F,#FE8019,#FB4934
// @swatch palette | tokyo_night | #9ECE6A,#E0AF68,#FF9E64,#F7768E
// @swatch palette | rose_pine | #9CCFD8,#F6C177,#EA9A97,#EB6F92
// @swatch palette | monokai | #A6E22E,#E6DB74,#FD971F,#F92672
// @swatch palette | one_dark | #98C379,#E5C07B,#D19A66,#E06C75
// @swatch palette | everforest | #A7C080,#DBBC7F,#E69875,#E67E80
// @swatch palette | aura | #61FFCA,#FFCA85,#FF8F40,#FF6767
// @swatch palette | synthwave | #36F9F6,#FEDE5D,#FF8B39,#FE4450
// @swatch palette | kanagawa | #76946A,#DCA561,#FFA066,#C34043
// @swatch palette | nightfox | #81B29A,#DBC074,#F4A261,#C94F6D
// @swatch palette | ayu | #7FD962,#FFB454,#F29668,#F07178
// @swatch palette | horizon | #27D797,#FAC29A,#F09383,#E95678
// @swatch palette | material | #C3E88D,#FFCB6B,#F78C6C,#F07178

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

fn trend_arrow(hist, win) {
    let w = clamp_int(win, 2, 6);
    if hist.len() < w * 2 { return "→"; }
    let prev = 0;
    let curr = 0;
    let i = 0;
    while i < w {
        prev += hist[hist.len() - w * 2 + i];
        curr += hist[hist.len() - w + i];
        i += 1;
    }
    let diff = (curr - prev) / w;
    if diff >= 5 { "↗" } else if diff <= -5 { "↘" } else { "→" }
}

fn mark(v, warn) {
    if v >= warn { "!" } else { "" }
}

fn hex_val(ch) {
    if ch == "0" { 0 } else if ch == "1" { 1 } else if ch == "2" { 2 } else if ch == "3" { 3 }
    else if ch == "4" { 4 } else if ch == "5" { 5 } else if ch == "6" { 6 } else if ch == "7" { 7 }
    else if ch == "8" { 8 } else if ch == "9" { 9 }
    else if ch == "A" || ch == "a" { 10 } else if ch == "B" || ch == "b" { 11 }
    else if ch == "C" || ch == "c" { 12 } else if ch == "D" || ch == "d" { 13 }
    else if ch == "E" || ch == "e" { 14 } else if ch == "F" || ch == "f" { 15 }
    else { 0 }
}

fn hex_dig(n) {
    let d = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "A", "B", "C", "D", "E", "F"];
    let i = if n < 0 { 0 } else if n > 15 { 15 } else { n };
    d[i]
}

fn hex_byte(n) {
    let v = clamp_int(n, 0, 255);
    hex_dig(v / 16) + hex_dig(v % 16)
}

fn lerp_hex(a, b, pct_t) {
    if a.len() != 7 || b.len() != 7 { return a; }
    let t = clamp_int(pct_t, 0, 100);
    let r1 = hex_val(a.sub_string(1, 1)) * 16 + hex_val(a.sub_string(2, 1));
    let g1 = hex_val(a.sub_string(3, 1)) * 16 + hex_val(a.sub_string(4, 1));
    let b1 = hex_val(a.sub_string(5, 1)) * 16 + hex_val(a.sub_string(6, 1));
    let r2 = hex_val(b.sub_string(1, 1)) * 16 + hex_val(b.sub_string(2, 1));
    let g2 = hex_val(b.sub_string(3, 1)) * 16 + hex_val(b.sub_string(4, 1));
    let b2 = hex_val(b.sub_string(5, 1)) * 16 + hex_val(b.sub_string(6, 1));
    let r = r1 + ((r2 - r1) * t) / 100;
    let g = g1 + ((g2 - g1) * t) / 100;
    let bl = b1 + ((b2 - b1) * t) / 100;
    "#" + hex_byte(r) + hex_byte(g) + hex_byte(bl)
}

fn resolve_palette(name, c_low, c_mid, c_high, c_crit, c_net, c_chg) {
    if name == "mono" { return ["", "", "", "", "", ""]; }
    if name == "custom" { return [c_low, c_mid, c_high, c_crit, c_net, c_chg]; }
    let map = #{
        traffic: ["#30D158", "#FFD60A", "#FF9F0A", "#FF453A", "#38BDF8", "#30D158"],
        cyber: ["#00F5D4", "#00BBF9", "#9B5DE5", "#F15BB5", "#00F5D4", "#00F5D4"],
        ocean: ["#2EC4B6", "#3A86FF", "#8338EC", "#FF006E", "#38BDF8", "#2EC4B6"],
        pastel: ["#80ED99", "#FFE66D", "#FFAD60", "#FF6B6B", "#72EFDD", "#80ED99"],
        sunset: ["#FFD166", "#F78C6B", "#EF476F", "#D90429", "#4CC9F0", "#FFD166"],
        nord: ["#A3BE8C", "#EBCB8B", "#D08770", "#BF616A", "#88C0D0", "#A3BE8C"],
        dracula: ["#50FA7B", "#F1FA8C", "#FFB86C", "#FF5555", "#8BE9FD", "#50FA7B"],
        catppuccin: ["#A6E3A1", "#F9E2AF", "#FAB387", "#F38BA8", "#89DCEB", "#A6E3A1"],
        solarized: ["#859900", "#B58900", "#CB4B16", "#DC322F", "#268BD2", "#859900"],
        high_contrast: ["#00FF66", "#FFFF00", "#FF8800", "#FF2222", "#00E5FF", "#00FF66"],
        heat: ["#3B82F6", "#14B8A6", "#FACC15", "#EF4444", "#38BDF8", "#14B8A6"],
        colorblind: ["#0072B2", "#56B4E9", "#E69F00", "#D55E00", "#56B4E9", "#009E73"],
        emerald: ["#10B981", "#34D399", "#FBBF24", "#EF4444", "#2DD4BF", "#10B981"],
        crimson: ["#F4A261", "#E76F51", "#E63946", "#9D0208", "#F4A261", "#2A9D8F"],
        gruvbox: ["#B8BB26", "#FABD2F", "#FE8019", "#FB4934", "#83A598", "#B8BB26"],
        tokyo_night: ["#9ECE6A", "#E0AF68", "#FF9E64", "#F7768E", "#7DCFFF", "#9ECE6A"],
        rose_pine: ["#9CCFD8", "#F6C177", "#EA9A97", "#EB6F92", "#C4A7E7", "#9CCFD8"],
        monokai: ["#A6E22E", "#E6DB74", "#FD971F", "#F92672", "#66D9EF", "#A6E22E"],
        one_dark: ["#98C379", "#E5C07B", "#D19A66", "#E06C75", "#61AFEF", "#98C379"],
        everforest: ["#A7C080", "#DBBC7F", "#E69875", "#E67E80", "#7FBBB3", "#A7C080"],
        aura: ["#61FFCA", "#FFCA85", "#FF8F40", "#FF6767", "#A277FF", "#61FFCA"],
        synthwave: ["#36F9F6", "#FEDE5D", "#FF8B39", "#FE4450", "#FF7EDB", "#36F9F6"],
        kanagawa: ["#76946A", "#DCA561", "#FFA066", "#C34043", "#7E9CD8", "#76946A"],
        nightfox: ["#81B29A", "#DBC074", "#F4A261", "#C94F6D", "#719CD6", "#81B29A"],
        ayu: ["#7FD962", "#FFB454", "#F29668", "#F07178", "#59C2FF", "#7FD962"],
        horizon: ["#27D797", "#FAC29A", "#F09383", "#E95678", "#25B0BC", "#27D797"],
        material: ["#C3E88D", "#FFCB6B", "#F78C6C", "#F07178", "#89DDFF", "#C3E88D"],
    };
    if name in map { map[name] } else { map["traffic"] }
}

fn usage_color(pct, t_low, t_mid, t_warn, pal, smooth) {
    if pal[0] == "" { return ""; }
    if smooth {
        if pct >= t_warn {
            return pal[3];
        } else if pct >= t_mid {
            let span = if t_warn > t_mid { t_warn - t_mid } else { 1 };
            return lerp_hex(pal[2], pal[3], ((pct - t_mid) * 100) / span);
        } else if pct >= t_low {
            let span = if t_mid > t_low { t_mid - t_low } else { 1 };
            return lerp_hex(pal[1], pal[2], ((pct - t_low) * 100) / span);
        } else {
            let span = if t_low > 0 { t_low } else { 1 };
            return lerp_hex(pal[0], pal[1], (pct * 100) / span);
        }
    }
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

fn format_speed(bps, unit, min_unit) {
    let b = if bps < 0 { 0 } else { bps };
    if min_unit == "KB/s" && b < 1024 { return "0K"; }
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

fn format_gb(mb) {
    if mb <= 0 { return ""; }
    let t10 = (mb * 10 + 512) / 1024;
    `${t10 / 10}.${t10 % 10}`
}

fn format_bytes(b) {
    if b < 0 { return "0B"; }
    if b < 1024 {
        `${b}B`
    } else if b < 1048576 {
        `${b / 1024}K`
    } else if b < 1073741824 {
        let t10 = (b * 10) / 1048576;
        `${t10 / 10}.${t10 % 10}MB`
    } else {
        let t10 = (b * 10) / 1073741824;
        `${t10 / 10}.${t10 % 10}GB`
    }
}

fn format_temp(c, unit, compact) {
    if c < 0 { return ""; }
    let v = if unit == "F" { (c * 9 + 2) / 5 + 32 } else { c };
    if compact { `${v}°` } else { `${v}°${unit}` }
}

fn format_watts(mw) {
    if mw <= 0 { return ""; }
    let t10 = (mw + 50) / 100;
    if t10 < 1000 { `${t10 / 10}.${t10 % 10}W` } else { `${(mw + 500) / 1000}W` }
}

fn temp_pct(c, warn_c) {
    if c < 0 { return 0; }
    let span = if warn_c > 30 { warn_c - 30 } else { 50 };
    clamp_pct(((c - 30) * 100) / span)
}

fn power_pct(mw, warn_w) {
    if mw <= 0 { return 0; }
    let max_mw = if warn_w > 0 { warn_w * 1000 } else { 65000 };
    clamp_pct((mw * 100) / max_mw)
}

fn format_uptime(secs) {
    if secs <= 0 { return "n/a"; }
    let d = secs / 86400;
    let h = (secs % 86400) / 3600;
    let m = (secs % 3600) / 60;
    if d > 0 { `${d}d ${h}h ${m}m` } else if h > 0 { `${h}h ${m}m` } else { `${m}m` }
}

fn adapt_light(col) {
    if col.len() != 7 || theme_dark() { return col; }
    lerp_hex(col, "#18181B", 24)
}

fn draw_pill(parts, col, place) {
    let m = if col == "" {
        #{ draw: parts }
    } else {
        #{ draw: parts, color: adapt_light(col) }
    };
    if place != "all" { m.show = place; }
    m
}

fn stat_pill(style, view_mode, val, hist, label, col, place) {
    let parts = [];
    if view_mode == "icons" {
        if style == "graph" || style == "meter" {
            parts.push(#{ meter: val });
        } else {
            parts.push(#{ ring: val });
        }
        parts.push(label);
        return draw_pill(parts, col, place);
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
    draw_pill(parts, col, place)
}

// --- User settings (editable via Mod Store gear UI or byteon-stats.ini) ---
let show_cpu = safe_bool(setting("show_cpu", true), true);
let show_cpu_temp = safe_bool(setting("show_cpu_temp", true), true);
let show_cpu_power = safe_bool(setting("show_cpu_power", true), true);
let show_ram = safe_bool(setting("show_ram", true), true);
let show_gpu = safe_bool(setting("show_gpu", true), true);
let show_gpu_temp = safe_bool(setting("show_gpu_temp", true), true);
let show_gpu_power = safe_bool(setting("show_gpu_power", true), true);
let show_vram = safe_bool(setting("show_vram", true), true);
let show_mobo = safe_bool(setting("show_mobo", true), true);
let show_mobo_temp = safe_bool(setting("show_mobo_temp", true), true);
let show_mobo_power = safe_bool(setting("show_mobo_power", true), true);
let show_sys = safe_bool(setting("show_sys", true), true);
let show_sys_temp = safe_bool(setting("show_sys_temp", true), true);
let show_sys_power = safe_bool(setting("show_sys_power", true), true);
let show_net = safe_bool(setting("show_net", true), true);
let show_battery = safe_bool(setting("show_battery", true), true);
let places = ["all", "bar", "mini", "open", "bar+mini", "bar+open", "island"];
let cpu_place = safe_choice(setting("cpu_place", "all"), places, "all");
let ram_place = safe_choice(setting("ram_place", "all"), places, "all");
let gpu_place = safe_choice(setting("gpu_place", "all"), places, "all");
let vram_place = safe_choice(setting("vram_place", "all"), places, "all");
let mobo_place = safe_choice(setting("mobo_place", "all"), places, "all");
let sys_place = safe_choice(setting("sys_place", "all"), places, "all");
let net_place = safe_choice(setting("net_place", "all"), places, "all");
let bat_place = safe_choice(setting("battery_place", "all"), places, "all");
let temp_unit = safe_choice(setting("temp_unit", "C"), ["C", "F"], "C");
let temp_warn_c = safe_int(setting("temp_warn_c", 80), 80, 40, 115);
let power_warn_w = safe_int(setting("power_warn_w", 65), 65, 5, 1500);

let view_modes = ["compact", "full", "icons"];
let view_mode = safe_choice(setting("view_mode", "compact"), view_modes, "compact");
let compact_opt = safe_bool(setting("compact_labels", true), true);
let compact = compact_opt || view_mode != "full";

let styles = ["graph", "meter", "ring", "text"];
let bat_styles = ["battery", "ring", "meter", "text"];
let units = ["auto", "MB/s", "Mb/s", "KB/s"];
let min_units = ["B/s", "KB/s"];
let palettes = [
    "traffic", "cyber", "ocean", "pastel", "sunset", "nord",
    "dracula", "catppuccin", "solarized", "high_contrast", "heat", "colorblind",
    "emerald", "crimson", "gruvbox", "tokyo_night", "rose_pine",
    "monokai", "one_dark", "everforest", "aura", "synthwave",
    "kanagawa", "nightfox", "ayu", "horizon", "material", "mono", "custom",
];
let color_smooth = safe_bool(setting("color_smooth", true), true);

let legacy_graph = safe_bool(setting("cpu_graph", true), true);
let cpu_style_raw = safe_choice(setting("cpu_style", "graph"), styles, "graph");
let cpu_style = if !legacy_graph && cpu_style_raw == "graph" { "text" } else { cpu_style_raw };
let ram_style = safe_choice(setting("ram_style", "ring"), styles, "ring");
let gpu_style = safe_choice(setting("gpu_style", "graph"), styles, "graph");
let gpu_idle_hide = safe_bool(setting("gpu_idle_hide", false), false);
let vram_style = safe_choice(setting("vram_style", "ring"), styles, "ring");
let bat_style = safe_choice(setting("battery_style", "battery"), bat_styles, "battery");
let net_unit = safe_choice(setting("net_unit", "auto"), units, "auto");
let net_min_unit = safe_choice(setting("net_min_unit", "B/s"), min_units, "B/s");
let net_hide_idle = safe_bool(setting("net_hide_idle", false), false);
let net_show_zero = safe_bool(setting("net_show_zero", true), true);
let net_graph = safe_bool(setting("net_graph", false), false);
let trend_win = safe_int(setting("trend_window", 2), 2, 2, 6);

let warn = safe_int(setting("warning_percent", 85), 85, 0, 100);
let gpu_warn = safe_int(setting("gpu_warn_percent", warn), warn, 0, 100);
let vram_warn = safe_int(setting("vram_warn_percent", gpu_warn), gpu_warn, 0, 100);
let sustained_sec = safe_int(setting("sustained_warn_sec", 0), 0, 0, 300);
let mid_t = safe_int(setting("mid_threshold", 75), 75, 0, warn);
let low_t = safe_int(setting("low_threshold", 50), 50, 0, mid_t);
let low = safe_int(setting("battery_low", 15), 15, 0, 100);
let bat_crit = safe_int(setting("battery_critical", 5), 5, 0, low);
let charge_limit = safe_int(setting("charge_limit_alert", 0), 0, 0, 100);
let low_reset = clamp_pct(low + 2);
let bat_alert = safe_bool(setting("battery_alert", true), true);
let net_high = safe_int(setting("net_high_mbps", 50), 50, 1, 10000);
let net_peak_alert = safe_int(setting("net_peak_alert_mbps", 0), 0, 0, 10000);
let eco_on_battery = safe_bool(setting("eco_on_battery", false), false);

let pal_name = safe_choice(setting("palette", "traffic"), palettes, "traffic");
let c_low = safe_color(setting("color_low", "#30D158"), "#30D158");
let c_mid = safe_color(setting("color_mid", "#FFD60A"), "#FFD60A");
let c_high = safe_color(setting("color_high", "#FF9F0A"), "#FF9F0A");
let c_crit = safe_color(setting("color_crit", "#FF453A"), "#FF453A");
let c_net = safe_color(setting("color_net", "#38BDF8"), "#38BDF8");
let c_chg = safe_color(setting("color_charge", "#30D158"), "#30D158");
let cpu_tint = safe_color(setting("cpu_tint", ""), "");
let ram_tint = safe_color(setting("ram_tint", ""), "");
let gpu_tint = safe_color(setting("gpu_tint", ""), "");
let vram_tint = safe_color(setting("vram_tint", ""), "");
let custom_csv = setting("custom_palette_csv", "");
if type_of(custom_csv) == "string" {
    let cs = custom_csv;
    cs.trim();
    if cs != "" {
        let parts = cs.split(",");
        if parts.len() >= 4 {
            c_low = safe_color(parts[0], c_low);
            c_mid = safe_color(parts[1], c_mid);
            c_high = safe_color(parts[2], c_high);
            c_crit = safe_color(parts[3], c_crit);
            if parts.len() >= 5 { c_net = safe_color(parts[4], c_net); }
            if parts.len() >= 6 { c_chg = safe_color(parts[5], c_chg); }
        }
    }
}
let pal = resolve_palette(pal_name, c_low, c_mid, c_high, c_crit, c_net, c_chg);

// History buffers (12 samples, oldest first) and in-memory session peaks.
let cpu_hist = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
let ram_hist = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
let gpu_hist = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
let vram_hist = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
let net_hist = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
let peak_cpu = 0;
let peak_ram = 0;
let peak_gpu = 0;
let peak_vram = 0;
let peak_down = 0;
let peak_up = 0;
let sum_cpu = 0;
let cnt_cpu = 0;
let sum_ram = 0;
let cnt_ram = 0;
let sum_gpu = 0;
let cnt_gpu = 0;
let sum_vram = 0;
let cnt_vram = 0;
let net_idle_ticks = 0;
let cpu_hot_ticks = 0;
let gpu_hot_ticks = 0;

// Pill 1: CPU
widget "ByteOn CPU" 2.sec {
    if !show_cpu { return ""; }
    let c = clamp_pct(cpu());
    if c > peak_cpu { peak_cpu = c; }
    sum_cpu += c;
    cnt_cpu += 1;
    if sustained_sec > 0 {
        if c >= warn {
            cpu_hot_ticks += 2;
            if cpu_hot_ticks >= sustained_sec && !load("cpu_hot_said", false) {
                save("cpu_hot_said", true);
                say("ByteOn Stats", `Sustained high CPU: ${c}% for ${sustained_sec}s`);
            }
        } else {
            cpu_hot_ticks = 0;
            save("cpu_hot_said", false);
        }
    }
    let b_eco = eco_on_battery && battery() >= 0 && battery() <= low && !charging();
    if cpu_style == "graph" && !b_eco {
        cpu_hist.shift();
        cpu_hist.push(c);
    }
    let ct = if show_cpu_temp { format_temp(cpu_temp(), temp_unit, compact) } else { "" };
    let cp = if show_cpu_power { format_watts(cpu_power_mw()) } else { "" };
    let extra = (if ct != "" { ` ${ct}` } else { "" }) + (if cp != "" { ` ${cp}` } else { "" });
    let lbl = if view_mode == "icons" {
        `${c}%${mark(c, warn)}${extra}`
    } else if compact {
        `C${c}%${mark(c, warn)}${extra}`
    } else {
        `CPU ${c}%${mark(c, warn)}${extra}`
    };
    let col = if cpu_tint != "" { cpu_tint } else { usage_color(c, low_t, mid_t, warn, pal, color_smooth) };
    stat_pill(cpu_style, view_mode, c, cpu_hist, lbl, col, cpu_place)
}

// Pill 2: RAM
widget "ByteOn RAM" 5.sec {
    if !show_ram { return ""; }
    let m = clamp_pct(ram());
    if m > peak_ram { peak_ram = m; }
    sum_ram += m;
    cnt_ram += 1;
    if ram_style == "graph" {
        ram_hist.shift();
        ram_hist.push(m);
    }
    let lbl = if view_mode == "icons" { `${m}%${mark(m, warn)}` } else if compact { `R${m}%${mark(m, warn)}` } else { `RAM ${m}%${mark(m, warn)}` };
    let col = if ram_tint != "" { ram_tint } else { usage_color(m, low_t, mid_t, warn, pal, color_smooth) };
    stat_pill(ram_style, view_mode, m, ram_hist, lbl, col, ram_place)
}

// Pill 3: GPU
widget "ByteOn GPU" 2.sec {
    if !show_gpu { return ""; }
    let g = gpu();
    if g < 0 { return ""; }
    let g = clamp_pct(g);
    if gpu_idle_hide && g < 2 { return ""; }
    if g > peak_gpu { peak_gpu = g; }
    sum_gpu += g;
    cnt_gpu += 1;
    if sustained_sec > 0 {
        if g >= gpu_warn {
            gpu_hot_ticks += 2;
            if gpu_hot_ticks >= sustained_sec && !load("gpu_hot_said", false) {
                save("gpu_hot_said", true);
                say("ByteOn Stats", `Sustained high GPU: ${g}% for ${sustained_sec}s`);
            }
        } else {
            gpu_hot_ticks = 0;
            save("gpu_hot_said", false);
        }
    }
    if gpu_style == "graph" {
        gpu_hist.shift();
        gpu_hist.push(g);
    }
    let gt = if show_gpu_temp { format_temp(gpu_temp(), temp_unit, compact) } else { "" };
    let gp_w = if show_gpu_power { format_watts(gpu_power_mw()) } else { "" };
    let extra = (if gt != "" { ` ${gt}` } else { "" }) + (if gp_w != "" { ` ${gp_w}` } else { "" });
    let lbl = if view_mode == "icons" {
        `${g}%${mark(g, gpu_warn)}${extra}`
    } else if compact {
        `G${g}%${mark(g, gpu_warn)}${extra}`
    } else {
        `GPU ${g}%${mark(g, gpu_warn)}${extra}`
    };
    let col = if gpu_tint != "" { gpu_tint } else { usage_color(g, low_t, mid_t, gpu_warn, pal, color_smooth) };
    stat_pill(gpu_style, view_mode, g, gpu_hist, lbl, col, gpu_place)
}

// Pill 4: VRAM
widget "ByteOn VRAM" 3.sec {
    if !show_vram { return ""; }
    let v = vram();
    if v < 0 { return ""; }
    let v = clamp_pct(v);
    if gpu_idle_hide && v < 2 { return ""; }
    if v > peak_vram { peak_vram = v; }
    sum_vram += v;
    cnt_vram += 1;
    if vram_style == "graph" {
        vram_hist.shift();
        vram_hist.push(v);
    }
    let lbl = if view_mode == "icons" {
        `${v}%${mark(v, vram_warn)}`
    } else if compact {
        `V${v}%${mark(v, vram_warn)}`
    } else {
        `VRAM ${v}%${mark(v, vram_warn)}`
    };
    let col = if vram_tint != "" { vram_tint } else { usage_color(v, low_t, mid_t, vram_warn, pal, color_smooth) };
    stat_pill(vram_style, view_mode, v, vram_hist, lbl, col, vram_place)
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
    if net_peak_alert > 0 {
        let alert_bps = net_peak_alert * 125000;
        if d >= alert_bps {
            if !load("net_peak_said", false) {
                save("net_peak_said", true);
                say("ByteOn Stats", `Fast download: ${format_speed(d, "Mb/s", "B/s")}`);
            }
        } else if d < (alert_bps * 9) / 10 {
            save("net_peak_said", false);
        }
    }
    if net_graph {
        let hi_bps = net_high * 125000;
        let pct_n = if hi_bps > 0 { clamp_pct((d * 100) / hi_bps) } else { 0 };
        net_hist.shift();
        net_hist.push(pct_n);
    }
    if d + u < 1024 {
        net_idle_ticks += 1;
    } else {
        net_idle_ticks = 0;
    }
    if net_hide_idle && net_idle_ticks >= 5 { return ""; }
    let col = net_color(d, u, net_high, pal);
    let d_col = net_color(d, 0, net_high, pal);
    let u_col = net_color(0, u, net_high, pal);
    let ds = format_speed(d, net_unit, net_min_unit);
    let us = format_speed(u, net_unit, net_min_unit);
    let parts = if net_graph {
        [#{ graph: net_hist }, `↓${ds}`]
    } else if view_mode == "icons" {
        if d_col == "" { [#{ icon: "down" }, ds] } else { [#{ icon: "down", color: d_col }, ds] }
    } else if compact {
        if !net_show_zero && u < 1024 && d >= 1024 {
            [`↓${ds}`]
        } else if !net_show_zero && d < 1024 && u >= 1024 {
            [`↑${us}`]
        } else {
            [`↓${ds} ↑${us}`]
        }
    } else {
        if !net_show_zero && u < 1024 && d >= 1024 {
            if d_col == "" { [#{ icon: "down" }, ds] } else { [#{ icon: "down", color: d_col }, ds] }
        } else if !net_show_zero && d < 1024 && u >= 1024 {
            if u_col == "" { [#{ icon: "up" }, us] } else { [#{ icon: "up", color: u_col }, us] }
        } else if d_col == "" {
            [#{ icon: "down" }, ds, #{ icon: "up" }, us]
        } else {
            [#{ icon: "down", color: d_col }, ds, #{ icon: "up", color: u_col }, us]
        }
    };
    draw_pill(parts, col, net_place)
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
    draw_pill(parts, col, bat_place)
}

// Pill 7: Motherboard temp & power
widget "ByteOn Mobo" 3.sec {
    if !show_mobo || (!show_mobo_temp && !show_mobo_power) { return ""; }
    let mt = if show_mobo_temp { mobo_temp() } else { -1 };
    let mp = if show_mobo_power { mobo_power_mw() } else { -1 };
    let ts = format_temp(mt, temp_unit, compact);
    let ps = format_watts(mp);
    if ts == "" && ps == "" { return ""; }
    let hot = if mt >= temp_warn_c { "!" } else { "" };
    let body = if ts != "" && ps != "" { `${ts}${hot} ${ps}` } else if ts != "" { `${ts}${hot}` } else { ps };
    let lbl = if view_mode == "icons" { body } else if compact { `MB ${body}` } else { `Mobo ${body}` };
    let score = if mt >= 0 { temp_pct(mt, temp_warn_c) } else { power_pct(mp, power_warn_w) };
    let col = usage_color(score, low_t, mid_t, warn, pal, color_smooth);
    draw_pill([lbl], col, mobo_place)
}

// Pill 8: Whole System temp & power
widget "ByteOn System" 3.sec {
    if !show_sys || (!show_sys_temp && !show_sys_power) { return ""; }
    let st = if show_sys_temp { sys_temp() } else { -1 };
    let sp = if show_sys_power { sys_power_mw() } else { -1 };
    let ts = format_temp(st, temp_unit, compact);
    let ps = format_watts(sp);
    if ts == "" && ps == "" { return ""; }
    let hot = if st >= temp_warn_c { "!" } else { "" };
    let body = if ts != "" && ps != "" { `${ts}${hot} ${ps}` } else if ts != "" { `${ts}${hot}` } else { ps };
    let lbl = if view_mode == "icons" { body } else if compact { `SYS ${body}` } else { `Sys ${body}` };
    let score = if sp > 0 && st >= 0 {
        let tp = temp_pct(st, temp_warn_c);
        let pp = power_pct(sp, power_warn_w);
        if tp > pp { tp } else { pp }
    } else if st >= 0 {
        temp_pct(st, temp_warn_c)
    } else {
        power_pct(sp, power_warn_w)
    };
    let col = usage_color(score, low_t, mid_t, warn, pal, color_smooth);
    draw_pill([lbl], col, sys_place)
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
    let ru = ram_used_mb();
    let rt = ram_total_mb();
    let vu = vram_used_mb();
    let vt = vram_total_mb();
    let gn = gpu_name();
    let rx_tot = net_total_rx();
    let tx_tot = net_total_tx();
    let up_s = format_uptime(uptime_secs());
    let dsk = disk_busy();
    let ctmp = cpu_temp();
    let cpwr = cpu_power_mw();
    let gtmp = gpu_temp();
    let gpwr = gpu_power_mw();
    let mtmp = mobo_temp();
    let mpwr = mobo_power_mw();
    let stmp = sys_temp();
    let spwr = sys_power_mw();
    let eta = battery_eta_mins();
    let nic = net_adapter();
    let lnk = net_link_speed_mbps();
    if c > peak_cpu { peak_cpu = c; }
    if m > peak_ram { peak_ram = m; }
    if g >= 0 && g > peak_gpu { peak_gpu = clamp_pct(g); }
    if v >= 0 && v > peak_vram { peak_vram = clamp_pct(v); }
    if d > peak_down { peak_down = d; }
    if u > peak_up { peak_up = u; }
    let avg_c = if cnt_cpu > 0 { sum_cpu / cnt_cpu } else { c };
    let avg_m = if cnt_ram > 0 { sum_ram / cnt_ram } else { m };
    let ram_gb = if rt > 0 { ` [${format_gb(ru)}/${format_gb(rt)} GB]` } else { "" };
    let gpu_tag = if gn != "" { ` [${gn}]` } else { "" };
    let ctmp_s = if ctmp >= 0 { ` ${format_temp(ctmp, temp_unit, false)}` } else { "" };
    let cpwr_s = if cpwr > 0 { ` ${format_watts(cpwr)}` } else { "" };
    let gtmp_s = if gtmp >= 0 { ` ${format_temp(gtmp, temp_unit, false)}` } else { "" };
    let gpwr_s = if gpwr > 0 { ` ${format_watts(gpwr)}` } else { "" };
    let mobo_s = if mtmp >= 0 && mpwr > 0 {
        `${format_temp(mtmp, temp_unit, false)} ${format_watts(mpwr)}`
    } else if mtmp >= 0 {
        format_temp(mtmp, temp_unit, false)
    } else if mpwr > 0 {
        format_watts(mpwr)
    } else {
        "n/a"
    };
    let sys_s = if stmp >= 0 && spwr > 0 {
        `${format_temp(stmp, temp_unit, false)} ${format_watts(spwr)}`
    } else if stmp >= 0 {
        format_temp(stmp, temp_unit, false)
    } else if spwr > 0 {
        format_watts(spwr)
    } else {
        "n/a"
    };
    let vram_gb = if vt > 0 { ` [${format_gb(vu)}/${format_gb(vt)} GB]` } else { "" };
    let g_txt = if g < 0 {
        "n/a"
    } else {
        let gp = clamp_pct(g);
        let avg_g = if cnt_gpu > 0 { sum_gpu / cnt_gpu } else { gp };
        `${gp}%${mark(gp, gpu_warn)}${gtmp_s}${gpwr_s}${gpu_tag} (avg ${avg_g}% / peak ${peak_gpu}%)`
    };
    let v_txt = if v < 0 {
        "n/a"
    } else {
        let vp = clamp_pct(v);
        let avg_v = if cnt_vram > 0 { sum_vram / cnt_vram } else { vp };
        `${vp}%${mark(vp, vram_warn)}${vram_gb} (avg ${avg_v}% / peak ${peak_vram}%)`
    };
    let eta_s = if eta > 0 { ` ETA ${eta / 60}h ${eta % 60}m` } else { "" };
    let b_txt = if b < 0 {
        "no battery"
    } else {
        let bp = clamp_pct(b);
        if chg { `${bp}% (charging)` } else if bp <= bat_crit { `${bp}% CRIT${eta_s}` } else if bp <= low { `${bp}% LOW${eta_s}` } else { `${bp}%${eta_s}` }
    };
    let d_s = format_speed(d, net_unit, net_min_unit);
    let u_s = format_speed(u, net_unit, net_min_unit);
    let pd_s = format_speed(peak_down, net_unit, net_min_unit);
    let pu_s = format_speed(peak_up, net_unit, net_min_unit);
    let nic_s = if nic != "" && lnk > 0 { ` [${nic} ${lnk} Mb/s]` } else if nic != "" { ` [${nic}]` } else { "" };
    let ses_s = if rx_tot + tx_tot > 0 { ` | ses ↓${format_bytes(rx_tot)} ↑${format_bytes(tx_tot)}` } else { "" };
    let dsk_s = if dsk >= 0 { ` | Disk ${clamp_pct(dsk)}%` } else { "" };
    let net_txt = `↓${d_s} ↑${u_s}${nic_s} (peak ↓${pd_s} ↑${pu_s})${ses_s}`;
    let msg = `CPU ${c}%${mark(c, warn)} ${trend_arrow(cpu_hist, trend_win)}${ctmp_s}${cpwr_s} (avg ${avg_c}% / peak ${peak_cpu}%)\n` +
        `RAM ${m}%${mark(m, warn)} ${trend_arrow(ram_hist, trend_win)}${ram_gb} (avg ${avg_m}% / peak ${peak_ram}%)\n` +
        `GPU ${g_txt}\n` +
        `VRAM ${v_txt}\n` +
        `Mobo ${mobo_s} | System ${sys_s}\n` +
        `Net ${net_txt}\n` +
        `Battery ${b_txt}${dsk_s} | Uptime ${up_s}\n` +
        `Palette: ${pal_name} | Thresholds: ${low_t}/${mid_t}/${warn}% | Temp/Power warn: ${temp_warn_c}°C/${power_warn_w}W`;
    say("ByteOn Stats", msg);
}

command "ByteOn: copy markdown" {
    let c = clamp_pct(cpu());
    let m = clamp_pct(ram());
    let g = gpu();
    let v = vram();
    let d = net_down();
    let u = net_up();
    let ct = format_temp(cpu_temp(), temp_unit, false);
    let cp = format_watts(cpu_power_mw());
    let gt = format_temp(gpu_temp(), temp_unit, false);
    let gp = format_watts(gpu_power_mw());
    let mt = format_temp(mobo_temp(), temp_unit, false);
    let mp = format_watts(mobo_power_mw());
    let st = format_temp(sys_temp(), temp_unit, false);
    let sp = format_watts(sys_power_mw());
    let gs = if g < 0 { "n/a" } else { `${clamp_pct(g)}%` };
    let vs = if v < 0 { "n/a" } else { `${clamp_pct(v)}%` };
    let mb_s = if mt != "" && mp != "" { `${mt} ${mp}` } else if mt != "" { mt } else if mp != "" { mp } else { "n/a" };
    let sy_s = if st != "" && sp != "" { `${st} ${sp}` } else if st != "" { st } else if sp != "" { sp } else { "n/a" };
    let md = `| Metric | Current | Peak |\n| --- | --- | --- |\n` +
        `| CPU | ${c}%${if ct != "" { ` ${ct}` } else { "" }}${if cp != "" { ` ${cp}` } else { "" }} | ${peak_cpu}% |\n` +
        `| RAM | ${m}% | ${peak_ram}% |\n` +
        `| GPU | ${gs}${if gt != "" { ` ${gt}` } else { "" }}${if gp != "" { ` ${gp}` } else { "" }} | ${peak_gpu}% |\n` +
        `| VRAM | ${vs} | ${peak_vram}% |\n` +
        `| Motherboard | ${mb_s} | - |\n` +
        `| System | ${sy_s} | - |\n` +
        `| Net ↓/↑ | ${format_speed(d, net_unit, net_min_unit)} / ${format_speed(u, net_unit, net_min_unit)} | ` +
        `${format_speed(peak_down, net_unit, net_min_unit)} / ${format_speed(peak_up, net_unit, net_min_unit)} |`;
    say("ByteOn Markdown", md);
}

command "ByteOn: presets" {
    let msg = "Ready-made presets in ByteOn-WinRust/presets/:\n" +
        "- gamer.ini: GPU/VRAM/CPU/Net, cyber gradient, Mb/s\n" +
        "- minimal.ini: CPU/RAM/Battery, compact nord\n" +
        "- laptop.ini: eco battery care, hide idle GPU/Net, catppuccin\n" +
        "Copy any preset to %APPDATA%\\WinRust\\mods\\settings\\byteon-stats.ini";
    say("ByteOn Presets", msg);
}

command "ByteOn: reset net" {
    peak_down = 0;
    peak_up = 0;
    net_hist = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    say("ByteOn Stats", "Network peaks and sparkline history reset.");
}

command "ByteOn: reset peaks" {
    peak_cpu = 0;
    peak_ram = 0;
    peak_gpu = 0;
    peak_vram = 0;
    peak_down = 0;
    peak_up = 0;
    sum_cpu = 0;
    cnt_cpu = 0;
    sum_ram = 0;
    cnt_ram = 0;
    sum_gpu = 0;
    cnt_gpu = 0;
    sum_vram = 0;
    cnt_vram = 0;
    say("ByteOn Stats", "Session peaks and rolling averages reset to 0.");
}

// Fast scoped search rows when typing "byteon", "stats", or exact hardware keywords.
search q {
    let ql = q;
    ql.trim();
    ql.to_lower();
    let is_byteon = ql == "byteon" || ql == "stats" || ql.sub_string(0, 7) == "byteon ";
    let is_kw = ql == "cpu" || ql == "ram" || ql == "gpu" || ql == "vram"
        || ql == "net" || ql == "speed" || ql == "bat"
        || ql == "temp" || ql == "power" || ql == "mobo" || ql == "sys";
    if !is_byteon && !is_kw { return []; }
    let c = clamp_pct(cpu());
    let m = clamp_pct(ram());
    let g = gpu();
    let v = vram();
    let d = net_down();
    let u = net_up();
    let sp = format_watts(sys_power_mw());
    let st = format_temp(sys_temp(), temp_unit, false);
    let g_s = if g < 0 { "n/a" } else { `${clamp_pct(g)}%` };
    let v_s = if v < 0 { "n/a" } else { `${clamp_pct(v)}%` };
    let p_tag = (if st != "" { ` | ${st}` } else { "" }) + (if sp != "" { ` | ${sp}` } else { "" });
    let dn = format_speed(d, net_unit, net_min_unit);
    let up = format_speed(u, net_unit, net_min_unit);
    let line = `CPU ${c}% | RAM ${m}% | GPU ${g_s} | VRAM ${v_s}${p_tag} | ↓${dn} ↑${up}`;
    if is_kw {
        return [#{ title: line, subtitle: `ByteOn Stats (${pal_name}) — Enter to copy`, copy: line }];
    }
    [
        #{ title: line, subtitle: `ByteOn Stats (${pal_name}) — Enter to copy`, copy: line },
        #{ title: "ByteOn: Graphics settings", subtitle: "Open Windows Graphics & GPU settings", open: "ms-settings:display" },
        #{ title: "ByteOn: Network status", subtitle: "Open Windows Network & internet", open: "ms-settings:network-status" },
        #{ title: "ByteOn: Battery & Power settings", subtitle: "Open Windows Power & battery", open: "ms-settings:powersleep" },
    ]
}

// Warn once when battery hits low, critical, or charge-limit marks; reset with 2% hysteresis.
on battery(level) {
    if !bat_alert { return; }
    if level >= 0 {
        let b = clamp_pct(level);
        let chg = charging();
        if charge_limit > 0 && chg && b >= charge_limit {
            if !load("chg_lim_said", false) {
                save("chg_lim_said", true);
                say("ByteOn Stats", `Charge limit reached: ${b}% (unplug to preserve battery health)`);
            }
        } else if !chg || b < charge_limit - 2 {
            save("chg_lim_said", false);
        }
        if b <= bat_crit && !chg {
            if !load("crit_said", false) {
                save("crit_said", true);
                say("ByteOn Stats", `CRITICAL battery: ${b}% (plug in charger now!)`);
            }
        } else if b > clamp_pct(bat_crit + 2) || chg {
            save("crit_said", false);
        }
        if b <= low && !chg {
            if !load("low_said", false) {
                save("low_said", true);
                say("ByteOn Stats", `Battery is low: ${b}% (threshold ${low}%)`);
            }
        } else if b > low_reset || b == 100 || chg {
            save("low_said", false);
        }
    }
}
