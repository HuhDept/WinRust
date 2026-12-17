//! The metered wasm runtime. Fuel is granted per call, linear memory is capped by the manifest,
//! every host function re-checks the permission set, guest strings never exceed 4096 bytes, and
//! three consecutive failures (trap or out-of-fuel) switch the mod off until the session ends.

use crate::permissions::{
    ModManifest, PERM_BAR_TEXT, PERM_CLIPBOARD, PERM_FOCUS, PERM_LOG, PermissionSet,
};
use std::sync::Arc;
use wasmi::{Engine, Func, Linker, Module, Store, Val};

/// 4096 bytes: the longest guest string any host function will ever copy.
pub const MAX_GUEST_STR: u32 = 4096;
/// Three consecutive failures switch a mod off for the session.
const TRIPWIRE: u32 = 3;

/// What a mod is allowed to touch; the host implements the real effects.
pub trait HostBridge: Send + Sync {
    fn log(&self, level: u8, msg: &str);
    fn set_bar_text(&self, text: &str) -> i32;
    /// Returns the count of UTF-16 units copied into the guest, or -1 (denied/empty).
    fn read_clipboard(&self, out_utf16: &mut [u16]) -> i64;
    fn focus_window(&self, title: &str) -> i32;
    fn now_ms(&self) -> u64;
}

#[derive(Debug, PartialEq)]
pub enum ModCallError {
    /// the call burned through `fuel_per_call`
    OutOfFuel,
    /// the guest trapped; the message is the wasmi trap text
    Trap(String),
    /// the mod tripped the failure wire and is switched off
    Disabled,
    /// manifest asked for something it does not have permission for
    Denied,
    /// host-side failure (bad export signature and friends)
    Broken(String),
}

impl std::fmt::Display for ModCallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ModCallError::OutOfFuel => f.write_str("out of fuel"),
            ModCallError::Trap(m) => write!(f, "trap: {m}"),
            ModCallError::Disabled => f.write_str("mod disabled after repeated failures"),
            ModCallError::Denied => f.write_str("permission denied"),
            ModCallError::Broken(m) => write!(f, "broken: {m}"),
        }
    }
}

/// An engine that meters execution: every store created from it must be given fuel.
#[must_use]
pub fn create_engine() -> Engine {
    let mut cfg = wasmi::Config::default();
    cfg.consume_fuel(true);
    Engine::new(&cfg)
}

pub struct WasmMod<B: HostBridge> {
    manifest: ModManifest,
    store: Store<Env<B>>,
    func: Func,
    failures: u32,
    disabled: bool,
}

struct Env<B: HostBridge> {
    bridge: Arc<B>,
    perms: PermissionSet,
    /// hard ceiling on guest linear memory, bytes
    max_bytes: usize,
}

impl<B: HostBridge> wasmi::ResourceLimiter for Env<B> {
    fn memory_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> Result<bool, wasmi::errors::MemoryError> {
        Ok(desired <= self.max_bytes) // the 4 MiB (manifest) wall
    }

    fn table_growing(
        &mut self,
        _current: u32,
        _desired: u32,
        _maximum: Option<u32>,
    ) -> Result<bool, wasmi::errors::TableError> {
        Ok(true)
    }

    fn instances(&self) -> usize {
        2
    }
}

