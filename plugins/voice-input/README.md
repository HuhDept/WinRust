# Voice Input (`voice-input`)

Opt-in local speech-to-text dictation for Windows powered by [TinyASR](https://github.com/dkaraush/tinyasr) (pure Rust, Apache-2.0) and [Silero VAD](https://github.com/snakers4/silero-vad) (MIT).

## Features

- **Opt-in overlay:** Launch `WinRust Voice Input` from the Start menu; it never registers autostart at logon and never modifies Windows speech settings.
- **Accessible text field detection:** Displays a compact floating microphone pill next to focused editable fields (via Windows UI Automation with Win32 `Edit` fallback), avoiding password, read-only, and protected controls.
- **Focus-safety insertion guard:** Captures a focus snapshot before recording and inserts transcribed text (via Unicode `SendInput`) only if the same target field still holds focus when transcription completes.
- **On-demand 75-language catalog:** Models are never bundled in `plugin-launcher.exe`. On first run, Settings prompts you to download one default language (matching your UI locale or English). You can download additional languages atomically to `%LOCALAPPDATA%\WinRust\VoiceInput\models`, switch instantly between installed languages, or remove models to free disk space.
- **Live level meter & recording timer:** Expands smoothly during recording with an animated audio level meter and a 60-minute timer with near-limit warning.

## Model Storage & Downloads

- Models are downloaded over HTTPS from [`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR) using the embedded `models.json` catalog.
- Each `.tzf.gz` speech model (~30-38 MiB compressed) and `silero_vad.onnx.gz` are decompressed to a temporary file, verified with `tinyasr::Models::load_file`, and atomically moved into `%LOCALAPPDATA%\WinRust\VoiceInput\models`.
- Active language selection is stored atomically in `%LOCALAPPDATA%\WinRust\VoiceInput\active.txt`.
- Removing the last installed speech model also removes `silero_vad.onnx`.

## Usage

1. Open **WinRust Voice Input** from the Start menu (or run `voice-input.exe --settings`).
2. Download a language in Settings (first run suggests a default language automatically).
3. Focus any supported text input field and click the floating microphone button to start/stop dictation.
4. Right-click the microphone button at any time to reopen Settings or exit.

## Licensing

- `plugins/voice-input` is dual-licensed under `MIT OR Apache-2.0` (see `LICENSE.txt`).
- `dkaraush/tinyasr` is licensed under `Apache-2.0` (pinned by git commit in `Cargo.toml`; no vendored source).
- Silero VAD is licensed under `MIT` (see `THIRD-PARTY-NOTICES.txt`).
