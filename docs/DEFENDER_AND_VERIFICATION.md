# Windows Defender, SmartScreen & Binary Verification

WinRusty is an open-source fork of [HuhDept/WinRust](https://github.com/HuhDept/WinRust) that replaces parts of the Windows shell with small native Rust executables.

This document explains transparently why antivirus scanners and SmartScreen may flag unsigned builds, how to verify or build binaries yourself, how to sign local development builds, and how to handle false positives safely.

> **Security principle:** The WinRusty installer **never** silently modifies Windows Defender settings, exclusions, or policies. Any decision to allow a binary is strictly yours.

---

## Why false positives happen

Unsigned Rust shell replacements can trigger heuristic detections in Windows Defender, SmartScreen, or third-party antivirus engines for legitimate structural reasons:

1. **No public Authenticode signature yet:** Binaries are not yet signed with a publicly trusted EV/OV code-signing certificate (or SignPath Foundation certificate), so SmartScreen shows *"Windows protected your PC"*.
2. **Embedded payloads:** The single-file installer (`WinRusty.exe`) embeds its plugin executables inside itself and unpacks them to `Program Files` during installation — a pattern heuristic engines also associate with droppers.
3. **IFEO registry writes:** Optional tools such as `wintools` and `rtaskmgr-win32` redirect stock tools (`taskmgr.exe`, `notepad.exe`, etc.) using standard Windows Image File Execution Options (IFEO) registry keys without modifying system files.
4. **Elevation manifest (`requireAdministrator`):** Installing shell components and writing under `Program Files` or `HKLM` requires administrator privileges.
5. **Shell replacement behavior:** Stopping/replacing `explorer.exe`, disabling Windows Search, registering scheduled tasks for updates, and registering global Win-key hotkeys match behaviors monitored closely by EDR/AV heuristics.

---

## Verify what you downloaded

Before running any release binary, verify its SHA-256 hash against the release's `manifest.txt` (signed by `manifest.sig`):

```powershell
Get-FileHash .\WinRusty.exe -Algorithm SHA256
```

Compare the output (case-insensitive) against the line for `WinRusty.exe` inside `manifest.txt` from the same GitHub release at:
<https://github.com/franktj91/WinRusty/releases>

---

## Build from source

You can inspect every line of code and compile your own binaries locally on Windows x64 with Rust stable (MSVC toolchain):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
```

The compiled installer is written to `target\release\plugin-launcher.exe`.

---

## Optional local dev signing

If you want to sign your own locally compiled binaries for testing (does **not** grant public trust):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\sign-dev.ps1
```

`scripts\sign-dev.ps1` creates or reuses a local self-signed `CodeSigningCert` in `Cert:\CurrentUser\My` and signs `target\release\*.exe` with SHA-256 via `signtool.exe`. Never commit `.pfx`, `.key`, or `.pem` files to Git.

---

## Submitting a false positive to Microsoft

If Windows Defender flags an official WinRusty binary, the right long-term fix is submitting it for analysis to Microsoft Security Intelligence:

1. Open the Microsoft Security Intelligence file submission portal:
   <https://www.microsoft.com/en-us/wdsi/filesubmission>
2. Choose **Software developer** (if you are publishing the build) or **Home user**.
3. Select **Microsoft Defender Antivirus** and upload the flagged `.exe` (with the exact detection name if shown).
4. Mention that it is an open-source Rust Windows shell replacement and link the repository (<https://github.com/franktj91/WinRusty>) and release tag.

---

## Manual user review in Windows Security

If Windows Defender quarantined or blocked a binary that **you built from source or verified by SHA-256 hash**, you can review and choose to allow it manually:

1. Open **Windows Security** → **Virus & threat protection** → **Protection history**.
2. Select the recent detection entry for `WinRusty.exe` (or the specific plugin executable).
3. Inspect the **Affected items** path and detection details carefully.
4. Only if you trust and verified the file, open **Actions** and choose **Restore** or **Allow on device**.

> Do **not** blindly allow unknown binaries from third-party mirrors. Always download from official GitHub Releases or compile from source.
