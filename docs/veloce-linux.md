# Veloce on Linux (RHEL as the example)

Can veloce run on Linux, and what would change? A study, not a plan of record: nothing here is built. The Windows
version is in `plugins/veloce`, its plan in `docs/veloce-plan.md`.

Things marked *(check)* were not verified against a live system or the current package lists.

## The main difference

On Windows, veloce sits on top of Explorer: it hides the taskbar, takes its place and borrows its tray. On Linux the
**compositor** owns the screen, and only it decides whether another program may be a bar, a dock or a wallpaper,
see other apps' windows, or catch the Super key. So the first choice is not "how to port veloce" but "which
compositor it runs under". The rest is swapping Windows services for their Linux standards.

RHEL ships GNOME only. Recent releases run it on Wayland; RHEL 10 no longer has the Xorg session (Xwayland stays for
old X11 apps) *(check for the release in use)*. Under Wayland an ordinary app cannot place itself at a screen edge,
reserve space, list or switch other windows, or hook global keys: those need protocol extensions the compositor
offers, and GNOME's compositor (Mutter) offers few of them.

## Three ways in

| | How | Fit for veloce |
|---|---|---|
| **A. Keep GNOME: a GNOME Shell extension** | Extensions are JavaScript (GJS) running inside GNOME Shell. The extension draws the bar and panels; veloce's Rust code can run as a background service the extension talks to over D-Bus. | The desktop Red Hat supports. Still inside GNOME's rules and look. Extensions often break on major GNOME versions; RHEL keeps one version for years, so less often there. |
| **B. KDE Plasma (EPEL) and veloce as a Wayland app** | KWin supports **layer-shell** (the standard way to make bars, docks and wallpapers) and has its own window-management protocol. | Closest to what veloce does on Windows. Plasma keeps working around veloce. |
| **C. A small compositor (sway or labwc, EPEL *(check)*) and veloce as the desktop** | Build the desktop from parts: the compositor manages windows, veloce is the bar, dock, launcher, panels, notifications. | Most control, most like WinRust replacing Windows parts. Most work; outside Red Hat's support. |

**Suggested order:** B first (quickest working result), C for the full veloce experience. A only when stock RHEL
GNOME is required (managed work machines).

Worth watching: **COSMIC** (System76), a whole desktop written in Rust (iced toolkit, its own compositor). A source of
libraries and ideas; packaging for RHEL unknown *(check)*.

## What replaces each Windows part

