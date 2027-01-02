# Voice Input for Windows

Local speech recognition in a Rust Windows application. The catalog offers
21 language-specific Vosk models and multilingual Whisper Tiny and Base
quantized models. Choose a model before dictating. Whisper supports automatic
language detection or a fixed language. Vosk models use their own language.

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
download for each engine also retrieves its Windows x64 runtime. Packages are stored under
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
provides model archives. The Vosk runtime has no Hugging Face fallback. Whisper uses the pinned
[whisper.cpp b5907 release](https://github.com/ggml-org/whisper.cpp/releases/tag/b5907)
and the [multilingual quantized weights](https://huggingface.co/ggerganov/whisper.cpp/tree/5359861c739e955e79d9a303bcbc70fb988958b1).
The Tiny and Base weights are approximately 32 MB and 60 MB respectively. A
[third-party GitHub mirror](https://github.com/w3xgroup/taskurio-models/releases/tag/whisper-models-v1)
provides a fallback for these weights. The runtime comes from the upstream
release or a configured mirror.

Auto tries the official source, the model mirror, and configured Alhoster and
AltHoster URLs. Selecting a source tries it first, then the others. Alhoster
and AltHoster accept user-configured HTTPS base URLs serving
`<base>/<archive-name>`. No public address is assumed. To use your own CDN,
enter its HTTPS base URL in settings and serve the exact pinned files. For
Whisper these are `ggml-tiny-q5_1.bin`, `ggml-base-q5_1.bin` and the upstream
runtime ZIP named `whisper-win-x64-b5907.zip`. For Vosk use the catalog ZIP
names. A stalled transfer falls back to the next source. The maximum transfer
time scales with file size.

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
The Whisper weights and whisper.cpp runtime are MIT licensed. See
`WHISPER-NOTICES.txt` and the upstream [Whisper license](https://github.com/openai/whisper/blob/main/LICENSE)
and [whisper.cpp license](https://github.com/ggml-org/whisper.cpp/blob/master/LICENSE).
Whisper processing writes a temporary WAV and transcript locally and attempts
to remove them after processing, including on failure. An abrupt process exit
may leave temporary files behind. Audio is not sent to model download sources.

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

For Whisper, set VOICE_INPUT_WHISPER_TEST_CACHE to a directory containing
`whisper-bin-x64.zip` and both `.bin` files, and VOICE_INPUT_WHISPER_TEST_ROOT
to a fresh directory. Extract the packages with the ignored
`extract_whisper_packages` test. Set VOICE_INPUT_WHISPER_TEST_WAV to a 16 kHz
mono signed 16-bit PCM WAV and optionally VOICE_INPUT_WHISPER_TEST_LANG to a
language code or `auto`. The following tests do not download files.

~~~powershell
cargo test --locked -p voice-input extract_whisper_packages -- --ignored --nocapture
cargo test --locked -p voice-input smoke_whisper -- --ignored --nocapture
~~~

The ignored `download_whisper_live` test accesses the network and downloads
the Tiny model and runtime. Set both LOCALAPPDATA and
VOICE_INPUT_WHISPER_LIVE_ROOT to the same fresh, isolated directory before
running it. The test refuses to run if the resolved data root differs.

Run the focus fixture with `cargo run -p voice-input --example voice-focus`.
The fixture is at plugins/voice-input/tests/fixtures/focus_window.rs.
Real application placement depends on UI Automation support.

## Import a model from Hugging Face

First download any catalog model once to install the verified Windows Vosk
runtime. Open **Hugging Face…** in settings and enter a public repository ID or
an archive URL on huggingface.co using /blob/main/ or /resolve/main/. Select
**Inspect** to review the repository, archive, declared license, size and
SHA-256. Select **Download**, then **Use** after validation completes.
Repositories with multiple archives require a URL for the specific archive.

The importer accepts Vosk models in ZIP, tar.gz or tgz archives. It does not
run arbitrary Hugging Face models or download their code. Repositories must
declare one supported license (Apache-2.0, MIT, BSD-2-Clause or BSD-3-Clause)
without conflicting license tags. Private and gated repositories are rejected.
The declaration is supplied by the publisher and is not an independent legal
verification. Check the original model and its notices before use or
redistribution. The imported archive and extracted files are checked against
their hashes, and an isolated process checks that Vosk can load the model.
Imported files are stored under
%LOCALAPPDATA%\WinRust\VoiceInput\imports. No model is downloaded until requested.

The optional live import smoke test requires network access and an isolated
LOCALAPPDATA containing the catalog runtime under
WinRust\VoiceInput\packages. Set VOICE_INPUT_HF_TEST_REPO to a compatible public
archive URL or single-archive repository ID, then run

~~~powershell
cargo test --locked -p voice-input smoke_hf_archive -- --ignored --nocapture
~~~