impl<B: HostBridge> WasmMod<B> {
    /// Loads and instantiates the module, wiring the `winrust` namespace to checked host fns.
    pub fn new(manifest: ModManifest, wasm: &[u8], bridge: B) -> Result<WasmMod<B>, String> {
        let perms = manifest.permission_set().map_err(|e| e.0)?;
        let engine = create_engine();
        let module = Module::new(&engine, wasm).map_err(|e| format!("module: {e}"))?;
        let bridge = Arc::new(bridge);
        let env = Env {
            bridge: bridge.clone(),
            perms,
            max_bytes: (manifest.max_memory_kb as usize) * 1024,
        };
        let mut store = Store::new(&engine, env);
        store.limiter(|ctx| ctx);

        let mut linker: Linker<Env<B>> = Linker::new(&engine);
        linker
            .func_wrap(
                "winrust",
                "log",
                |mut ctx: wasmi::Caller<'_, Env<B>>, level: i32, ptr: i32, len: i32| {
                    if !ctx.data().perms.allows(PERM_LOG) {
                        return;
                    }
                    let Some(msg) = guest_str(&mut ctx, ptr, len) else {
                        return;
                    };
                    ctx.data().bridge.log(level.clamp(0, 3) as u8, &msg);
                },
            )
            .map_err(|e| e.to_string())?;
        linker
            .func_wrap(
                "winrust",
                "set_bar_text",
                |mut ctx: wasmi::Caller<'_, Env<B>>, ptr: i32, len: i32| -> i32 {
                    if !ctx.data().perms.allows(PERM_BAR_TEXT) {
                        return -1;
                    }
                    let Some(text) = guest_str(&mut ctx, ptr, len) else {
                        return -1;
                    };
                    ctx.data().bridge.set_bar_text(&text)
                },
            )
            .map_err(|e| e.to_string())?;
        linker
            .func_wrap(
                "winrust",
                "read_clipboard",
                |mut ctx: wasmi::Caller<'_, Env<B>>, ptr: i32, cap: i32| -> i64 {
                    if !ctx.data().perms.allows(PERM_CLIPBOARD) {
                        return -1;
                    }
                    let cap = (cap as u32).min(MAX_GUEST_STR / 2) as usize;
                    let Some(wasmi::Extern::Memory(mem)) = ctx.get_export("memory") else {
                        return -1;
                    };
                    let mut buf = vec![0u16; cap];
                    let n = ctx.data().bridge.read_clipboard(&mut buf);
                    if n <= 0 {
                        return n;
                    }
                    let n = (n as usize).min(cap);
                    let bytes: Vec<u8> = buf
                        .get(..n)
                        .unwrap_or(&[])
                        .iter()
                        .flat_map(|u| u.to_le_bytes())
                        .collect();
                    if mem.write(&mut ctx, ptr as usize, &bytes).is_err() {
                        return -1;
                    }
                    n as i64
                },
            )
            .map_err(|e| e.to_string())?;
        linker
            .func_wrap(
                "winrust",
                "focus_window",
                |mut ctx: wasmi::Caller<'_, Env<B>>, ptr: i32, len: i32| -> i32 {
                    if !ctx.data().perms.allows(PERM_FOCUS) {
                        return -1;
                    }
                    let Some(title) = guest_str(&mut ctx, ptr, len) else {
                        return -1;
                    };
                    ctx.data().bridge.focus_window(&title)
                },
            )
            .map_err(|e| e.to_string())?;
        let instance = linker
            .instantiate(&mut store, &module)
            .map_err(|e| format!("instantiate: {e}"))?
            .start(&mut store)
            .map_err(|e| format!("start: {e}"))?;
        let func = instance
            .get_func(&store, &manifest.entry)
            .ok_or_else(|| format!("entry function {} is missing", manifest.entry))?;

        Ok(WasmMod {
            manifest,
            store,
            func,
            failures: 0,
            disabled: false,
        })
    }

    #[must_use]
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    #[must_use]
    pub fn manifest(&self) -> &ModManifest {
        &self.manifest
    }

    /// Calls the entry function. On the third consecutive failure the mod is disabled and every
    /// later call returns [`ModCallError::Disabled`].
    pub fn call(&mut self, args: &[i64]) -> Result<Option<i64>, ModCallError> {
        if self.disabled {
            return Err(ModCallError::Disabled);
        }
        if self.store.set_fuel(self.manifest.fuel_per_call).is_err() {
            return Err(ModCallError::Broken("fuel accounting unavailable".into()));
        }
        let params: Vec<Val> = args.iter().map(|a| Val::I64(*a)).collect();
        let mut results = vec![Val::I64(0); self.func.ty(&self.store).results().len()];
        let call = self.func.call(&mut self.store, &params, &mut results);
        match call {
            Ok(()) => {
                self.failures = 0;
                let Some(v) = results.first().and_then(|v| v.i64()) else {
                    return Ok(None);
                };
                Ok(Some(v))
            }
            Err(err) => {
                self.failures += 1;
                let out_of_fuel = err.as_trap_code() == Some(wasmi::core::TrapCode::OutOfFuel);
                if out_of_fuel {
                    if self.failures >= TRIPWIRE {
                        self.disabled = true;
                    }
                    Err(ModCallError::OutOfFuel)
                } else {
                    if self.failures >= TRIPWIRE {
                        self.disabled = true;
                    }
                    Err(ModCallError::Trap(err.to_string()))
                }
            }
        }
    }
}

