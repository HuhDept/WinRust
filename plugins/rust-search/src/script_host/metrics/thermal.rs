//! Temperatures and power: NVML, the energy and power meters, the thermal zones, HWiNFO when it runs.
use super::hwinfo::hwinfo_sample;
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ThermalPower {
    pub(crate) cpu_temp: i64,
    pub(crate) cpu_power_mw: i64,
    pub(crate) gpu_temp: i64,
    pub(crate) gpu_power_mw: i64,
    pub(crate) mobo_temp: i64,
    pub(crate) mobo_power_mw: i64,
    pub(crate) sys_temp: i64,
    pub(crate) sys_power_mw: i64,
}

impl Default for ThermalPower {
    fn default() -> Self {
        Self {
            cpu_temp: -1,
            cpu_power_mw: -1,
            gpu_temp: -1,
            gpu_power_mw: -1,
            mobo_temp: -1,
            mobo_power_mw: -1,
            sys_temp: -1,
            sys_power_mw: -1,
        }
    }
}

/// Reads primary NVIDIA GPU temperature (°C) and power (mW) via dynamic `nvml.dll` load (zero hard dependency).
fn nvml_sample() -> (i64, i64) {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    type InitFn = unsafe extern "C" fn() -> i32;
    type DevFn = unsafe extern "C" fn(u32, *mut *mut std::ffi::c_void) -> i32;
    type TempFn = unsafe extern "C" fn(*mut std::ffi::c_void, u32, *mut u32) -> i32;
    type PowerFn = unsafe extern "C" fn(*mut std::ffi::c_void, *mut u32) -> i32;
    struct Nvml {
        dev: usize,
        get_temp: TempFn,
        get_power: Option<PowerFn>,
    }
    static NVML: OnceLock<Option<Nvml>> = OnceLock::new();
    let Some(n) = NVML.get_or_init(|| unsafe {
        let h = winrust_common::load_system_dll("nvml.dll");
        if h.is_null() {
            return None;
        }
        let p_init = GetProcAddress(h, b"nvmlInit_v2\0".as_ptr())?;
        let p_dev = GetProcAddress(h, b"nvmlDeviceGetHandleByIndex_v2\0".as_ptr())?;
        let p_temp = GetProcAddress(h, b"nvmlDeviceGetTemperature\0".as_ptr())?;
        let p_power = GetProcAddress(h, b"nvmlDeviceGetPowerUsage\0".as_ptr());
        let init: InitFn = std::mem::transmute(p_init);
        let get_dev: DevFn = std::mem::transmute(p_dev);
        let get_temp: TempFn = std::mem::transmute(p_temp);
        let get_power: Option<PowerFn> = p_power.map(|p| std::mem::transmute(p));
        if init() != 0 {
            return None;
        }
        let mut dev = null_mut();
        if get_dev(0, &mut dev) != 0 || dev.is_null() {
            return None;
        }
        Some(Nvml { dev: dev as usize, get_temp, get_power })
    }) else {
        return (-1, -1);
    };
    let mut temp = 0u32;
    let t_ok = unsafe { (n.get_temp)(n.dev as *mut std::ffi::c_void, 0, &mut temp) == 0 && (1..=125).contains(&temp) };
    let mut mw = 0u32;
    let p_ok = n.get_power.is_some_and(|f| unsafe { f(n.dev as *mut std::ffi::c_void, &mut mw) == 0 && mw > 0 && mw < 2_000_000 });
    (if t_ok { temp as i64 } else { -1 }, if p_ok { mw as i64 } else { -1 })
}

/// Parses PDH `\Energy Meter(*)\Power` (milliwatts) into `(cpu_mw, igpu_mw, mobo_mw, psys_mw)`.
fn parse_energy_meter(items: impl IntoIterator<Item = (String, f64)>) -> (i64, i64, i64, i64) {
    let (mut pkg, mut pp0, mut pp1, mut dram, mut psys) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for (name, v) in items {
        if !v.is_finite() || v <= 0.0 || v > 2_000_000.0 {
            continue;
        }
        let low = name.to_ascii_lowercase();
        if low.contains("psys") || low.contains("platform") {
            psys += v;
        } else if low.contains("_pkg") || low.ends_with("pkg") || low.contains("package") && !low.contains("pp0") && !low.contains("pp1") && !low.contains("dram") {
            pkg += v;
        } else if low.contains("pp0") || low.contains("core") {
            pp0 += v;
        } else if low.contains("pp1") || low.contains("gfx") || low.contains("gpu") {
            pp1 += v;
        } else if low.contains("dram") || low.contains("mem") {
            dram += v;
        }
    }
    let cpu = if pkg > 0.0 { pkg } else { pp0 };
    let mobo = if dram > 0.0 {
        dram
    } else if psys > cpu && cpu > 0.0 {
        psys - cpu
    } else {
        0.0
    };
    let to_mw = |x: f64| if x > 0.0 { x.round() as i64 } else { -1 };
    (to_mw(cpu), to_mw(pp1), to_mw(mobo), to_mw(psys))
}

