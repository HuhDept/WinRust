# mod-store

Standalone WinRust Mod Store app (`mod-store.exe`), installed as its own `mod-store` installer component. It owns the
store window (`store_win.rs`, `store_win/{paint,wnd}.rs`), catalog and signature checks (`actions.rs`, `signed.rs`) and
installs/removes mods in `%APPDATA%\WinRust\mods\`. The mod runtime stays in `plugins/rust-search` (rs-launcher):
`actions.rs` posts `WM_MODS_CHANGED` to the running launcher after changes and refills the same verified-list cache.

`modmeta.rs` holds the small script-metadata helpers the store needs (head comments, permissions, template); the store
does not compile or run Rhai scripts. Test with `cargo test -p mod-store` or `scripts\check.ps1 -p mod-store`.