/// Copies a UTF-8 string out of guest memory, never more than [`MAX_GUEST_STR`] bytes.
fn guest_str<B: HostBridge>(
    ctx: &mut wasmi::Caller<'_, Env<B>>,
    ptr: i32,
    len: i32,
) -> Option<String> {
    if ptr < 0 || len <= 0 {
        return None;
    }
    let len = (len as u32).min(MAX_GUEST_STR) as usize;
    let Some(wasmi::Extern::Memory(mem)) = ctx.get_export("memory") else {
        return None;
    };
    let mut buf = vec![0u8; len];
    mem.read(ctx, ptr as usize, &mut buf).ok()?;
    let end = buf.iter().position(|b| *b == 0).unwrap_or(len);
    String::from_utf8(buf.get(..end).unwrap_or(&[]).to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct TestBridge {
        events: Mutex<Vec<String>>,
        clipboard: Vec<u16>,
    }
    impl HostBridge for TestBridge {
        fn log(&self, level: u8, msg: &str) {
            self.events.lock().unwrap().push(format!("{level}:{msg}"));
        }
        fn set_bar_text(&self, text: &str) -> i32 {
            self.events.lock().unwrap().push(format!("bar:{text}"));
            0
        }
        fn read_clipboard(&self, out: &mut [u16]) -> i64 {
            let n = self.clipboard.len().min(out.len());
            if out.is_empty() || self.clipboard.is_empty() {
                return 0;
            }
            let (dst, src) = (out.split_at_mut(n), self.clipboard.split_at(n));
            dst.0.copy_from_slice(src.0);
            n as i64
        }
        fn focus_window(&self, title: &str) -> i32 {
            self.events.lock().unwrap().push(format!("focus:{title}"));
            1
        }
        fn now_ms(&self) -> u64 {
            0
        }
    }

    fn manifest(entry: &str, perms: &[&str]) -> ModManifest {
        let names: Vec<String> = perms.iter().map(|s| (*s).to_string()).collect();
        ModManifest {
            id: "t".into(),
            name: "t".into(),
            version: "1".into(),
            entry: entry.into(),
            fuel_per_call: 50_000,
            max_memory_kb: 1024,
            permissions: names,
        }
    }

    const SPINNER: &str = r#"
        (module
            (func (export "spin") (loop br 0))
        )
    "#;

    #[test]
    fn infinite_loop_dies_on_fuel_and_trips_the_wire() {
        let wasm = wat::parse_str(SPINNER).unwrap();
        let bridge = TestBridge {
            events: Mutex::new(vec![]),
            clipboard: vec![],
        };
        let mut m = WasmMod::new(manifest("spin", &[]), &wasm, bridge).expect("loads");
        for i in 0..3 {
            assert_eq!(m.call(&[]), Err(ModCallError::OutOfFuel), "call {i}");
        }
        assert!(m.disabled(), "three consecutive OutOfFuel disable the mod");
        assert_eq!(m.call(&[]), Err(ModCallError::Disabled));
    }

    #[test]
    fn trap_counts_towards_the_tripwire() {
        let wasm = wat::parse_str(r#"(module (func (export "boom") unreachable))"#).unwrap();
        let bridge = TestBridge {
            events: Mutex::new(vec![]),
            clipboard: vec![],
        };
        let mut m = WasmMod::new(manifest("boom", &[]), &wasm, bridge).unwrap();
        for _ in 0..3 {
            assert!(matches!(m.call(&[]), Err(ModCallError::Trap(_))));
        }
        assert!(m.disabled());
    }

    const CLIP: &str = r#"
        (module
            (import "winrust" "read_clipboard" (func $clip (param i32 i32) (result i64)))
            (memory (export "memory") 1)
            (func (export "run") (result i64) (call $clip (i32.const 0) (i32.const 256)))
        )
    "#;

    #[test]
    fn read_clipboard_without_permission_returns_minus_one() {
        let wasm = wat::parse_str(CLIP).unwrap();
        let bridge = TestBridge {
            events: Mutex::new(vec![]),
            clipboard: "hello".encode_utf16().collect(),
        };
        let mut m = WasmMod::new(manifest("run", &[]), &wasm, bridge).expect("loads");
        assert_eq!(
            m.call(&[]),
            Ok(Some(-1)),
            "no permission -> host returns -1"
        );
    }

    #[test]
    fn read_clipboard_with_permission_copies() {
        let wasm = wat::parse_str(CLIP).unwrap();
        let bridge = TestBridge {
            events: Mutex::new(vec![]),
            clipboard: "hi".encode_utf16().collect(),
        };
        let mut m =
            WasmMod::new(manifest("run", &["read_clipboard"]), &wasm, bridge).expect("loads");
        assert_eq!(m.call(&[]), Ok(Some(2)));
    }

    const GREETER: &str = r#"
        (module
            (import "winrust" "log" (func $log (param i32 i32 i32)))
            (import "winrust" "set_bar_text" (func $bar (param i32 i32) (result i32)))
            (import "winrust" "focus_window" (func $focus (param i32 i32) (result i32)))
            (memory (export "memory") 1)
            (data (i32.const 0) "hello shell")
            (func (export "run") (result i64)
                (call $log (i32.const 1) (i32.const 0) (i32.const 11))
                (drop (call $bar (i32.const 0) (i32.const 5)))
                (drop (call $focus (i32.const 0) (i32.const 5)))
                (i64.const 42))
        )
    "#;

    #[test]
    fn allowed_calls_reach_the_bridge() {
        let wasm = wat::parse_str(GREETER).unwrap();
        let bridge = TestBridge {
            events: Mutex::new(vec![]),
            clipboard: vec![],
        };
        let mut m = WasmMod::new(
            manifest("run", &["log", "set_bar_text", "focus_window"]),
            &wasm,
            bridge,
        )
        .expect("loads");
        assert_eq!(m.call(&[]), Ok(Some(42)));
        let ev = m.store.data().bridge.events.lock().unwrap();
        assert!(
            ev.contains(&"1:hello shell".to_string()),
            "log event recorded: {ev:?}"
        );
        assert!(ev.contains(&"bar:hello".to_string()));
        assert!(ev.contains(&"focus:hello".to_string()));
    }

    #[test]
    fn denied_log_is_silent() {
        let wasm = wat::parse_str(GREETER).unwrap();
        let bridge = TestBridge {
            events: Mutex::new(vec![]),
            clipboard: vec![],
        };
        // no permissions at all: log must not reach the bridge
        let mut m = WasmMod::new(manifest("run", &[]), &wasm, bridge).expect("loads");
        let _ = m.call(&[]);
        assert!(
            m.store
                .data()
                .bridge
                .events
                .lock()
                .unwrap()
                .iter()
                .all(|e| !e.starts_with("1:")),
            "no log events"
        );
    }
}