fn energy_meter_sample() -> (i64, i64, i64, i64) {
    use windows_sys::Win32::System::Performance::*;
    static QUERY: OnceLock<Option<(usize, usize)>> = OnceLock::new();
    let &Some((query, counter)) = QUERY.get_or_init(|| unsafe { open_counter(r"\Energy Meter(*)\Power") }) else {
        return (-1, -1, -1, -1);
    };
    unsafe {
        if PdhCollectQueryData(query as _) != 0 {
            return (-1, -1, -1, -1);
        }
        parse_energy_meter(pdh_array(counter))
    }
}

fn acpi_power_meter_mw() -> i64 {
    use windows_sys::Win32::System::Performance::*;
    static QUERY: OnceLock<Option<(usize, usize)>> = OnceLock::new();
    let &Some((query, counter)) = QUERY.get_or_init(|| unsafe { open_counter(r"\Power Meter(*)\Power") }) else {
        return -1;
    };
    unsafe {
        if PdhCollectQueryData(query as _) != 0 {
            return -1;
        }
        let mut total = 0.0f64;
        let mut best = 0.0f64;
        for (name, v) in pdh_array(counter) {
            if !v.is_finite() || v <= 0.0 || v > 5_000_000.0 {
                continue;
            }
            if name.eq_ignore_ascii_case("_total") {
                total = v;
            } else if v > best {
                best = v;
            }
        }
        let pick = if total > 0.0 { total } else { best };
        if pick > 0.0 { pick.round() as i64 } else { -1 }
    }
}

fn parse_thermal_zones(items: impl IntoIterator<Item = (String, f64)>, decikelvin: bool) -> (i64, i64, i64, i64) {
    let (mut cpu, mut gpu, mut mobo, mut sys) = (-1i64, -1i64, -1i64, -1i64);
    let mut fallback = Vec::new();
    for (name, raw) in items {
        if !raw.is_finite() || raw <= 0.0 {
            continue;
        }
        let c = if decikelvin { raw / 10.0 - 273.15 } else { raw - 273.15 };
        if !(10.0..=125.0).contains(&c) {
            continue;
        }
        let t = c.round() as i64;
        if t > sys {
            sys = t;
        }
        let low = name.to_ascii_lowercase();
        if low.contains("gpu") || low.contains("gfx") || low.contains("vga") {
            gpu = gpu.max(t);
        } else if low.contains("cpu") || low.contains("pkg") || low.contains("core") || low.contains("tz0") || low.contains("thrm") {
            cpu = cpu.max(t);
        } else if low.contains("mb") || low.contains("mobo") || low.contains("pch") || low.contains("sys") || low.contains("vrm") || low.contains("tz1") {
            mobo = mobo.max(t);
        } else {
            fallback.push(t);
        }
    }
    if cpu < 0 {
        if let Some(&first) = fallback.first() {
            cpu = first;
        }
    }
    if mobo < 0 {
        if let Some(&second) = fallback.get(1) {
            mobo = second;
        }
    }
    (cpu, gpu, mobo, sys)
}

