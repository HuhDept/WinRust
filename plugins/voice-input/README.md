# Voice Input for Windows

Local speech recognition using Vosk in a Rust Windows application. The initial
catalog contains separate small Russian and US English models. Select the
language before dictating. The models do not provide automatic language detection.

The settings UI supports Russian, English and Traditional Chinese. Other WinRust languages use English for untranslated labels.

## Run

Build with Rust 1.95 or later and the MSVC build tools.

~~~powershell
cargo test --locked -p voice-input
cargo build --locked --release -p voice-input
.\target\release\voice-input.exe --settings
~~~

Choose Russian or English (US) as the dictation language, download its model,
then select **Use**. The interface language can be set independently to Russian,
English (US), or the current WinRust language. The first download also
retrieves the Windows x64 Vosk runtime. Packages are stored under
%LOCALAPPDATA%\WinRust\VoiceInput\packages. The app does not start automatically.

Run voice-input.exe without arguments, focus an accessible text field and click
the microphone beside it. Click again to stop early. The microphone captures
16 kHz, 16-bit mono PCM (32,000 bytes per second). Capture ends automatically
after 30 seconds. Either stop releases
the microphone and sends recordings of at least 0.1 seconds to local Vosk.
Wait for processing to finish before starting another recording.
The round microphone fades in beside a detected text field. Click it to start
or stop recording. The panel expands and retracts smoothly. Its bars follow
the microphone's measured RMS level, with smoothing to reduce flicker.
During the final five seconds it changes to orange. Processing uses a rotating
indicator. Capture also stops after 30 seconds of
wall-clock time if the audio buffer has not filled.

The editable icon is in app.svg. The PNG and multi-size Windows ICO are
checked in. To export them again, run tools/render-icon.py with Pillow installed.

Right-click the microphone to open settings. Text is inserted only
when the original field retains focus. Some protected or elevated fields and
applications without suitable Windows UI Automation support are inaccessible.

## Sources and integrity

The official Vosk source supplies the models from
https://alphacephei.com/vosk/models/ and the runtime from the
[0.3.45 release](https://github.com/alphacep/vosk-api/releases/tag/v0.3.45).
The model catalog links to the [model licenses](https://alphacephei.com/vosk/models).
A pinned [Hugging Face mirror](https://huggingface.co/rhasspy/vosk-models/tree/e7ac2109d134b5f2404ba95389b2fb51916d4cab)
is available for the models. The runtime has no Hugging Face fallback.

Auto tries the official source, the model mirror, and any configured Alhoster
and AltHoster URLs. Selecting a source tries it first, then the others.
Alhoster and AltHoster are user-configured HTTPS base URLs. Host the original
archives at <base>/<archive-name>. No public address is assumed. The runtime
archive is vosk-win64-0.3.45.zip. Model archive names are
vosk-model-small-ru-0.22.zip and vosk-model-small-en-us-0.15.zip.

Downloads use Windows curl.exe. The app checks each archive's size and SHA-256
against the catalog before extracting. Extracted files are checked against
pinned hashes. Before loading the runtime, the app verifies the files again
and rejects unexpected files in its directory. The runtime archive hash was
calculated from the official HTTPS release. The upstream model catalog lists
MD5 checksums, which were also compared when pinning these archives.

## Licensing

The Voice Input code is offered under MIT OR Apache-2.0. See LICENSE.txt.
Vosk API and the two selected models are listed under Apache-2.0 by their
publisher. They are downloaded separately and are not vendored here.

The official Windows runtime also contains GCC runtime DLLs
(libstdc++-6.dll, libgcc_s_seh-1.dll and libwinpthread-1.dll). These have
separate upstream license terms, including the
[GCC Runtime Library Exception](https://www.gnu.org/licenses/gcc-exception-3.1.html)
where applicable. Review the upstream runtime and its dependency notices
before redistributing these binaries. See
[Vosk API](https://github.com/alphacep/vosk-api) and
[the Vosk license](https://github.com/alphacep/vosk-api/blob/master/COPYING).

## Tests

Normal unit tests do not download or load native binaries. An ignored smoke test
requires verified packages in the layout above and a 16 kHz, mono, signed
16-bit PCM WAV. Set VOICE_INPUT_TEST_ROOT to the directory containing packages,
VOICE_INPUT_TEST_WAV to the WAV path and VOICE_INPUT_TEST_LANG to ru or en.

~~~powershell
$env:VOICE_INPUT_TEST_ROOT = "$env:LOCALAPPDATA\WinRust\VoiceInput"
$env:VOICE_INPUT_TEST_WAV = 'C:\path\speech.wav'
$env:VOICE_INPUT_TEST_LANG = 'ru'
cargo test --locked -p voice-input smoke_installed_model -- --ignored --nocapture
~~~

The ignored `extract_official_archives` test checks the official ZIPs against
the pinned manifest. Set VOICE_INPUT_TEST_ARCHIVES to a directory containing
the three original ZIPs and VOICE_INPUT_TEST_ROOT to a fresh test directory.
Run the focus fixture with `cargo run -p voice-input --example voice-focus`.
The focus fixture is at `plugins/voice-input/tests/fixtures/focus_window.rs`.
Real application placement depends on UI Automation support.
