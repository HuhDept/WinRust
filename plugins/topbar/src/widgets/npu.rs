//! topbar: widgets: the NPU pill, and the NPUs' adapter LUIDs. An NPU is a device of the class ComputeAccelerator with a
//! compute-only adapter at its address (#4412 found them for the task manager); PDH counts its engines like a video card's.
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW};
use windows_sys::core::GUID;
use winrust_common::mods::parts::{MARK, Part, encode};

use super::{HISTORY, gpu::engine_loads, record};
use crate::{Opt, wide};

const COMPUTE_ACCELERATOR: GUID = GUID { data1: 0xf01a9d53, data2: 0x3ff6, data3: 0x48d2, data4: [0x9f, 0x97, 0xc8, 0xa7, 0x00, 0x4b, 0xe1, 0x0c] };
const COMPUTE_ONLY: u32 = 1 << 11; // D3DKMT_ADAPTERTYPE::ComputeOnly

#[link(name = "gdi32")]
unsafe extern "system" {
    fn D3DKMTOpenAdapterFromLuid(p: *mut OpenFromLuid) -> i32;
    fn D3DKMTQueryAdapterInfo(p: *mut QueryInfo) -> i32;
    fn D3DKMTCloseAdapter(p: *mut u32) -> i32;
}

#[repr(C)]
struct OpenFromLuid { low: u32, high: i32, handle: u32 }

