use super::*;

/// `5.min` and friends: seconds.
/// A century: a longer interval does not fit the clock, and adding it would panic.
const LONGEST: f64 = 100.0 * 365.0 * 86400.0;

fn secs(x: &Dynamic) -> Option<f64> {
    x.as_int().map(|i| i as f64).or_else(|_| x.as_float()).ok()
}

pub(super) fn engine(host: Arc<dyn Host>, ctx: Ctx, perms: Perms, reg: Option<Arc<Mutex<Reg>>>) -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(2_000_000);
    e.set_max_call_levels(48);
    e.set_max_expr_depths(64, 32);
    e.set_max_string_size(1 << 20);
    e.set_max_array_size(100_000);
    e.set_max_map_size(100_000);
    e.disable_symbol("eval");
    // Override Rhai's built-in parse_json, which evaluates input as Rhai code when `metadata` is off.
    e.register_fn("parse_json", |s: &str| -> Res<Dynamic> { json::parse(s).map_err(|err| format!("parse_json: {err}").into()) });
    // Override Rhai's built-in sleep(i64)/sleep(f64): it is a CorePackage function (not a keyword), blocks threads, and panics on huge floats.
    e.register_fn("sleep", |_: i64| -> Res<()> { Err("sleep is disabled".into()) });
    e.register_fn("sleep", |_: f64| -> Res<()> { Err("sleep is disabled".into()) });
    {
        let c = ctx.clone();
        e.on_print(move |s| c.log(s));
        let c = ctx.clone();
        e.on_debug(move |s, _, _| c.log(s));
    }
    let p = Arc::new(perms);

    // time units: 5.min, 30.sec, 2.hours
    for (n, m) in [("sec", 1i64), ("secs", 1), ("min", 60), ("mins", 60), ("hour", 3600), ("hours", 3600)] {
        e.register_get(n, move |x: &mut i64| *x * m);
        e.register_get(n, move |x: &mut f64| *x * m as f64);
    }

    // always allowed (web URLs also require net:<host> when the mod holds sensitive permissions)
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("open", move |t: &str| -> bool {
        let ok = may_open_for(t, &pp);
        if ok {
            h.open(t.trim());
        }
        ok
    });
    let h = host.clone();
    e.register_fn("say", move |text: &str| h.say("WinRust", text));
    let h = host.clone();
    e.register_fn("say", move |title: &str, text: &str| h.say(title, text));
    let h = host.clone();
    e.register_fn("now", move || h.now());
    let h = host.clone();
    e.register_fn("time", move || h.now().get(11..16).unwrap_or("").to_string());
    let h = host.clone();
    e.register_fn("today", move || h.now().get(..10).unwrap_or("").to_string());
    // settings the user edits (the store's gear opens the file) and the mod's own memory
    {
        let c = ctx.clone();
        e.register_fn("setting", move |key: &str, default: Dynamic| -> Res<Dynamic> {
            let f = c.settings_file();
            let mut kv = kv_read(&f);
            match kv.iter().find(|(k, _)| k == key) {
                Some((_, v)) => Ok(value_of(v.clone(), default)),
                None => {
                    let d = text_of(&default).ok_or("setting: value is nested too deep")?;
                    kv.push((key.to_string(), d.clone()));
                    kv_write(&f, &kv, &format!("# {}: change the values, the mod reads them the next time it uses them\n", c.name));
                    Ok(value_of(d, default))
                }
            }
        });
        // setting("n", 5) was text once: a mod may still convert it
        e.register_fn("parse_int", |n: i64| n);
        e.register_fn("parse_float", |n: f64| n);
        e.register_fn("parse_float", |n: i64| n as f64);
        let c = ctx.clone();
        e.register_fn("save", move |key: &str, value: Dynamic| -> Res<()> {
            let text = text_of(&value).ok_or("save: value is nested too deep")?;
            let f = c.file("data", "txt");
            let mut kv = kv_read(&f);
            kv.retain(|(k, _)| k != key);
            kv.push((key.to_string(), escape(&text)));
            kv_write(&f, &kv, "");
            Ok(())
        });
        let c = ctx.clone();
        e.register_fn("load", move |key: &str, default: Dynamic| -> Dynamic {
            match kv_read(&c.file("data", "txt")).into_iter().find(|(k, _)| k == key) {
                Some((_, v)) => value_of(unescape(&v), default),
                None => default,
            }
        });
    }

    // clipboard
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("copy", move |t: &str| -> Res<()> {
        need(pp.clipboard, "clipboard")?;
        h.copy(t);
        Ok(())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("paste", move || -> Res<String> {
        need(pp.clipboard, "clipboard")?;
        Ok(h.paste())
    });

    // windows
    e.register_type_with_name::<Win>("Window");
    e.register_get("title", |w: &mut Win| w.title.clone());
    e.register_get("app", |w: &mut Win| w.app.clone());
    e.register_get("pid", |w: &mut Win| w.pid);
    e.register_fn("to_string", |w: &mut Win| format!("{} ({})", w.title, w.app));
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("windows", move || -> Res<Array> {
        need(pp.windows, "windows")?;
        Ok(h.windows().into_iter().map(Dynamic::from).collect())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("active", move || -> Res<Dynamic> {
        need(pp.windows, "windows")?;
        Ok(h.active().map_or(Dynamic::UNIT, Dynamic::from))
    });
    for op in ["focus", "close", "minimize", "maximize", "restore"] {
        let (h, pp) = (host.clone(), p.clone());
        e.register_fn(op, move |w: &mut Win| -> Res<bool> {
            need(pp.windows, "windows")?;
            Ok(h.win_op(w.hwnd, op, "", [0; 4]))
        });
    }
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("snap", move |w: &mut Win, side: &str| -> Res<bool> {
        need(pp.windows, "windows")?;
        if !["left", "right", "top", "bottom", "full"].contains(&side) {
            return Err(trf!("rust_search.snap_unknown_side_left_right", side = side).into());
        }
        Ok(h.win_op(w.hwnd, "snap", side, [0; 4]))
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("move", move |w: &mut Win, x: i64, y: i64, wd: i64, ht: i64| -> Res<bool> {
        need(pp.windows, "windows")?;
        Ok(h.win_op(w.hwnd, "move", "", [x, y, wd, ht]))
    });

    // system
    for (name, f) in [("cpu", 0u8), ("ram", 1)] {
        let (h, pp) = (host.clone(), p.clone());
        e.register_fn(name, move || -> Res<i64> {
            need(pp.system, "system")?;
            Ok((if f == 0 { h.cpu() } else { h.ram() }).round() as i64)
        });
    }
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("battery", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.battery())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("gpu", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.gpu())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("vram", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.vram())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("net_down", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.net_down())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("net_up", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.net_up())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("ram_used_mb", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.ram_used_mb())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("ram_total_mb", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.ram_total_mb())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("vram_used_mb", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.vram_used_mb())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("vram_total_mb", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.vram_total_mb())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("gpu_name", move || -> Res<String> {
        need(pp.system, "system")?;
        Ok(h.gpu_name())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("net_total_rx", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.net_total_rx())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("net_total_tx", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.net_total_tx())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("uptime_secs", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.uptime_secs())
    });
    let h = host.clone();
    e.register_fn("theme_dark", move || -> bool { h.theme_dark() });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("disk_busy", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.disk_busy())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("gpu_temp", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.gpu_temp())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("cpu_temp", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.cpu_temp())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("cpu_power_mw", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.cpu_power_mw())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("gpu_power_mw", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.gpu_power_mw())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("mobo_temp", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.mobo_temp())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("mobo_power_mw", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.mobo_power_mw())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("sys_temp", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.sys_temp())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("sys_power_mw", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.sys_power_mw())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("battery_eta_mins", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.battery_eta_mins())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("net_adapter", move || -> Res<String> {
        need(pp.system, "system")?;
        Ok(h.net_adapter())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("net_link_speed_mbps", move || -> Res<i64> {
        need(pp.system, "system")?;
        Ok(h.net_link_speed_mbps())
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("charging", move || -> Res<bool> {
        need(pp.system, "system")?;
        Ok(h.charging())
    });
    for op in ["play_pause", "next_track", "previous_track", "volume_up", "volume_down", "mute"] {
        let (h, pp) = (host.clone(), p.clone());
        e.register_fn(op, move || -> Res<()> {
            need(pp.system, "system")?;
            h.media(op);
            Ok(())
        });
    }

    // keyboard
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("keys", move |combo: &str| -> Res<bool> {
        need(pp.keyboard, "keyboard")?;
        Ok(h.keys(combo))
    });
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("type", move |text: &str| -> Res<()> {
        need(pp.keyboard, "keyboard")?;
        h.type_text(text);
        Ok(())
    });

    // network: only the declared hosts, only https
    let (h, pp) = (host.clone(), p.clone());
    e.register_fn("fetch", move |url: &str| -> Res<String> {
        let host_ok = url_host(url).is_some_and(|u| pp.net.iter().any(|n| n == &u));
        if !host_ok {
            return Err(trf!("rust_search.fetch_is_not_allowed_it", url = url).into());
        }
        h.fetch(url).ok_or_else(|| trf!("rust_search.fetch_no_answer_from", url = url).into())
    });

    // the blocks register only while loading; called later from a block they do nothing
    let p2 = p.clone();
    let reg2 = reg.clone();
    let add = move |f: &dyn Fn(&mut Reg)| {
        if let Some(r) = &reg2 {
            f(&mut r.lock().unwrap());
        }
    };
    let add = Arc::new(add);
    let a = add.clone();
    e.register_fn("hotkey", move |combo: &str, f: FnPtr| -> Res<()> {
        winrust_common::mods::combo(combo).ok_or_else(|| -> Box<EvalAltResult> { trf!("rust_search.hotkey_cannot_read_the_combo", combo = combo).into() })?;
        a(&|r| r.hotkeys.push((combo.to_string(), f.clone())));
        Ok(())
    });
    let a = add.clone();
    e.register_fn("command", move |name: &str, f: FnPtr| a(&|r| r.commands.push((name.to_string(), f.clone()))));
    let a = add.clone();
    e.register_fn("every", move |s: Dynamic, f: FnPtr| -> Res<()> {
        let s = secs(&s).filter(|s| *s >= 1.0).map(|s| s.min(LONGEST)).ok_or_else(|| -> Box<EvalAltResult> { tr!("rust_search.every_the_interval_is_at").into() })?;
        a(&|r| r.every.push((s, f.clone())));
        Ok(())
    });
    let a = add.clone();
    e.register_fn("at", move |hm: &str, f: FnPtr| -> Res<()> {
        let ok = hm.len() == 5 && hm.as_bytes()[2] == b':' && hm[..2].parse::<u8>().is_ok_and(|h| h < 24) && hm[3..].parse::<u8>().is_ok_and(|m| m < 60);
        if !ok {
            return Err(trf!("rust_search.at_the_time_is_hh", hm = hm).into());
        }
        a(&|r| r.at.push((hm.to_string(), f.clone())));
        Ok(())
    });
    let (a, pp) = (add.clone(), p2.clone());
    e.register_fn("on", move |ev: &str, f: FnPtr| -> Res<()> {
        let Some((_, perm)) = EVENTS.iter().find(|(n, _)| *n == ev) else {
            let names: Vec<&str> = EVENTS.iter().map(|e| e.0).collect();
            return Err(trf!("rust_search.on_unknown_event_there_are", names.join(", "), ev = ev).into());
        };
        need(match *perm { "" => true, "windows" => pp.windows, "system" => pp.system, _ => pp.clipboard }, perm)?;
        a(&|r| r.on.push((ev.to_string(), f.clone())));
        Ok(())
    });
    let a = add.clone();
    e.register_fn("widget", move |name: &str, s: Dynamic, f: FnPtr| -> Res<()> {
        let s = secs(&s).filter(|s| *s >= 1.0).map_or(5.0, |s| s.min(LONGEST));
        a(&|r| r.widgets.push((name.to_string(), s, f.clone())));
        Ok(())
    });
    let a = add.clone();
    e.register_fn("search", move |f: FnPtr| a(&|r| r.search.push(f.clone())));
    let (a, pp) = (add.clone(), p2.clone());
    e.register_fn("expand", move |trigger: &str, f: FnPtr| -> Res<()> {
        need(pp.keyboard, "keyboard")?;
        if trigger.chars().count() < 2 {
            return Err(tr!("rust_search.expand_the_trigger_is_at").into());
        }
        a(&|r| r.expand.push((trigger.to_string(), f.clone())));
        Ok(())
    });
    e
}

/// Every name a script can call: for "did you mean" in errors.
const API: &[&str] = &[
    "open", "say", "now", "time", "today", "setting", "save", "load", "copy", "paste", "windows", "active", "focus", "close", "minimize", "maximize", "restore", "snap", "move", "cpu", "ram", "battery", "play_pause", "next_track", "previous_track", "volume_up", "volume_down", "mute", "keys", "type", "fetch", "hotkey", "command", "every", "at", "on", "widget", "search", "expand", "print", "parse_json", "to_json",
];

fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            cur.push((prev[j] + usize::from(ca != cb)).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// An error in words: "line 4: unknown function `cpy` — did you mean `copy`?".
pub fn friendly(e: &EvalAltResult) -> String {
    let pos = e.position();
    let line = pos.line().map(|l| trf!("rust_search.line", l = l)).unwrap_or_default();
    let msg = match e {
        EvalAltResult::ErrorFunctionNotFound(sig, _) => {
            let name = sig.split([' ', '(']).next().unwrap_or(sig).to_string();
            let near = API.iter().map(|a| (distance(a, &name), *a)).min().filter(|(d, _)| *d <= 2 && *d > 0).map(|(_, a)| a);
            match near {
                Some(a) => trf!("rust_search.unknown_function_did_you_mean", name = name, a = a),
                None if API.contains(&name.as_str()) => trf!("rust_search.was_called_with_the_wrong", name = name),
                None => trf!("rust_search.unknown_function", name = name),
            }
        }
        EvalAltResult::ErrorVariableNotFound(v, _) => trf!("rust_search.unknown_variable", v = v),
        EvalAltResult::ErrorTooManyOperations(_) => tr!("rust_search.the_mod_ran_too_long").to_string(),
        EvalAltResult::ErrorRuntime(v, _) => v.to_string(),
        EvalAltResult::ErrorInFunctionCall(_, _, inner, _) => return friendly(inner),
        EvalAltResult::ErrorParsing(p, _) => trf!("rust_search.syntax_error", p = p),
        other => {
            let s = other.to_string();
            s.split(" (line ").next().unwrap_or(&s).to_string()
        }
    };
    format!("{line}{msg}")
}

