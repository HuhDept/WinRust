//! Era-based iconic cursor/sound layer for Chrome Lite (WinRust shell).
//! Layer 1: in-process, no files, no registry, no copyright assets: clean-room synthesis only.

/// The iconic sounds, one arm per system era.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EraSoundEvent {
    StartOpen,
    NotifyToast,
    CharmsOpen,
    ErrorPrompt,
    ActionClick,
}

/// The sound policy gate shared by the callers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SoundGate {
    pub enabled: bool,
    pub fullscreen_busy: bool,
    pub muted: bool,
}

/// Plays only when the gate allows it: disabled, fullscreen-busy or muted all veto.
pub fn should_play_sound(g: &SoundGate) -> bool {
    g.enabled && !g.fullscreen_busy && !g.muted
}

fn wav_header(data_len: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(44 + data_len);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    v.extend_from_slice(b"WAVE");
    v.extend_from_slice(b"fmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    // PCM, 1 channel, 22050 Hz, 16-bit: 44100 bytes/s
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&22050u32.to_le_bytes());
    v.extend_from_slice(&44100u32.to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(data_len as u32).to_le_bytes());
    v
}

/// A short (40-120 ms) clean-room PCM tone: no external files, no copyrighted assets.
pub fn synth_clean_pcm_wav(event: EraSoundEvent) -> Vec<u8> {
    // (start_hz, end_hz, ms): distinct gentle sweeps per event, all under 120 ms.
    let (start_hz, end_hz, ms) = match event {
        EraSoundEvent::StartOpen => (392.0, 523.25, 110.0),
        EraSoundEvent::NotifyToast => (880.0, 1046.5, 90.0),
        EraSoundEvent::CharmsOpen => (660.0, 880.0, 70.0),
        EraSoundEvent::ErrorPrompt => (220.0, 233.08, 120.0),
        EraSoundEvent::ActionClick => (523.25, 523.25, 40.0),
    };
    let sr = 22050.0f32;
    let n = ((sr * ms / 1000.0) as usize).clamp(882, 2646); // 40..=120 ms at 22050 Hz
    let mut pcm = Vec::with_capacity(n * 2);
    let span = (n as f32).max(1.0);
    for i in 0..n {
        let t = i as f32 / sr;
        let frac = i as f32 / span;
        let f = start_hz + (end_hz - start_hz) * frac;
        let fade = (1.0 - frac).min(1.0) * (1.0 - frac).min(1.0); // quadratic fade-out, no clicks
        let amp = (0.25 * 32767.0 * fade) as f32;
        let s = (2.0 * std::f32::consts::PI * f * t).sin();
        let v = (amp * s) as i16;
        pcm.extend_from_slice(&v.to_le_bytes());
        pcm.extend_from_slice(&v.to_le_bytes());
    }
    let mut wav = wav_header(pcm.len());
    wav.extend_from_slice(&pcm);
    wav
}

/// Layer 1 playback: in-process `PlaySoundW` from memory, asynchronous, no default beep fallback.
/// The caller's own volume/mute/fullscreen gate (`should_play_sound`) decides before this runs.
pub fn play_era_sound(event: EraSoundEvent) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    let wav = synth_clean_pcm_wav(event);
    std::thread::spawn(move || {
        unsafe {
            // The buffer must outlive the call, and SND_ASYNC returns at once: it stays alive here.
            PlaySoundW(wav.as_ptr() as _, 0 as _, (SND_MEMORY | SND_ASYNC | SND_NODEFAULT) as _);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome::cur_validate::validate_wav_bytes;

    #[test]
    fn gate_vetoes_fullscreen_and_mute() {
        let base = SoundGate { enabled: true, fullscreen_busy: false, muted: false };
        assert!(should_play_sound(&base));
        assert!(!should_play_sound(&SoundGate { enabled: false, ..base }));
        assert!(!should_play_sound(&SoundGate { fullscreen_busy: true, ..base }));
        assert!(!should_play_sound(&SoundGate { muted: true, ..base }));
    }

    #[test]
    fn all_events_are_valid_wav() {
        for e in [
            EraSoundEvent::StartOpen,
            EraSoundEvent::NotifyToast,
            EraSoundEvent::CharmsOpen,
            EraSoundEvent::ErrorPrompt,
            EraSoundEvent::ActionClick,
        ] {
            let wav = synth_clean_pcm_wav(e);
            assert!(validate_wav_bytes(&wav).is_ok(), "{e:?} must be a valid wav");
            assert!((40..=120).contains(&ms_of(&wav)), "duration out of range for {e:?}");
        }
    }

    fn ms_of(wav: &[u8]) -> u32 {
        // data chunk at offset 36: size/2 frames at 22050 Hz
        let dlen = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
        ((dlen / 2) * 1000 / 22050) as u32
    }
}
