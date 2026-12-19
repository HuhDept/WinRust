# Task: Build `plugins/seelen-bar` (DirectX + DirectComposition Floating Bar)

## Objective
Add a new, non-destructive plugin crate at `plugins/seelen-bar` inside this `WinRust` Cargo workspace. It must render a minimal, Seelen UI–inspired floating top bar using **pure native Rust + Win32 + Direct3D 11 + Direct2D + DirectWrite + DirectComposition + `taffy` Flexbox**.

Do **not** modify or overwrite `plugins/topbar`, `Winlogon\Shell`, `IFEO`, or disable `explorer.exe`. This plugin must run safely in **Overlay Mode** on top of `explorer.exe`.

---

## Deliverables

1. **Workspace Registration (`Cargo.toml`)**
   - Add `"plugins/seelen-bar"` to `[workspace].members` in the root `Cargo.toml` without removing or breaking any existing members.

2. **Default Theme File (`palette.toml` in repo root)**
   - Matte-dark Seelen-inspired palette (no gradients):
     - `bar_bg = "#17171CE0"`
     - `item_hover = "#FFFFFF14"`
     - `item_active = "#FFFFFF22"`
     - `border = "#FFFFFF1F"`
     - `accent = "#7AA2F7FF"`
     - `danger = "#F7768EFF"`
     - `success = "#9ECE6AFF"`
     - `text.primary = "#F2F4F8FF"`
     - `text.muted = "#9AA5B4FF"`
     - `text.font_family = "Segoe UI Variable"`
     - `text.font_size = 13.0`
     - `layout.bar_height = 40.0`
     - `layout.pill_radius = 12.0`
     - `layout.module_gap = 10.0`
     - `layout.top_margin = 8.0`
     - `layout.border_width = 1.0`

3. **Plugin Crate (`plugins/seelen-bar/`)**
   - `Cargo.toml`:
     - Dependencies: `serde` (with `derive`), `toml`, `taffy`, and `windows` (with only the required Win32/Direct2D/Direct3D11/DirectWrite/DirectComposition/DXGI/UI features enabled).
   - `src/palette.rs`:
     - `Color` struct with `#RRGGBB` / `#RRGGBBAA` hex parsing into normalized `f32` RGBA (`0.0..=1.0`).
     - `Palette`, `SurfaceTokens`, `TextTokens`, and `LayoutTokens` structs with `serde::Deserialize` + `Default`.
     - Loader that checks `./palette.toml` first, then `%ProgramData%\WinRust\palette.toml`, falling back cleanly to matte-dark defaults if missing or invalid.
     - Unit tests for hex parsing and partial TOML deserialization.
   - `src/layout.rs`:
     - Uses `taffy` Flexbox to compute three floating pill rects across the top of the primary monitor:
       - **Left pill:** Workspace / app launcher label.
       - **Center pill:** Live clock (`HH:MM` or `HH:MM:SS`).
       - **Right pill:** System / status indicator.
     - Exposes a hit-test helper `is_inside_any_pill(x: f32, y: f32) -> bool` for click-through gaps.
     - Unit tests verifying pill bounds and gap hit-testing.
   - `src/renderer.rs`:
     - Safe Rust wrapper around:
       - `ID3D11Device` created with `D3D11_CREATE_DEVICE_BGRA_SUPPORT` (try `D3D_DRIVER_TYPE_HARDWARE`, automatically fall back to `D3D_DRIVER_TYPE_WARP`).
       - `IDXGISwapChain1` via `CreateSwapChainForComposition` (`DXGI_FORMAT_B8G8R8A8_UNORM`, `DXGI_ALPHA_MODE_PREMULTIPLIED`, `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL`).
       - `ID2D1DeviceContext` bound to the swap chain back buffer.
       - `IDWriteFactory` + `IDWriteTextFormat` for crisp ClearType / grayscale text.
       - `IDCompositionDevice`, `IDCompositionTarget`, and `IDCompositionVisual` kept alive for the entire window lifetime.
     - Renders each floating pill with matte translucent fill (`bar_bg`) and a 1px hairline border (`border`) inset by `0.5px` for crisp pixel alignment.
     - Handles `DXGI_ERROR_DEVICE_REMOVED` / `DXGI_ERROR_DEVICE_RESET` by recreating GPU resources cleanly.
   - `src/main.rs`:
     - Calls `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` before window creation.
     - Creates a borderless transparent `HWND` with `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW` and `WS_POPUP | WS_VISIBLE`.
     - Handles `WM_NCHITTEST`: returns `HTTRANSPARENT` when the cursor is in the empty gaps between pills, and `HTCLIENT` when inside a pill.
     - Sets a 1-second `WM_TIMER` to refresh the live clock pill.
     - Handles `WM_KEYDOWN` for `VK_ESCAPE` to cleanly exit the app in development.
     - No `.unwrap()` or `.expect()` inside `wnd_proc` or the render loop.

---

## Hard Constraints & Design Rules
- **No Electron, no WebView2, no .NET, no GDI drawing.**
- **No glossy gradients, neon glows, or heavy drop shadows.**
- **Single source of truth:** Never hardcode colors inside `renderer.rs`; always read from `Palette`.
- Isolate all `unsafe` Win32/COM calls inside small helper functions.

---

## Verification Steps
Run and ensure all of the following pass with zero warnings before finishing:

```bash
cargo test -p seelen-bar
cargo clippy -p seelen-bar --all-targets -- -D warnings
cargo build -p seelen-bar
```