# Voice Input for Windows

Local speech recognition using Vosk in a Rust Windows application. The catalog
offers 21 small language models. Choose a model before dictating. Each model
recognizes its own language and does not detect languages automatically.

## Interface previews

The following previews use synthetic state and contain no desktop or microphone
recordings. The overlay artwork is rendered from the application's drawing code.

| Idle | Recording |
| --- | --- |
| ![Idle microphone](../../docs/screenshots/voice-input/idle.png) | ![Recording with timer and level bars](../../docs/screenshots/voice-input/recording.png) |
| Processing | Recording limit warning |
| ![Processing indicator](../../docs/screenshots/voice-input/processing.png) | ![Recording limit warning](../../docs/screenshots/voice-input/warning.png) |

[View the settings preview](../../docs/screenshots/voice-input/settings.png)

## Run

Build with Rust 1.95 or later and the MSVC build tools.

~~~powershell
cargo test --locked -p voice-input
cargo build --locked --release -p voice-input
.\target\release\voice-input.exe --settings
~~~

Choose a model, download it, then select **Use**. The interface supports the
15 WinRust languages and can follow the system's WinRust language. The first
download also retrieves the Windows x64 Vosk runtime. Packages are stored under
%LOCALAPPDATA%\WinRust\VoiceInput\packages. The app does not start at logon.

Run voice-input.exe without arguments, focus an accessible text field and click
the microphone beside it. Click again to stop early. The microphone captures
16 kHz, 16-bit mono PCM. Capture ends after 60 minutes or if the audio device fails. Audio memory grows as needed. One hour
contains approximately 110 MiB of PCM data, plus buffer allocation overhead.
A recording of at least 0.1 seconds is processed locally. The panel expands and
retracts smoothly, and its bars follow the measured microphone level. The
indicator turns orange during the final five seconds and rotates during
processing. Text is inserted only while the original field retains focus.
Protected or elevated fields and applications without suitable accessibility
support may be inaccessible. Right-click the microphone to open settings.

The editable icon is in app.svg. The PNG and multi-size Windows ICO are
checked in. To export them again, run tools/render-icon.py with Pillow installed.

## Sources and integrity

The [official Vosk catalog](https://alphacephei.com/vosk/models) lists model
licenses and downloads. The runtime comes from the
[0.3.45 release](https://github.com/alphacep/vosk-api/releases/tag/v0.3.45).
A [pinned Hugging Face mirror](https://huggingface.co/rhasspy/vosk-models/tree/e7ac2109d134b5f2404ba95389b2fb51916d4cab)
provides model archives. The runtime has no Hugging Face fallback.

Auto tries the official source, the model mirror, and configured Alhoster and
AltHoster URLs. Selecting a source tries it first, then the others. Alhoster
and AltHoster accept user-configured HTTPS base URLs serving
<base>/<archive-name>. No public address is assumed.

Downloads use Windows curl.exe. The app verifies the archive size and SHA-256
against the catalog, checks extracted files against pinned hashes, and verifies
them again before loading. Unexpected runtime files are rejected. The catalog
is in models.json and src/catalog_extra. To regenerate it from the official
ZIPs, run the following command. The generator verifies each archive first.

~~~powershell
python tools/generate_catalog.py --archives C:\path\to\archives --check
~~~

Remove --check to regenerate the checked-in model manifests.

## Licensing

The Voice Input code is offered under MIT OR Apache-2.0. See LICENSE.txt.
Vosk API and the model licenses are listed by the
[upstream publisher](https://alphacephei.com/vosk/models). The Czech model is
MIT; the other catalog models are Apache-2.0. Models and runtime are downloaded
on demand and are not vendored.

The official Windows runtime contains GCC runtime DLLs
(libstdc++-6.dll, libgcc_s_seh-1.dll and libwinpthread-1.dll). These have
separate upstream license terms, including the
[GCC Runtime Library Exception](https://www.gnu.org/licenses/gcc-exception-3.1.html)
where applicable. Review upstream runtime and dependency notices before
redistributing these binaries. See [Vosk API](https://github.com/alphacep/vosk-api)
and [the Vosk license](https://github.com/alphacep/vosk-api/blob/master/COPYING).

## Tests

Normal unit tests do not download or load native binaries. The ignored
extract_official_archives test checks all catalog ZIPs against the manifest.
Set VOICE_INPUT_TEST_ARCHIVES to a directory containing the original ZIPs and
VOICE_INPUT_TEST_ROOT to a fresh test directory.

~~~powershell
cargo test --locked -p voice-input extract_official_archives -- --ignored --nocapture
~~~

The ignored smoke_installed_model test requires verified packages and a 16 kHz,
mono, signed 16-bit PCM WAV. Set VOICE_INPUT_TEST_ROOT to the directory
containing packages, VOICE_INPUT_TEST_WAV to the WAV path and
VOICE_INPUT_TEST_LANG to a catalog language code.

~~~powershell
cargo test --locked -p voice-input smoke_installed_model -- --ignored --nocapture
~~~

Run the focus fixture with `cargo run -p voice-input --example voice-focus`.
The fixture is at plugins/voice-input/tests/fixtures/focus_window.rs.
Real application placement depends on UI Automation support.
