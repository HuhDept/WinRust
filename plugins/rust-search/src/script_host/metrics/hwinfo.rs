//! The readings of HWiNFO64, when it runs with its shared memory on.
use super::thermal::ThermalPower;
use super::*;

fn classify_hwinfo_reading(sensor: &str, label: &str, kind: u32, val: f64, out: &mut ThermalPower) {
    if !val.is_finite() {
        return;
    }
    let s = sensor.to_ascii_lowercase();
    let l = label.to_ascii_lowercase();
    if kind == 1 && (10.0..=125.0).contains(&val) {
        let t = val.round() as i64;
        if (s.contains("cpu") || l.contains("cpu")) && (l.contains("package") || l.contains("tctl") || l.contains("tdie") || l.contains("core max") || out.cpu_temp < 0) {
            out.cpu_temp = t;
        } else if (s.contains("gpu") || l.contains("gpu")) && (l.contains("gpu temperature") || l.contains("core") || out.gpu_temp < 0) && !l.contains("hot spot") {
            out.gpu_temp = t;
        } else if l.contains("motherboard") || l.contains("mainboard") || l.contains("pch") || l.contains("chipset") || l.contains("vrm") || (s.contains("motherboard") && l.contains("system")) {
            if out.mobo_temp < 0 || l.contains("motherboard") || l.contains("mainboard") {
                out.mobo_temp = t;
            }
        } else if l.contains("system") || l.contains("chassis") || l.contains("ambient") {
            if out.sys_temp < 0 {
                out.sys_temp = t;
            }
        }
    } else if kind == 5 && val > 0.0 && val < 2500.0 {
        let mw = (val * 1000.0).round() as i64;
        if l.contains("total system power") || l.contains("platform power") || l.contains("psys") {
            out.sys_power_mw = mw;
        } else if (s.contains("cpu") || l.contains("cpu")) && (l.contains("package") || l.contains("ppt") || l.contains("cpu power") || out.cpu_power_mw < 0) {
            out.cpu_power_mw = mw;
        } else if (s.contains("gpu") || l.contains("gpu")) && (l.contains("gpu power") || l.contains("chip power") || l.contains("board power") || out.gpu_power_mw < 0) {
            out.gpu_power_mw = mw;
        } else if l.contains("motherboard") || l.contains("vrm") || l.contains("dram") || l.contains("soc") || l.contains("chipset") {
            if out.mobo_power_mw < 0 || l.contains("motherboard") || l.contains("dram") {
                out.mobo_power_mw = mw;
            }
        }
    }
}

fn cstr_slice(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

/// Optional zero-dependency read-only HWiNFO64 shared memory reader (`Global\HWiNFO_SENS_SM2`).
pub(super) fn hwinfo_sample() -> ThermalPower {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Memory::{FILE_MAP_READ, MEMORY_BASIC_INFORMATION, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, VirtualQuery};
    let mut out = ThermalPower::default();
    unsafe {
        let h = OpenFileMappingW(FILE_MAP_READ, 0, wide(r"Global\HWiNFO_SENS_SM2").as_ptr());
        if h.is_null() {
            return out;
        }
        let view = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0);
        if !view.Value.is_null() {
            let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            if VirtualQuery(view.Value, &mut mbi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) != 0 && mbi.RegionSize >= 44 {
                let bytes = std::slice::from_raw_parts(view.Value as *const u8, mbi.RegionSize);
                let u32_at = |off: usize| -> u32 { u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap_or([0; 4])) };
                if u32_at(0) == 0x53695748 {
                    let s_off = u32_at(20) as usize;
                    let s_sz = u32_at(24) as usize;
                    let s_num = (u32_at(28) as usize).min(256);
                    let r_off = u32_at(32) as usize;
                    let r_sz = u32_at(36) as usize;
                    let r_num = (u32_at(40) as usize).min(4096);
                    let mut sensors = Vec::with_capacity(s_num);
                    if s_sz >= 264 && s_off.saturating_add(s_num.saturating_mul(s_sz)) <= bytes.len() {
                        for i in 0..s_num {
                            let base = s_off + i * s_sz;
                            let user = cstr_slice(&bytes[base + 136..base + 264]);
                            let orig = cstr_slice(&bytes[base + 8..base + 136]);
                            sensors.push(if !user.is_empty() { user } else { orig });
                        }
                    }
                    if r_sz >= 292 && r_off.saturating_add(r_num.saturating_mul(r_sz)) <= bytes.len() {
                        for i in 0..r_num {
                            let base = r_off + i * r_sz;
                            let kind = u32_at(base);
                            if kind != 1 && kind != 5 {
                                continue;
                            }
                            let s_idx = u32_at(base + 4) as usize;
                            let sensor = sensors.get(s_idx).map(String::as_str).unwrap_or("");
                            let label_orig = cstr_slice(&bytes[base + 12..base + 140]);
                            let label_user = cstr_slice(&bytes[base + 140..base + 268]);
                            let label = if !label_user.is_empty() { label_user } else { label_orig };
                            let val = f64::from_le_bytes(bytes[base + 284..base + 292].try_into().unwrap_or([0; 8]));
                            classify_hwinfo_reading(sensor, &label, kind, val, &mut out);
                        }
                    }
                }
            }
            UnmapViewOfFile(view);
        }
        CloseHandle(h);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_hwinfo_readings() {
        let mut hw = ThermalPower::default();
        classify_hwinfo_reading("CPU [#0]: Intel", "CPU Package", 1, 64.2, &mut hw);
        classify_hwinfo_reading("CPU [#0]: Intel", "CPU Package Power", 5, 28.5, &mut hw);
        classify_hwinfo_reading("GPU [#0]: NVIDIA", "GPU Temperature", 1, 71.0, &mut hw);
        classify_hwinfo_reading("GPU [#0]: NVIDIA", "GPU Power", 5, 115.2, &mut hw);
        classify_hwinfo_reading("ASUS Motherboard", "Motherboard", 1, 39.0, &mut hw);
        classify_hwinfo_reading("ASUS Motherboard", "DRAM Power", 5, 4.5, &mut hw);
        classify_hwinfo_reading("System", "Total System Power", 5, 168.0, &mut hw);
        assert_eq!(hw.cpu_temp, 64);
        assert_eq!(hw.cpu_power_mw, 28500);
        assert_eq!(hw.gpu_temp, 71);
        assert_eq!(hw.gpu_power_mw, 115200);
        assert_eq!(hw.mobo_temp, 39);
        assert_eq!(hw.mobo_power_mw, 4500);
        assert_eq!(hw.sys_power_mw, 168000);
    }
}
