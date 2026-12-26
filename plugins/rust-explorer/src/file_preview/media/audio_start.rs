//! A stopped output device can take longer to start than VLC allows for
//! opening audio. Wait for the shared mixer to consume silence before starting
//! the media clock. Only the playback worker waits here.
use std::time::{Duration, Instant};
use windows::Win32::{Media::Audio::*, System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL}};

const MAX_WAIT: Duration = Duration::from_millis(1500);

pub(super) struct LeadIn {
    client: IAudioClient,
    since: Instant,
}

impl LeadIn {
    pub fn finished(&self, pos: i64, playing: bool) -> bool {
        !playing || pos >= 250 || self.since.elapsed() >= Duration::from_secs(2)
    }
}

impl Drop for LeadIn {
    fn drop(&mut self) { unsafe { let _ = self.client.Stop(); } }
}

fn ready(total: u32, queued: u32) -> bool {
    total > 0 && total.saturating_sub(queued) >= total.div_ceil(4)
}

/// Failure to open the extra stream must not prevent VLC's own output from starting.
pub(super) fn prime(cancelled: impl Fn() -> bool) -> Option<LeadIn> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let endpoint = devices.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let client: IAudioClient = endpoint.Activate(CLSCTX_ALL, None).ok()?;
        let format = client.GetMixFormat().ok()?;
        let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_NOPERSIST,
            800_000, 0, format, None); // 80 ms, usually ready after about two engine periods
        CoTaskMemFree(Some(format.cast()));
        init.ok()?;
        let frames = client.GetBufferSize().ok()?;
        if frames == 0 || cancelled() { return None; }
        let output: IAudioRenderClient = client.GetService().ok()?;
        output.GetBuffer(frames).ok()?;
        output.ReleaseBuffer(frames, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32).ok()?;
        client.Start().ok()?;
        let lead = LeadIn { client, since: Instant::now() };
        while !ready(frames, lead.client.GetCurrentPadding().ok()?) {
            if cancelled() || lead.since.elapsed() >= MAX_WAIT { return None; }
            std::thread::sleep(Duration::from_millis(4));
        }
        Some(lead)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wait_for_real_mixer_progress() {
        assert!(!ready(0, 0));
        assert!(!ready(3840, 3840));
        assert!(!ready(3840, 3360));
        assert!(ready(3840, 2880));
        assert!(ready(3840, 0));
    }
}