fn pdh_thermal_sample() -> (i64, i64, i64, i64) {
    use windows_sys::Win32::System::Performance::*;
    static QUERY: OnceLock<Option<(usize, usize, Option<usize>)>> = OnceLock::new();
    let &Some((query, hi_c, lo_c)) = QUERY.get_or_init(|| unsafe {
        let (mut q, mut hi, mut lo) = (null_mut(), null_mut(), null_mut());
        let p_hi = wide(r"\Thermal Zone Information(*)\High Precision Temperature");
        let p_lo = wide(r"\Thermal Zone Information(*)\Temperature");
        if PdhOpenQueryW(null(), 0, &mut q) != 0 {
            return None;
        }
        if PdhAddEnglishCounterW(q, p_hi.as_ptr(), 0, &mut hi) != 0 {
            if PdhAddEnglishCounterW(q, p_lo.as_ptr(), 0, &mut lo) != 0 {
                PdhCloseQuery(q);
                return None;
            }
            let _ = PdhCollectQueryData(q);
            return Some((q as usize, 0, Some(lo as usize)));
        }
        let lo_opt = (PdhAddEnglishCounterW(q, p_lo.as_ptr(), 0, &mut lo) == 0).then_some(lo as usize);
        let _ = PdhCollectQueryData(q);
        Some((q as usize, hi as usize, lo_opt))
    }) else {
        return (-1, -1, -1, -1);
    };
    unsafe {
        if PdhCollectQueryData(query as _) != 0 {
            return (-1, -1, -1, -1);
        }
        if hi_c != 0 {
            let res = parse_thermal_zones(pdh_array(hi_c), true);
            if res.3 >= 0 {
                return res;
            }
        }
        if let Some(c) = lo_c {
            return parse_thermal_zones(pdh_array(c), false);
        }
        (-1, -1, -1, -1)
    }
}

fn thermal_power_sample() -> ThermalPower {
    let hw = hwinfo_sample();
    let (nv_temp, nv_mw) = nvml_sample();
    let (rapl_cpu, rapl_igpu, rapl_mobo, rapl_psys) = energy_meter_sample();
    let acpi_sys_mw = acpi_power_meter_mw();
    let (tz_cpu, tz_gpu, tz_mobo, tz_sys) = pdh_thermal_sample();

    let pick = |a: i64, b: i64| if a >= 0 { a } else { b };
    let cpu_temp = pick(hw.cpu_temp, tz_cpu);
    let gpu_temp = pick(nv_temp, pick(hw.gpu_temp, tz_gpu));
    let mobo_temp = pick(hw.mobo_temp, tz_mobo);
    let sys_temp = pick(hw.sys_temp, pick(tz_sys, [cpu_temp, gpu_temp, mobo_temp].into_iter().max().unwrap_or(-1)));

    let cpu_power_mw = pick(rapl_cpu, hw.cpu_power_mw);
    let gpu_power_mw = pick(nv_mw, pick(hw.gpu_power_mw, rapl_igpu));
    let mobo_power_mw = pick(hw.mobo_power_mw, rapl_mobo);
    let derived_sys_mw = {
        // Intel RAPL PKG already includes PP0/PP1, so only add DRAM + discrete NVML GPU power.
        let mut sum = 0i64;
        let mut any = false;
        for v in [cpu_power_mw, mobo_power_mw, nv_mw] {
            if v > 0 {
                sum = sum.saturating_add(v);
                any = true;
            }
        }
        if any { sum } else { -1 }
    };
    let sys_power_mw = pick(acpi_sys_mw, pick(hw.sys_power_mw, pick(rapl_psys, derived_sys_mw)));

    ThermalPower { cpu_temp, cpu_power_mw, gpu_temp, gpu_power_mw, mobo_temp, mobo_power_mw, sys_temp, sys_power_mw }
}

pub(crate) fn thermal_power() -> ThermalPower {
    static CACHE: Mutex<Option<(Instant, ThermalPower)>> = Mutex::new(None);
    static BUSY: AtomicBool = AtomicBool::new(false);
    let cur = *CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let stale = cur.is_none_or(|(at, _)| at.elapsed() >= Duration::from_millis(1500));
    if stale {
        spawn_refresh(&BUSY, || {
            let v = thermal_power_sample();
            *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), v));
        });
    }
    cur.map_or_else(ThermalPower::default, |(_, v)| v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rapl_energy_thermal_and_hwinfo() {
        let (cpu, igpu, mobo, psys) = parse_energy_meter(vec![
            ("RAPL_Package0_PKG".into(), 6450.4),
            ("RAPL_Package0_PP0".into(), 4053.2),
            ("RAPL_Package0_PP1".into(), 81.4),
            ("RAPL_Package0_DRAM".into(), 944.6),
            ("_Total".into(), 0.0),
        ]);
        assert_eq!((cpu, igpu, mobo, psys), (6450, 81, 945, -1));

        let (tc, tg, tm, ts) = parse_thermal_zones(
            vec![
                ("\\_TZ.TZ00".into(), 3312.0), // 58.05 °C
                ("\\_TZ.TZ10".into(), 3152.0), // 42.05 °C
                ("bogus".into(), 0.0),
            ],
            true,
        );
        assert_eq!((tc, tg, tm, ts), (58, -1, 42, 58));
    }
}
