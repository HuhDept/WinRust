# ChatGPT / Codex usage widget (proposal)

An opt-in companion widget for WinRust. It follows the same placement idea as View Bar Spotify: a separate window finds free space on the WinRust taskbar. No shell patches, window injection, registry changes, or changes to UAC.

![Demo with synthetic values](demo.png)

## What it displays

- Remaining 5-hour and weekly account allowances, and reset times on click.
- On plans with shared usage this is the shared ChatGPT/Codex allowance; it is **not** a count of messages or tokens, an API-key billing balance, or a separate Dot/feature quota.
- Only returned windows are shown. Unavailable/stale data is explicitly displayed as unavailable.

## Try the prototype

Windows 10/11, WinRust topbar, Python 3.9+ and the first-party Windows ChatGPT/Codex app (signed in using your account). The app is a small C# WinForms prototype built with the Windows .NET Framework compiler; no dependencies are fetched. Run from this directory:

```powershell
.\run.ps1
```

This builds the widget, performs a read-only usage refresh, launches it, then refreshes every two minutes while the widget runs and the terminal remains open. Close it via the right-click menu. No scheduled tasks, services, startup registration, or elevated permissions are needed by this review script. To create a preview without account access:

```powershell
.\run.ps1 -PreviewOnly
```

## Privacy and implementation

The companion uses the documented Codex app-server RPC [account/rateLimits/read](https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md#provider-spend-in-account-usage-reads). Authentication remains in official Codex. The code never reads auth files, browser cookies, conversations, API keys, or login tokens. It sends no model inference, purchase, or reset request. Only the percentages and reset/expiration timestamps are written to the local INI file in `%APPDATA%\WinRust\mods\settings\chatgpt-usage.ini`. No personal data is included in the repository or demo.

The widget samples only the taskbar strip in memory to find gaps, avoids the Spotify widget and notification area, matches the background, and hides over fullscreen apps or when no suitable space is available. Screenshots are neither recorded nor transmitted by the widget. Click for details or drag along the bar. The first Rhai prototype is also included for reference; it respects the standard mod loader's restrictions and is not required by the standalone app.

## Checks

```powershell
python -m unittest discover -s .
.\run.ps1 -PreviewOnly
& "C:\Program Files\rs-search\rs-launcher.exe" --check chatgpt-usage.rhai
```

Manually verified on a real Windows 11 WinRust setup: live official app-server response and refresh, taskbar positioning, no overlap with Spotify/tray, and visible synthetic preview. Different bar positions, themes, and multi-monitor setups still need broader testing. This is a reviewable proposal rather than a store entry; seeking maintainers' guidance on whether to port into Rust as a plugin or publish as a separately installed mod. No edits to WinRust core/installer/catalog.
