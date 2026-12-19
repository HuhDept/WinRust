# CLAUDE.md

## Project Overview

A lightweight, native Rust Windows 10/11 custom shell and floating desktop bar.

- **Visual target:** Clean, minimal, Seelen UI–inspired floating modules (matte dark translucent surfaces, subtle 1px hairline borders, crisp typography, native Mica/Acrylic blur).
- **Performance target:** Under 60 MB RAM, near 0% idle CPU, 60–240Hz tear-free rendering.
- **Hard constraint:** Pure native Rust + Win32 + DirectX. **No Electron, no WebView2, no .NET, and no GDI for primary UI rendering.**

## Tech Stack

- **Language:** Rust (2021/2024 edition)
- **Windows API:** `windows` crate (Win32, Direct3D 11, Direct2D, DirectWrite, DirectComposition, DXGI, WinRT `UserNotificationListener`)
- **Layout Engine:** `taffy` (Flexbox layout for floating pill modules and hit-testing—do not hand-roll complex integer layout math)
- **Configuration / Theming:** Single `palette.toml` + `config.toml` loaded from `%ProgramData%\<AppName>\` (hot-reloaded on file change)

## Workspace Structure

- `crates/common/` — Shared config, `palette.toml` design tokens, DPI helpers, and DWM attribute helpers (`DwmSetWindowAttribute`).
- `crates/renderer/` — Safe Rust wrappers around D3D11, DXGI composition swap chains, Direct2D, DirectWrite, and DirectComposition.
- `crates/shell-bar/` — Main floating taskbar/status bar (`HWND`, `SHAppBarMessage`, `RegisterShellHookWindow`, `WM_NCHITTEST` click-through gaps, tray/flyouts).
- `crates/daemon/` — Optional background integrations (global hotkeys, `UserNotificationListener` toast bridge, local CLI/MCP status polling).

## Build & Check Commands

```bash
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p shell-bar
```

## Critical Win32 & DirectX Invariants

1. **DirectComposition HWND:** Always create transparent bar/flyout windows with `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW` and `WS_POPUP`.
2. **COM Lifetimes:** Keep `IDCompositionDevice`, `IDCompositionTarget`, and `IDCompositionVisual` alive for the entire duration of the Win32 message loop; dropping them causes the window to vanish.
3. **GPU + WARP Fallback:** Always create the D3D11 device with `D3D11_CREATE_DEVICE_BGRA_SUPPORT`. Try `D3D_DRIVER_TYPE_HARDWARE` first and fall back to `D3D_DRIVER_TYPE_WARP` so the shell runs cleanly in VMs and non-GPU machines.
4. **Device Loss Recovery:** Catch `DXGI_ERROR_DEVICE_REMOVED` and `DXGI_ERROR_DEVICE_RESET` on `Present()` and rebuild D3D11/D2D/DComp resources without crashing.
5. **DPI Awareness:** Call `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` at startup before creating any window. Scale all layout coordinates and font sizes by monitor DPI.
6. **Click-Through Gaps:** In `WM_NCHITTEST`, return `HTTRANSPARENT` for any coordinate outside an active pill module so clicks pass through empty gaps to windows underneath.
7. **Safe Development Mode:** Never modify `Winlogon\Shell`, `IFEO`, or disable `explorer.exe` during normal `cargo run`. Always default to **Overlay Mode** (leaving `explorer.exe` running) and keep an emergency exit hotkey (e.g., `Ctrl+Shift+Esc` or `Esc` when focused) active in debug builds.

## UI & Design System Rules

- **No glossy gradients, neon glows, or heavy drop shadows.**
- **Surfaces:** Flat matte dark translucent fills (e.g., `#17171C` at ~85–90% alpha) with subtle 1px hairline borders (`rgba(255, 255, 255, 0.12)`).
- **Pixel Alignment:** Inset 1px strokes by `0.5px` in Direct2D so borders land cleanly on pixel centers.
- **Typography:** Render all text with DirectWrite (`IDWriteFactory`) using system UI fonts (`Segoe UI Variable` / `Inter`) with ClearType / grayscale antialiasing.
- **Single Source of Truth:** Never hardcode colors in `paint()` functions. Always read from the `Palette` struct in `crates/common`.

## Code Style & Safety

- Isolate `unsafe` Win32/COM calls inside small, well-documented helper functions in `crates/renderer` and `crates/common`.
- Never use `.unwrap()` or `.expect()` inside `wnd_proc` or the render loop; propagate errors with `windows::core::Result` and log failures cleanly.
- Prefer explicit Win32 feature flags in `Cargo.toml`—do not enable unneeded `windows` crate features to keep compile times fast.