| Veloce on Windows | On Linux |
|---|---|
| Taking the taskbar's place (`Shell_TrayWnd`, appbar reserve) | A **layer-shell** surface anchored to the top or bottom with an exclusive zone (KWin, sway, labwc). On GNOME: the extension. |
| Tray icons (`Shell_NotifyIcon`, our own `Shell_TrayWnd`) | **StatusNotifierItem** over D-Bus: veloce becomes the `StatusNotifierWatcher` and host. Stock GNOME shows them only with the AppIndicator extension. |
| Notifications (`UserNotificationListener`) | veloce **is** the notification server: it owns `org.freedesktop.Notifications` on D-Bus and keeps the list itself (count, dismiss, clear). |
| Volume, mute, wheel (Core Audio) | **PipeWire** (RHEL's sound server), through its PulseAudio-compatible API or native bindings. |
| Wi-Fi tile, network list, connecting with a saved profile | **NetworkManager** over D-Bus (devices, access points, saved connections). |
| Airplane mode | **rfkill** (or NetworkManager's radio switches). |
| Bluetooth tile | **BlueZ** over D-Bus. |
| Battery pill, the mains-power rule | **UPower** over D-Bus (`OnBattery`, charge, changes as signals). |
| Brightness slider (`\\.\LCD`) | **logind** `SetBrightness` on the session, or `/sys/class/backlight`. |
| Lock, sleep, sign out, restart, shut down | **logind** (`org.freedesktop.login1`): `Lock`, `Suspend`, `Terminate`, `Reboot`, `PowerOff`. |
| Launcher's app list (Apps folder, Start Menu shortcuts) | **`.desktop` files** (XDG: `/usr/share/applications`, `~/.local/share/applications`, Flatpak exports). |
| App icons, Store logos (`logo.rs`) | The **freedesktop icon theme** lookup (by name and size): one rule for every app, no unplated / plated split. |
| Launch counts for ranking | Same idea, own file under `~/.local/share/veloce`. |
| Dock: list, activate, minimize windows | **wlr-foreign-toplevel-management** (sway, labwc), KWin's own window-management protocol. Stock GNOME has no public one (only an extension can). |
| Win key opens the launcher (`keys.rs` hook) | A **compositor keybinding** runs `veloce --launcher` (or sends it a D-Bus call). Wayland does not let apps hook keys globally, by design. |
| Alt+Tab (plan: topbar's switcher) | The compositor's job. On sway and labwc veloce can draw its own switcher from the toplevel list; KWin has its own, themeable. |
| Clipboard history, multi-paste | **wlr-data-control** (sway, labwc, KWin) to watch and set the clipboard; GNOME restricts it. Pasting into the window = compositor-specific (virtual keyboard protocol). |
| Right-click menus | Per app (the file manager's own); no global equivalent of Explorer's context menu. |
| Drawing (Direct2D, DirectWrite, DirectComposition, WIC) | **wgpu** (Vulkan/GL) or a CPU drawer (tiny-skia) for shapes and images, **cosmic-text** or **fontdue** / **swash** for text, **smithay-client-toolkit** for the Wayland surfaces. |
| The DirectX desktop (dashboard, 3D) | A layer-shell surface on the **background** layer, drawn with wgpu; the battery rule from UPower. The wallpaper settings idea stays: one settings place, one player. |
| Settings pages (rust-settings) | Each desktop's own settings, or veloce's TOML files. |

## What carries over as is

The code is already split so that whatever does not call Windows is plain Rust, tested on Linux on every check:

- `config.rs`, `palette.rs`, `files.rs`: `veloce.toml` / `palette.toml`, defaults, warnings, live reload.
- `layout.rs`: the pill layout (taffy flexbox).
- `scene.rs`, `bar.rs`, `flyout.rs`, `quick.rs`, `notes.rs`: what every window draws, as a list of shapes and texts.
- `launcher.rs`, `calendar.rs`, `anim.rs`, `status.rs`, `link.rs`, `modules.rs` (the pure half), `dock.rs` (the click
  rules), `tray.rs` (the list logic), `logo.rs` (the idea; the files differ).

A Linux veloce keeps these and replaces three layers:

1. **Renderer**: `renderer.rs` (Direct2D) becomes a wgpu or tiny-skia renderer of the same `Scene` items.
2. **Windows**: the Win32 window procedures (`main.rs`'s `win`, `popup.rs`, `dockwin.rs`, `tip.rs`) become
   layer-shell surfaces and popups with Wayland input.
3. **System**: Win32 / WinRT calls (`status.rs`'s `sys`, `radio.rs`, `notif.rs`, `traywin.rs`, `keys.rs`, `shell.rs`)
   become D-Bus clients and servers (the `zbus` crate) and Wayland protocols.

A sensible first step on either OS: put those three layers behind small traits, so that one crate builds for both.

## RHEL notes

- **Packaging**: an RPM (EPEL-style spec). Not Flatpak: a desktop shell needs to reach the session bus, the compositor
  and other apps, which the sandbox prevents.
- **SELinux**: a user-session program, confined like other desktop apps; test it in enforcing mode.
- **Old libraries**: RHEL keeps versions for years. Build Rust statically where possible and avoid needing new system
  libraries; Wayland and D-Bus protocols are stable.
- **Support**: Red Hat supports GNOME. Ways B and C (EPEL desktops) are outside that support: fine for a personal machine,
  a question to ask first on a managed one.

## Rough order of work (if it goes ahead)

1. Traits for renderer, windows and system; the Windows build unchanged.
2. A layer-shell bar on sway or KWin: clock, launcher pill, the settings files.
3. Status pill: PipeWire volume, NetworkManager, UPower; quick settings with logind power buttons.
4. Notification server, tray host (StatusNotifierItem).
5. Launcher (`.desktop` files, icon theme) and the dock (foreign-toplevel).
6. RPM package; then the clipboard and the background-layer desktop.
