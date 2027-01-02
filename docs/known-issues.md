# Known issues and workarounds

This page collects issues that have been reported against released builds, together with
workarounds that users can apply today. Each entry links the upstream issue for status.

## Coodesker (酷呆桌面) groups disappear after Replace Explorer

Related issue: [#4251](https://github.com/HuhDept/WinRust/issues/4251) (open).

With WinRust as the desktop shell, Coodesker may still be running but its desktop groups
are not drawn over WinRust's desktop; icons appear outside their groups.

### Workarounds

- **Keep Coodesker:** enable [native desktop mode](native-desktop.md), which leaves the
  desktop with Explorer, then sign out and back in.
- **One-time migration to WinRust icon groups:** convert the Coodesker groups (names, tabs,
  item order, approximate positions) to the documented text format and import it with
  `rust-explorer.exe --import-fences <file> --preview`, then without `--preview`. The
  importer matches user and public desktop shortcuts, previews unmatched items, and never
  moves or deletes files. See [fences-import.md](fences-import.md).

## Microsoft Pinyin candidate window does not show on Windows 10 after replacing Explorer

Related issue: [#1120](https://github.com/HuhDept/WinRust/issues/1120) (open).

### Affected setup

- Windows 10 (1809–22H2, e.g. 21H2 build 19044 and 22H2 build 19045, x64) where `ShellAppRuntime.exe` is absent
- `rust-explorer` installed with **Replace Explorer** enabled, alongside `topbar`,
  `rust-search`, `rtaskmgr-win32`, `rust-settings`, `rust-shortcuts`, `photoview`

### Symptom and root cause

After `explorer.exe` is stopped and `rust-explorer` owns the desktop, the modern
TextInputHost-based Microsoft Pinyin candidate list does not appear anywhere in the
system (reproduced in Notepad and other apps): the preedit underline shows, but the
candidate popup never opens.

Modern CJK IME candidate rendering runs out-of-process in `TextInputHost.exe`
(`WindowsInternal.ComposableShell.Experiences.TextInput.InputApp` on Windows 10 1809–1909),
whose `InputApp.dll!HostProcessWatchdog` watches `GetShellWindow()` and terminates when the
shell window owner exits, and whose `CandidateControlPage` requires `twinui.pcshell.dll`'s
`TouchKeyboardExperienceManager` (hosted inside an Immersive Shell process using
Microsoft-signed `CreateWindowInBand` APIs). On Windows 11, `rs-shell` launches and
supervises `ShellAppRuntime.exe` (and keeps `ShellDesktopSwitchEvent` signaled) to host the
Immersive Shell without `explorer.exe`. On Windows 10 builds without `ShellAppRuntime.exe`,
no standalone Windows Immersive Shell host exists once `explorer.exe` exits.

### Workaround 1 — switch Microsoft Pinyin back to the legacy engine

UI path: **Microsoft Pinyin → Settings → General → Compatibility → Use previous
version of Microsoft Pinyin**.

If the Settings page cannot open in the replaced session, the equivalent registry
policy can be written for the signed-in user, then `ChsIME` / `ctfmon` are restarted
(or sign out and back in):

```powershell
New-Item 'HKCU:\Software\Policies\Microsoft\InputMethod\Settings\CHS' -Force | Out-Null
New-ItemProperty 'HKCU:\Software\Policies\Microsoft\InputMethod\Settings\CHS' -Name ConfigureImeVersion -PropertyType DWord -Value 1 -Force
```

`ConfigureImeVersion = 1` (DWORD) restores the legacy Pinyin engine; with it, the
candidate window appears again (verified in Notepad: typing `nihao` lists
`1 你好 2 你号 …`).

Excluded direction: writing `EnableCompatibility` under
`HKCU:\Software\Microsoft\InputMethod\Settings\CHS` was checked and did not help;
the `ConfigureImeVersion` policy key above is the one that took effect.

### Workaround 2 — native desktop compatibility mode

Alternatively, enable the opt-in [native desktop mode](native-desktop.md): the
WinRust taskbar and tools stay running, while Explorer keeps the desktop icons and
menus. Note that this mode's own validation notes still flag the IME candidate
window as pending a clean sign-in regression test.

### Status

On Windows 11 (where `ShellAppRuntime.exe` ships), `rs-shell` launches and supervises
`ShellAppRuntime.exe` and keeps `ShellDesktopSwitchEvent` signaled across both Winlogon
shell and overlay modes so `TextInputHost.exe` stays available without `explorer.exe`.
On Windows 10 builds without `ShellAppRuntime.exe`, this remains an OS limitation
requiring one of the workarounds above; WinRust does not modify IME policy keys by itself.