#[repr(C)]
struct QueryInfo { handle: u32, ty: u32, data: *mut c_void, size: u32 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AdapterInfo { handle: u32, low: u32, high: i32, sources: u32, precise: i32 }

#[repr(C)]
struct EnumAdapters3 { filter: u64, count: u32, adapters: *mut AdapterInfo }

/// (bus, device, function) as D3DKMT reports it.
type Address = (u32, u32, u32);

/// What the kernel tells about an adapter: its LUID, the bits of D3DKMT_ADAPTERTYPE and its address.
struct Found { luid: (u32, i32), ty: u32, address: Option<Address> }

/// An ACPI device (the NPU of a Snapdragon PC) has a bus number but no address: the kernel gives 0xFFFF for both halves.
fn bus_address(bus: u32, address: Option<u32>) -> Address {
    let a = address.unwrap_or(u32::MAX);
    (bus, a >> 16, a & 0xFFFF)
}

/// The addresses of the present ComputeAccelerator devices.
fn devices() -> Vec<Address> {
    let mut out = Vec::new();
    unsafe {
        let set = SetupDiGetClassDevsW(&COMPUTE_ACCELERATOR, null(), null_mut(), DIGCF_PRESENT);
        if set as isize == -1 {
            return out;
        }
        for i in 0.. {
            let mut dev: SP_DEVINFO_DATA = std::mem::zeroed();
            dev.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiEnumDeviceInfo(set, i, &mut dev) == 0 {
                break;
            }
            let number = |code| {
                let mut buf = [0u8; 4];
                (SetupDiGetDeviceRegistryPropertyW(set, &dev, code, null_mut(), buf.as_mut_ptr(), 4, null_mut()) != 0)
                    .then(|| u32::from_le_bytes(buf))
            };
            if let Some(bus) = number(SPDRP_BUSNUMBER) {
                out.push(bus_address(bus, number(SPDRP_ADDRESS)));
            }
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    out
}

/// One KMTQAITYPE of an open adapter into `out`.
unsafe fn query<T>(handle: u32, ty: u32, out: &mut T) -> bool {
    let mut q = QueryInfo { handle, ty, data: out as *mut T as *mut c_void, size: size_of::<T>() as u32 };
    unsafe { D3DKMTQueryAdapterInfo(&mut q) == 0 }
}

fn adapter_address(luid: (u32, i32)) -> Option<Address> {
    unsafe {
        let mut open = OpenFromLuid { low: luid.0, high: luid.1, handle: 0 };
        if D3DKMTOpenAdapterFromLuid(&mut open) != 0 {
            return None;
        }
        let mut a = [0u32; 3];
        let ok = query(open.handle, 6 /*KMTQAITYPE_ADAPTERADDRESS*/, &mut a);
        D3DKMTCloseAdapter(&mut open.handle);
        ok.then_some((a[0], a[1], a[2]))
    }
}

/// All adapters, the compute-only ones included. Empty before Windows 10 2004, which has no D3DKMTEnumAdapters3.
fn compute_adapters() -> Vec<Found> {
    unsafe {
        let lib = LoadLibraryExW(wide("gdi32.dll").as_ptr(), null_mut(), 0x800); // stays loaded: this program links to it
        if lib.is_null() {
            return Vec::new();
        }
        let Some(f) = GetProcAddress(lib, c"D3DKMTEnumAdapters3".as_ptr().cast()) else { return Vec::new() };
        let enum3: unsafe extern "system" fn(*mut EnumAdapters3) -> i32 = std::mem::transmute(f);
        let mut q = EnumAdapters3 { filter: 1 /*IncludeComputeOnly*/, count: 0, adapters: null_mut() };
        if enum3(&mut q) != 0 || q.count == 0 {
            return Vec::new();
        }
        let mut list = vec![AdapterInfo::default(); q.count as usize];
        q.adapters = list.as_mut_ptr();
        if enum3(&mut q) != 0 {
            return Vec::new();
        }
        list.truncate(q.count as usize);
        list.into_iter().map(|mut a| {
            let luid = (a.low, a.high);
            let mut ty = 0u32;
            query(a.handle, 15 /*KMTQAITYPE_ADAPTERTYPE*/, &mut ty);
            D3DKMTCloseAdapter(&mut a.handle);
            Found { luid, ty, address: adapter_address(luid) }
        }).collect()
    }
}

/// The compute-only adapters that sit at an accelerator device's address.
fn pick(found: &[Found], devices: &[Address]) -> Vec<(u32, i32)> {
    found.iter()
        .filter(|a| a.ty & COMPUTE_ONLY != 0 && a.address.is_some_and(|at| devices.contains(&at)))
        .map(|a| a.luid)
        .collect()
}

/// A PC without a ComputeAccelerator device asks the kernel nothing.
fn discover() -> Vec<(u32, i32)> {
    let devices = devices();
    if devices.is_empty() {
        return Vec::new();
    }
    pick(&compute_adapters(), &devices)
}

/// The NPUs' LUIDs, looked up again at most once a minute (a driver restart gives a new one). Call on a worker only.
pub(super) fn luids() -> Vec<(u32, i32)> {
    static CACHE: Mutex<Option<(Instant, Vec<(u32, i32)>)>> = Mutex::new(None);
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*c {
        Some((at, v)) if at.elapsed() < Duration::from_secs(60) => v.clone(),
        _ => {
            let v = discover();
            *c = Some((Instant::now(), v.clone()));
            v
        }
    }
}

static LOAD: Mutex<[u8; HISTORY]> = Mutex::new([0; HISTORY]);

/// The NPU pill in the "Processor load" format. The graph is labelled: the bare meter is the processor's.
fn npu_text(pct: u8, graph: bool) -> String {
    if !graph {
        return format!("NPU {pct}%");
    }
    let mut history = LOAD.lock().unwrap_or_else(|e| e.into_inner());
    record(&mut history, pct);
    encode(&[Part::Text("NPU".into()), Part::Graph(history.to_vec())], 40)
}

/// One pill with the GPU over the NPU when compact, else two. A graph does not stack, like the processor's.
fn arrange(v: &mut Vec<String>, gpu: Option<String>, npu: Option<String>, compact: bool) {
    match (gpu, npu) {
        (Some(g), Some(n)) if compact && !n.starts_with(MARK) => v.push(format!("{g}\n{n}")),
        (g, n) => {
            v.extend(g);
            v.extend(n);
        }
    }
}

/// The GPU and NPU pills. One sample feeds both: two PDH collects in a row would not give a trustworthy rate.
pub(super) fn pills(v: &mut Vec<String>) {
    let (want_gpu, want_npu) = (crate::opt(Opt::GpuWidget) != 0, crate::opt(Opt::NpuWidget) != 0);
    if !want_gpu && !want_npu {
        return;
    }
    let (g, n) = engine_loads();
    let gpu = want_gpu.then(|| format!("GPU {g}%"));
    let npu = n.filter(|_| want_npu).map(|n| npu_text(n as u8, crate::opt(Opt::CpuWidget) == 2));
    arrange(v, gpu, npu, crate::opt(Opt::CompactGpuNpu) != 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::mods::parts::decode;

    #[test]
    fn an_npu_is_a_compute_only_adapter_at_the_address_of_an_accelerator() {
        let found = |low: u32, ty: u32, bus: u32| Found { luid: (low, 0), ty, address: Some((bus, 0, 1)) };
        let all = [found(1, 0b1011, 4), found(2, COMPUTE_ONLY | 1, 5)];
        assert_eq!(pick(&all, &[(5, 0, 1)]), [(2, 0)]);
        assert!(pick(&all, &[]).is_empty());
        assert!(pick(&[found(2, 1, 5)], &[(5, 0, 1)]).is_empty(), "a renderer");
        assert!(pick(&[found(2, COMPUTE_ONLY, 6)], &[(5, 0, 1)]).is_empty(), "another address");
    }

    #[test]
    fn an_acpi_npu_without_a_pci_address_is_found() {
        let at = bus_address(0, None);
        assert_eq!(at, (0, 0xFFFF, 0xFFFF));
        assert_eq!(bus_address(5, Some(0x0002_0001)), (5, 2, 1));
        // the Adreno video card of a Snapdragon PC reports the same address as its NPU: only the compute-only one is taken
        let found = |low: u32, ty: u32| Found { luid: (low, 0), ty, address: Some(at) };
        assert_eq!(pick(&[found(1, 0x232b), found(2, 0x901)], &[at]), [(2, 0)]);
    }

    #[test]
    fn asking_the_kernel_does_no_harm() {
        eprintln!("devices {:?}, NPU LUIDs {:?}", devices(), discover());
    }

    #[test]
    fn the_npu_pill_follows_the_processor_format() {
        assert_eq!(npu_text(7, false), "NPU 7%");
        let parts = decode(&npu_text(7, true)).unwrap();
        assert_eq!(parts[0], Part::Text("NPU".into()));
        assert!(matches!(&parts[1], Part::Graph(g) if g.len() == HISTORY));
    }

    #[test]
    fn compact_stacks_percentages_only() {
        let pills = |npu: &str, compact| {
            let mut v = Vec::new();
            arrange(&mut v, Some("GPU 1%".into()), Some(npu.into()), compact);
            v
        };
        assert_eq!(pills("NPU 2%", true), ["GPU 1%\nNPU 2%"]);
        assert_eq!(pills("NPU 2%", false), ["GPU 1%", "NPU 2%"]);
        assert_eq!(pills(&format!("{MARK}graph"), true).len(), 2);
    }
}
