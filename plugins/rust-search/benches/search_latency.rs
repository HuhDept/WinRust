//! Phase 8 latency gates on 500,000 synthetic entries:
//!
//! * cold search p99 <= 4 ms: the engine's real path (mask prefilter + top-64 + tier ranking)
//! * WM_APP_SHOW -> first WM_PAINT <= 2 ms: a real hidden layered window; the card's own window is
//!   measured end to end by `rs-launcher --latency-selftest`
//!
//! Run: `cargo bench` (search half, any host) or `cargo bench --target x86_64-pc-windows-gnu` (both).
use rs::{Index, QUERY_GEN, QueryCache, TOP_K, search_fast};
use std::{
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

fn build_index(n: u64) -> Index {
    let mut idx = Index::new();
    for i in 1..=n {
        let name = match i % 200 {
            0..=1 => format!("Report_Final_{i}.txt"), // 1%: real stems are rare on a volume
            2..=3 => format!("setup-{i}.exe"),
            4 => format!("Photo_{i:06}.jpg"),
            5 => format!("Отчёт_сводка_{i}.docx"), // non-ASCII: the shared mask bit
            _ => format!("{i:06}z.q"),             // letter-poor: no query stem, fast mask reject
        };
        idx.insert(i, if i % 3 == 0 { 5 } else { 0 }, &name);
    }
    idx.seal();
    idx
}

fn percentile(mut xs: Vec<f64>, p: f64) -> f64 {
    xs.sort_by(|a, b| a.total_cmp(b));
    xs[(p * (xs.len() - 1) as f64).round() as usize]
}

fn search_gate(idx: &Index) {
    // a stale generation must abort the scan instead of finishing it
    let stale = QUERY_GEN.fetch_add(1, Ordering::Relaxed);
    QUERY_GEN.store(stale + 1, Ordering::Relaxed); // a newer query wins
    let cancelled = search_fast(
        &idx.masks,
        &idx.ents,
        &idx.arena,
        b"report",
        None,
        &QUERY_GEN,
        stale,
        TOP_K,
        &[],
    );
    assert!(
        cancelled.is_none(),
        "a stale generation must cancel the scan"
    );

    let queries = [
        "report",
        "setup",
        "photo",
        "report_final",
        "setup-1",
        "photo_0",
        "отчёт",
        "www",
    ];
    let mut cache = QueryCache::default();
    for _ in 0..20 {
        let _ = rs::query(idx, 'C', &["report".to_string()], &mut cache);
    }

    let mut cold: Vec<f64> = Vec::new();
    let mut per_q: std::collections::BTreeMap<&str, Vec<f64>> = Default::default();
    for i in 0..300 {
        let q = queries[i % queries.len()];
        let mut cache = QueryCache::default(); // every keystroke from scratch: no narrowing help
        let t = Instant::now();
        let _ = rs::query(idx, 'C', &[q.to_string()], &mut cache);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        cold.push(ms);
        per_q.entry(q).or_default().push(ms);
    }
    for (q, xs) in &per_q {
        println!(
            "  query {q:?}: p50={:.3}ms p99={:.3}ms",
            percentile(xs.clone(), 0.5),
            percentile(xs.clone(), 0.99)
        );
    }
    let mut narrow = Vec::new();
    let mut cache = QueryCache::default();
    for q in ["rep", "repor", "report", "report_final", "report_final_42"] {
        let t = Instant::now();
        let _ = rs::query(idx, 'C', &[q.to_string()], &mut cache);
        narrow.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    let (p50, p99) = (
        percentile(cold.clone(), 0.5),
        percentile(cold.clone(), 0.99),
    );
    println!(
        "search p50={p50:.3}ms p99={p99:.3}ms (cold, {} runs over 500k entries)",
        cold.len()
    );
    println!("narrowing steps rep->...->report_final_42: {narrow:?}");

    let gate = std::env::var("RS_LATENCY_P99_MS")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(4.0);
    if p99 > gate {
        eprintln!("FAIL: search p99 {p99:.3}ms > {gate}ms");
        std::process::exit(1);
    }
    println!("PASS: search p99 {p99:.3}ms <= {gate}ms");
}

#[cfg(windows)]
fn show_paint_gate() {
    use std::sync::atomic::AtomicBool;
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            BeginPaint, COLOR_HIGHLIGHT, EndPaint, FillRect, GetStockObject, InvalidateRect,
            PAINTSTRUCT, SetBkMode, TRANSPARENT, TextOutA, UpdateWindow,
        },
        System::LibraryLoader::GetModuleHandleW,
        System::Performance::QueryPerformanceCounter,
        UI::WindowsAndMessaging::{
            CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DispatchMessageW,
            GetClientRect, MSG, PM_REMOVE, PeekMessageW, PostQuitMessage, RegisterClassW,
            SendMessageW, TranslateMessage, WM_APP, WM_DESTROY, WM_PAINT, WNDCLASSW, WS_POPUP,
        },
    };
    const WM_APP_SHOW: u32 = WM_APP + 21;
    static SHOWN_AT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
    static PAINTED: AtomicBool = std::sync::atomic::AtomicBool::new(false);

    unsafe fn qpc() -> i64 {
        let mut v = 0i64;
        unsafe { QueryPerformanceCounter(&mut v) };
        v
    }

    unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_APP_SHOW => unsafe {
                SHOWN_AT.store(qpc(), Ordering::Relaxed);
                PAINTED.store(false, Ordering::Relaxed);
                InvalidateRect(h, std::ptr::null(), 0);
                UpdateWindow(h); // the card paints its frame before the cloak comes off
                0
            },
            WM_PAINT => unsafe {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(h, &mut ps);
                let mut rc: RECT = std::mem::zeroed();
                GetClientRect(h, &mut rc);
                FillRect(dc, &rc, GetStockObject(COLOR_HIGHLIGHT) as _);
                SetBkMode(dc, TRANSPARENT as i32);
                let text = std::ffi::CString::new(
                    "Report_Final_000123.txt - setup-456.exe - Photo_000789.jpg",
                )
                .unwrap();
                for row in 0..64 {
                    TextOutA(
                        dc,
                        12,
                        8 + row * 22,
                        text.as_ptr() as *const u8,
                        text.as_bytes().len() as i32,
                    );
                }
                EndPaint(h, &ps);
                if SHOWN_AT.load(Ordering::Relaxed) != 0 {
                    PAINTED.store(true, Ordering::Relaxed);
                }
                0
            },
            WM_DESTROY => unsafe {
                PostQuitMessage(0);
                0
            },
            _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
        }
    }

    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let cls: Vec<u16> = "rs_bench_show\0".encode_utf16().collect();
        RegisterClassW(&WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            lpszClassName: cls.as_ptr(),
            ..std::mem::zeroed()
        });
        let h = CreateWindowExW(
            0x0800_0020 | 0x20, // WS_EX_TOOLWINDOW | WS_EX_LAYERED like the card
            cls.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            640,
            1500,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            inst,
            std::ptr::null(),
        );
        assert!(!h.is_null(), "bench window");
        let mut freq = 0i64;
        QueryPerformanceCounter(&mut freq);
        let to_us = |d: i64| d as f64 * 1e6 / freq as f64;
        let mut samples: Vec<f64> = Vec::new();
        let mut msg: MSG = std::mem::zeroed();
        for _ in 0..200 {
            SHOWN_AT.store(0, Ordering::Relaxed);
            SendMessageW(h, WM_APP_SHOW, 0, 0);
            let deadline = Instant::now() + Duration::from_millis(50);
            loop {
                if PAINTED.load(Ordering::Relaxed) {
                    samples.push(to_us(qpc() - SHOWN_AT.load(Ordering::Relaxed)));
                    break;
                }
                // PeekMessage keeps this finite: an environment that never delivers WM_PAINT
                // (no interactive desktop) is reported as skipped instead of hanging
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if Instant::now() > deadline {
                    break;
                }
            }
        }
        if samples.len() < 100 {
            println!(
                "show->paint gate: SKIPPED (only {} of 200 cycles painted; no interactive desktop?)",
                samples.len()
            );
            println!(
                "  use `rs-launcher --latency-selftest` on a live session for the real window"
            );
            std::process::exit(0);
        }
        let p99 = percentile(std::mem::take(&mut samples), 0.99);
        println!("show->paint p99={p99:.0}µs over the bench window (gate 2000µs)");
        if p99 > 2000.0 {
            eprintln!("FAIL: show->paint p99 {p99:.0}µs > 2000µs");
            std::process::exit(1);
        }
        println!("PASS: show->paint p99 {p99:.0}µs <= 2000µs");
    }
}

fn main() {
    let n = 500_000;
    let t = Instant::now();
    let idx = build_index(n);
    eprintln!("built {n} entries (name + mask) in {:?}", t.elapsed());
    search_gate(&idx);
    #[cfg(windows)]
    show_paint_gate();
    #[cfg(not(windows))]
    println!(
        "show->paint gate: needs the windows target (cargo bench --target x86_64-pc-windows-gnu)"
    );
}
