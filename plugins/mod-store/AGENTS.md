# mod-store

Standalone WinRust Mod Store app (`mod-store.exe`), installed as its own `mod-store` installer component. It owns the
store window (`store_win.rs`, `store_win/{paint,wnd}.rs`), catalog and signature checks (`actions.rs`, `signed.rs`) and
installs/removes mods in `%APPDATA%\WinRust\mods\`. The mod runtime stays in `plugins/rust-search` (rs-launcher):
`actions.rs` posts `WM_MODS_CHANGED` to the running launcher after changes and refills the same verified-list cache.

`mod_settings.rs` (`mod_settings/{schema,paint,wnd}.rs`) is the settings window of any script mod, opened from its card or
with `mod-store.exe --settings`. It is driven by the mod's own `// @setting`, `// @preset` and `// @swatch` comments and
its ini file: nothing about a particular mod belongs in the code.

`modmeta.rs` holds the small script-metadata helpers the store needs (head comments, permissions, template); the store
does not compile or run Rhai scripts. Test with `cargo test -p mod-store` or `scripts\check.ps1 -p mod-store`.
